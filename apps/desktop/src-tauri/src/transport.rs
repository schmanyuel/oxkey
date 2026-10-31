//! Connections from `oxkey-native-host`: a named pipe on Windows, a unix socket on Linux. Frames
//! are the native messaging ones (4-byte little-endian length, JSON, at most 1 MiB). The first
//! frame is the host's `{"relay":{"caller","browser"}}`; everything after goes to the `Bridge`.
//! Authenticated connections also get a status event whenever the lock state changes.

use std::{io, sync::Arc, time::Duration};

use serde_json::Value;
use tauri::Runtime;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    sync::mpsc,
};

use crate::bridge::{Bridge, Conn};

const MAX_FRAME: usize = 1024 * 1024;
/// How often the lock state is compared with the last one sent. ponytail: polled, no event hook.
const STATE_POLL: Duration = Duration::from_millis(500);

async fn read_frame<S: AsyncRead + Unpin>(s: &mut S) -> io::Result<Option<Vec<u8>>> {
    let mut len = [0u8; 4];
    match s.read_exact(&mut len).await {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len > MAX_FRAME {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "frame too large"));
    }
    let mut frame = vec![0u8; len];
    s.read_exact(&mut frame).await?;
    Ok(Some(frame))
}

async fn write_frame<S: AsyncWrite + Unpin>(s: &mut S, json: &str) -> io::Result<()> {
    s.write_all(&(json.len() as u32).to_le_bytes()).await?;
    s.write_all(json.as_bytes()).await?;
    s.flush().await
}

/// Serves one connection until either side closes it or sends something invalid.
pub async fn serve<R: Runtime, S>(bridge: Arc<Bridge<R>>, stream: S)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (mut reader, mut writer) = tokio::io::split(stream);
    let relay = match read_frame(&mut reader).await {
        Ok(Some(f)) => f,
        _ => return,
    };
    let Some(browser) = serde_json::from_slice::<Value>(&relay)
        .ok()
        .and_then(|v| v["relay"]["browser"].as_str().map(str::to_owned))
    else {
        return;
    };
    let mut conn = Conn::new(&browser);

    // Reading in its own task: a half-read frame must not be dropped by the select below.
    let (tx, mut frames) = mpsc::channel::<Vec<u8>>(4);
    tokio::spawn(async move {
        while let Ok(Some(frame)) = read_frame(&mut reader).await {
            if tx.send(frame).await.is_err() {
                break;
            }
        }
    });

    let mut last_status = bridge.status_event();
    let mut tick = tokio::time::interval(STATE_POLL);
    loop {
        tokio::select! {
            frame = frames.recv() => {
                let Some(frame) = frame else { return };
                let b = bridge.clone();
                let Ok((back, mut reply)) = tokio::task::spawn_blocking(move || {
                    let reply = b.handle(&mut conn, &frame);
                    (conn, reply)
                }).await else { return };
                conn = back;
                if reply.len() > MAX_FRAME {
                    let id = serde_json::from_str::<Value>(&reply).map_or(0, |v| v["id"].as_i64().unwrap_or(0));
                    reply = format!(r#"{{"id":{id},"ok":false,"error":"invalid"}}"#);
                }
                if write_frame(&mut writer, &reply).await.is_err() {
                    return;
                }
            }
            _ = tick.tick() => {
                let status = bridge.status_event();
                if status != last_status {
                    last_status = status.clone();
                    if conn.authenticated() && write_frame(&mut writer, &status).await.is_err() {
                        return;
                    }
                }
            }
        }
    }
}

