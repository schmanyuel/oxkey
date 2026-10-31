//! Native messaging host. The browser starts it with stdin/stdout as the extension's port; it
//! connects to the app's pipe (Windows) or socket (Linux), introduces the caller with a relay
//! frame and then copies bytes both ways. Native messaging frames (4-byte little-endian length,
//! JSON) are the same on both sides, so it reads no JSON: the app decides everything.

use std::{
    io::{self, Read, Write},
    process::{Command, Stdio},
    time::Duration,
};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Must match `transport::endpoint` in the app.
#[cfg(windows)]
async fn connect() -> io::Result<impl AsyncRead + AsyncWrite + Unpin> {
    use tokio::net::windows::named_pipe::ClientOptions;
    const ERROR_PIPE_BUSY: i32 = 231;
    let name = format!(r"\\.\pipe\oxkey-browser-{}", std::env::var("USERNAME").unwrap_or_default());
    loop {
        match ClientOptions::new().open(&name) {
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) => tokio::time::sleep(Duration::from_millis(50)).await,
            other => return other,
        }
    }
}

#[cfg(unix)]
async fn connect() -> io::Result<impl AsyncRead + AsyncWrite + Unpin> {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    tokio::net::UnixStream::connect(format!("{dir}/oxkey-browser.sock")).await
}

/// Connects, starting the app once (next to this binary) and retrying every 200 ms for 10 s.
async fn connect_launching_app() -> Option<impl AsyncRead + AsyncWrite + Unpin> {
    if let Ok(s) = connect().await {
        return Some(s);
    }
    let app = std::env::current_exe().ok()?.with_file_name(format!("oxkey-desktop{}", std::env::consts::EXE_SUFFIX));
    // stdout is the browser's port: nothing but frames may go there.
    let mut launch = Command::new(app);
    launch.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        launch.creation_flags(0x0800_0008); // CREATE_NO_WINDOW | DETACHED_PROCESS
    }
    launch.spawn().ok()?;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if let Ok(s) = connect().await {
            return Some(s);
        }
    }
    None
}

fn frame(json: &str) -> Vec<u8> {
    let mut out = (json.len() as u32).to_le_bytes().to_vec();
    out.extend_from_slice(json.as_bytes());
    out
}

/// Chromium passes the extension origin as argv[1], Firefox the manifest path and then the add-on ID.
fn caller(args: &[String]) -> &str {
    match args {
        [_, origin, ..] if origin.starts_with("chrome-extension://") => origin,
        [_, _, id, ..] => id,
        [_, one] => one,
        _ => "",
    }
}

fn json_string(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(app) = connect_launching_app().await else {
        let mut out = io::stdout();
        let _ = out.write_all(&frame(r#"{"ok":false,"error":"app_unavailable"}"#));
        let _ = out.flush();
        std::process::exit(1);
    };
    let (mut from_app, mut to_app) = tokio::io::split(app);
    let caller = caller(&args);
    // ponytail: the pairing prompt names the browser family, not the product (no process lookup).
    let browser = if caller.starts_with("chrome-extension://") { "Chromium browser" } else { "Firefox" };
    let relay = format!(r#"{{"relay":{{"caller":{},"browser":{}}}}}"#, json_string(caller), json_string(browser));
    if to_app.write_all(&frame(&relay)).await.is_err() {
        std::process::exit(1);
    }

    // stdin has no async read: a thread forwards its chunks.
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Vec<u8>>(8);
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 64 * 1024];
        let mut stdin = io::stdin().lock();
        while let Ok(n) = stdin.read(&mut buf) {
            if n == 0 || tx.blocking_send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let upstream = async {
        while let Some(chunk) = rx.recv().await {
            if to_app.write_all(&chunk).await.is_err() || to_app.flush().await.is_err() {
                break;
            }
        }
    };
    let downstream = async {
        let mut buf = vec![0u8; 64 * 1024];
        let mut out = io::stdout();
        while let Ok(n) = from_app.read(&mut buf).await {
            if n == 0 || out.write_all(&buf[..n]).is_err() || out.flush().is_err() {
                break;
            }
        }
    };
    // Either side closing ends the host: the browser closed the port, or the app went away.
    tokio::select! { _ = upstream => {}, _ = downstream => {} }
}