/// Accepts connections for the life of the app. Fails when another running instance already owns
/// the endpoint: the browser then talks to that one.
pub async fn listen<R: Runtime>(bridge: Arc<Bridge<R>>) -> io::Result<()> {
    #[cfg(windows)]
    {
        use tokio::net::windows::named_pipe::ServerOptions;
        let name = format!(r"\\.\pipe\oxkey-browser-{}", std::env::var("USERNAME").unwrap_or_default());
        let mut server = ServerOptions::new().first_pipe_instance(true).create(&name)?;
        loop {
            server.connect().await?;
            let connected = std::mem::replace(&mut server, ServerOptions::new().create(&name)?);
            tokio::spawn(serve(bridge.clone(), connected));
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
        let path = format!("{dir}/oxkey-browser.sock");
        let _ = std::fs::remove_file(&path); // a stale socket from a crashed run
        let listener = tokio::net::UnixListener::bind(&path)?;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
        loop {
            let (stream, _) = listener.accept().await?;
            tokio::spawn(serve(bridge.clone(), stream));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use base64::{engine::general_purpose::STANDARD as B64, Engine};
    use hmac::{Hmac, KeyInit, Mac};
    use oxkey_core::Vault;
    use serde_json::json;
    use sha2::Sha256;
    use tauri::Manager;

    use super::*;
    use crate::{bridge::MemoryStore, lock, session::Session};

    async fn send(s: &mut (impl AsyncWrite + Unpin), v: Value) {
        write_frame(s, &v.to_string()).await.unwrap();
    }

    async fn recv(s: &mut (impl AsyncRead + Unpin)) -> Value {
        let frame = tokio::time::timeout(Duration::from_secs(5), read_frame(s)).await.unwrap().unwrap().unwrap();
        serde_json::from_slice(&frame).unwrap()
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn pairs_authenticates_and_hears_about_an_unlock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx").to_str().unwrap().to_string();
        std::fs::copy(
            format!("{}/../../../core/tests/fixtures/kdbx4-password.kdbx", env!("CARGO_MANIFEST_DIR")),
            &path,
        )
        .unwrap();
        let app = tauri::test::mock_app();
        app.manage(Mutex::new(Session::default()));
        let bridge = Arc::new(Bridge::new(
            app.handle().clone(),
            Arc::new(MemoryStore::default()),
            Box::new(|_, _| true),
            Box::new(|| {}),
        ));

        let (mut client, server) = tokio::io::duplex(64 * 1024);
        tokio::spawn(serve(bridge, server));
        send(&mut client, json!({ "relay": { "caller": "chrome-extension://x/", "browser": "Brave" } })).await;
        send(&mut client, json!({ "id": 1, "type": "pair", "code": "123456" })).await;
        let paired = recv(&mut client).await;
        let secret = B64.decode(paired["result"]["secret"].as_str().unwrap()).unwrap();
        send(&mut client, json!({ "id": 2, "type": "hello" })).await;
        let nonce = B64.decode(recv(&mut client).await["result"]["nonce"].as_str().unwrap()).unwrap();
        let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(&secret).unwrap();
        m.update(&nonce);
        let mac = B64.encode(m.finalize().into_bytes());
        send(&mut client, json!({ "id": 3, "type": "auth", "pairing_id": paired["result"]["pairing_id"], "mac": mac })).await;
        assert_eq!(recv(&mut client).await["result"]["state"], "locked");

        // unlocking in the app is pushed as an event
        let session = app.state::<Mutex<Session>>();
        {
            let mut s = lock(&session);
            let attempt = s.begin_unlock().unwrap();
            let opened = Vault::open(path, Some("weakbox-test".into()), None);
            s.finish_unlock(attempt, opened).unwrap().ok().unwrap();
            s.set_database(Some("test.kdbx".into()));
        }
        let event = recv(&mut client).await;
        assert_eq!(event["event"], "status");
        assert_eq!(event["state"], "unlocked");
        assert_eq!(event["database"], "test.kdbx");
    }

    #[tokio::test]
    async fn an_oversized_frame_is_refused() {
        let (mut a, mut b) = tokio::io::duplex(1024);
        a.write_all(&(MAX_FRAME as u32 + 1).to_le_bytes()).await.unwrap();
        let err = read_frame(&mut b).await.unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
