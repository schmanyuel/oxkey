//! Answers the browser extension's requests (protocol of `docs/specs/2026-10-23-browser-extension.md`,
//! the same as the Mac app's `BrowserBridge`): one JSON request in, one JSON reply out
//! (`{"id","ok":true,"result"}` or `{"id","ok":false,"error":"<code>"}`). The pipe/socket and the
//! host relay own the connections; this module only decides, so tests need no transport.
//!
//! - Before `auth` only `hello`, `auth` and `pair` work; everything else answers `unpaired`.
//! - `status`, `unlock` and `generate` work while the database is locked, the rest answers `locked`.
//! - Only `credentials` and `generate` return a password; entry lists and errors never do.
//! - A request that is no JSON, lacks a required field or has an unknown type answers `invalid`,
//!   under its `id` if that could be read, else under id 0.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use hmac::{Hmac, KeyInit, Mac};
use oxkey_core::{
    EntryDetail, EntrySummary, GroupNode, LoginCheck, LoginDraft, LoginSaved, PasswordOptions,
    Vault, VaultError,
};
use serde_json::{json, Value};
use sha2::Sha256;
use tauri::{AppHandle, Emitter, Manager, Runtime};

use crate::{
    lock, mutate, platform,
    session::{Session, State},
};

/// Where pairing secrets live. The real store is the OS credential manager; tests use `MemoryStore`.
pub trait SecretStore: Send + Sync {
    fn put(&self, id: &str, browser: &str, secret: &[u8]) -> Result<(), String>;
    fn secret(&self, id: &str) -> Option<Vec<u8>>;
    fn remove(&self, id: &str);
}

#[cfg(test)]
#[derive(Default)]
pub struct MemoryStore(Mutex<HashMap<String, Vec<u8>>>);

#[cfg(test)]
impl SecretStore for MemoryStore {
    fn put(&self, id: &str, _browser: &str, secret: &[u8]) -> Result<(), String> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).insert(id.into(), secret.to_vec());
        Ok(())
    }
    fn secret(&self, id: &str) -> Option<Vec<u8>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(id).cloned()
    }
    fn remove(&self, id: &str) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(id);
    }
}

/// One connection of one browser, created from the host's first relay frame.
#[derive(Default)]
pub struct Conn {
    browser: String,
    /// From the last `hello`; the next `auth` uses it up, whatever its outcome.
    nonce: Option<[u8; 32]>,
    /// Set by a successful `auth`.
    pairing_id: Option<String>,
}

impl Conn {
    pub fn new(browser: &str) -> Self {
        Self { browser: browser.into(), ..Self::default() }
    }
    /// Authenticated connections get the status events.
    pub fn authenticated(&self) -> bool {
        self.pairing_id.is_some()
    }
}

/// Per-unlock memory: recently used entries and entries created through the browser.
#[derive(Default)]
struct Memory {
    /// The session `attempt` this belongs to; any lock or unlock drops the rest.
    attempt: u64,
    /// Newest first, at most 10.
    recent: Vec<String>,
    /// Only these may be deleted by `discard_entry`, so a hijacked extension cannot delete others.
    created: Vec<String>,
}

pub struct Bridge<R: Runtime> {
    app: AppHandle<R>,
    store: Arc<dyn SecretStore>,
    /// Asks the user to approve a pairing (browser name, 6-digit code); blocks.
    confirm_pairing: Box<dyn Fn(&str, &str) -> bool + Send + Sync>,
    /// Brings up the main window so the user can unlock.
    open_main_window: Box<dyn Fn() + Send + Sync>,
    memory: Mutex<Memory>,
    /// A pairing prompt is showing: further `pair` requests are denied instead of stacking prompts.
    prompting: Mutex<bool>,
}

type Fail = &'static str;

fn guard<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl<R: Runtime> Bridge<R> {
    pub fn new(
        app: AppHandle<R>,
        store: Arc<dyn SecretStore>,
        confirm_pairing: Box<dyn Fn(&str, &str) -> bool + Send + Sync>,
        open_main_window: Box<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            app,
            store,
            confirm_pairing,
            open_main_window,
            memory: Mutex::default(),
            prompting: Mutex::new(false),
        }
    }

    /// `{"event":"status",...}`, for every authenticated connection when the lock state changes.
    pub fn status_event(&self) -> String {
        let mut v = self.status();
        v["event"] = "status".into();
        v.to_string()
    }

    /// Answers one request frame. Blocks (pairing prompt, saving): call it off the async threads.
    pub fn handle(&self, conn: &mut Conn, frame: &[u8]) -> String {
        let request: Option<Value> = serde_json::from_slice(frame).ok();
        let id = request.as_ref().and_then(|r| r["id"].as_i64()).unwrap_or(0);
        let outcome = request.ok_or("invalid").and_then(|r| self.respond(conn, &r));
        match outcome {
            Ok(result) => json!({ "id": id, "ok": true, "result": result }),
            Err(error) => json!({ "id": id, "ok": false, "error": error }),
        }
        .to_string()
    }

    fn respond(&self, conn: &mut Conn, r: &Value) -> Result<Value, Fail> {
        let text = |k: &str| r[k].as_str();
        let need = |k: &str| r[k].as_str().ok_or("invalid");
        let kind = need("type")?;

        // 1. allowed before auth
        match kind {
            "hello" => {
                let mut nonce = [0u8; 32];
                getrandom::fill(&mut nonce).map_err(|_| "invalid")?;
                conn.nonce = Some(nonce);
                return Ok(json!({ "nonce": B64.encode(nonce) }));
            }
            "auth" => {
                let nonce = conn.nonce.take();
                conn.pairing_id = None;
                let (Some(nonce), Some(id), Some(mac)) =
                    (nonce, text("pairing_id"), text("mac").and_then(|m| B64.decode(m).ok()))
                else {
                    return Err("unpaired");
                };
                let secret = self.store.secret(id).ok_or("unpaired")?;
                let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(&secret).map_err(|_| "unpaired")?;
                m.update(&nonce);
                m.verify_slice(&mac).map_err(|_| "unpaired")?;
                conn.pairing_id = Some(id.into());
                return Ok(self.status());
            }
            "pair" => {
                let code = need("code")?;
                if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
                    return Err("invalid");
                }
                let browser = if conn.browser.is_empty() { "Browser" } else { &conn.browser };
                if std::mem::replace(&mut *guard(&self.prompting), true) {
                    return Err("denied");
                }
                let approved = (self.confirm_pairing)(browser, code);
                *guard(&self.prompting) = false;
                if !approved {
                    return Err("denied");
                }
                let mut secret = [0u8; 32];
                getrandom::fill(&mut secret).map_err(|_| "invalid")?;
                let id = uuid::Uuid::new_v4().to_string().to_uppercase();
                self.store.put(&id, browser, &secret).map_err(|e| {
                    eprintln!("pairing: cannot store the secret: {e}");
                    "keyring"
                })?;
                return Ok(json!({ "pairing_id": id, "secret": B64.encode(secret) }));
            }
            _ => {}
        }
        if !conn.authenticated() {
            return Err("unpaired");
        }

        // 2. no database needed
        let session = self.app.state::<Mutex<Session>>();
        match kind {
            "status" => return Ok(self.status()),
            "unlock" => {
                if lock(&session).state() != State::Unlocked {
                    (self.open_main_window)(); // the status event follows the unlock
                }
                return Ok(self.status());
            }
            "generate" => return generate(need("kind")?),
            // ponytail: the desktop app has no generator window to open yet
            "open_generator" => return Ok(json!({})),
            _ => {}
        }

        // 3. the open database
        let (vault, attempt) = lock(&session).vault().map_err(|_| "locked")?;
        {
            let mut m = guard(&self.memory);
            if m.attempt != attempt {
                *m = Memory { attempt, ..Memory::default() };
            }
        }
        match kind {
            "entries_for_url" => Ok(entries(vault.entries_for_url(need("url")?.into()))),
            "search" => {
                let mut found = vault.search(need("query")?.into());
                found.truncate(50);
                Ok(entries(found))
            }
            "recent" => Ok(entries(self.recent_entries(&vault))),
            "credentials" => {
                let e = self.entry(&vault, r, true)?;
                self.remember(&e.id);
                Ok(json!({ "username": e.username, "password": e.password }))
            }
            "totp" => {
                let e = self.entry(&vault, r, true)?;
                let code = totp(e.custom_fields)?;
                self.remember(&e.id);
                Ok(json!({ "code": code.code, "period": code.period, "remaining": code.remaining }))
            }
            "copy" => {
                let e = self.entry(&vault, r, false)?;
                let text = match need("field")? {
                    "username" => e.username.clone(),
                    "password" => e.password.clone(),
                    "totp" => totp(e.custom_fields.clone())?.code,
                    _ => return Err("invalid"),
                };
                platform::copy_sensitive(&text, crate::settings(&self.app).clipboard_clear_secs).map_err(|_| "invalid")?;
                self.remember(&e.id);
                Ok(json!({}))
            }
            "groups" => {
                let bin = vault.recycle_bin_id();
                Ok(json!({ "root": group_tree(&vault.root(), bin.as_deref()) }))
            }
            "check_login" => {
                let check = vault
                    .check_login(
                        need("url")?.into(),
                        need("username")?.into(),
                        need("password")?.into(),
                        text("generated_id").map(Into::into),
                    )
                    .map_err(code)?;
                Ok(match check {
                    LoginCheck::New => json!({ "kind": "new" }),
                    LoginCheck::Unchanged { entry_id } => json!({ "kind": "unchanged", "entry_id": entry_id }),
                    LoginCheck::Changed { candidates } => {
                        json!({ "kind": "changed", "candidates": summaries(candidates) })
                    }
                    // "new" with candidates: an older extension still shows its normal save card
                    LoginCheck::KnownElsewhere { candidates } => {
                        json!({ "kind": "new", "candidates": summaries(candidates) })
                    }
                    LoginCheck::Generated { entry_id } => json!({ "kind": "generated", "entry_id": entry_id }),
                    LoginCheck::ReplacesExisting { generated_id, candidates } => json!({
                        "kind": "replaces_existing",
                        "generated_id": generated_id,
                        "candidates": summaries(candidates),
                    }),
                })
            }
            "save_login" => {
                let draft = LoginDraft {
                    url: need("url")?.into(),
                    title: text("title").map(Into::into),
                    username: need("username")?.into(),
                    password: need("password")?.into(),
                    group_id: text("group_id").map(Into::into),
                    entry_id: text("entry_id").map(Into::into),
                };
                Ok(match self.edit(|v| v.save_login(draft))? {
                    LoginSaved::Created { entry_id } => {
                        guard(&self.memory).created.push(entry_id.clone());
                        json!({ "kind": "created", "entry_id": entry_id })
                    }
                    LoginSaved::Updated { entry_id } => json!({ "kind": "updated", "entry_id": entry_id }),
                    LoginSaved::Unchanged { entry_id } => json!({ "kind": "unchanged", "entry_id": entry_id }),
                })
            }
            "add_login_url" => {
                let id = need("entry_id")?.to_string();
                let (url, username, password) = (need("url")?.into(), need("username")?.into(), need("password")?.into());
                Ok(match self.edit(|v| v.add_login_url(id, url, username, password))? {
                    LoginSaved::Unchanged { entry_id } => json!({ "kind": "unchanged", "entry_id": entry_id }),
                    LoginSaved::Updated { entry_id } | LoginSaved::Created { entry_id } => {
                        json!({ "kind": "updated", "entry_id": entry_id })
                    }
                })
            }
            "discard_entry" => {
                let id = need("entry_id")?.to_string();
                {
                    let mut m = guard(&self.memory);
                    let Some(at) = m.created.iter().position(|c| *c == id) else {
                        return Err("denied");
                    };
                    m.created.remove(at);
                }
                self.edit(|v| v.delete_entry(id))?;
                Ok(json!({}))
            }
            _ => Err("invalid"),
        }
    }

    /// An edit through the same path as the UI's (auto-save), then tells the webview.
    fn edit<T>(&self, f: impl FnOnce(&Vault) -> Result<T, VaultError>) -> Result<T, Fail> {
        let session = self.app.state::<Mutex<Session>>();
        let edited = mutate(&self.app, &session, f).map_err(|e| match e.kind {
            "locked" => "locked",
            "not_found" => "not_found",
            _ => "invalid",
        })?;
        let _ = self.app.emit("tree-changed", &edited.tree);
        Ok(edited.value)
    }

    /// The requested entry; gone or in the recycle bin is `not_found`. With `check_site` it must be
    /// one of the entries for `url`, unless the user picked it in the popup (`confirmed`).
    fn entry(&self, vault: &Vault, r: &Value, check_site: bool) -> Result<EntryDetail, Fail> {
        let id = r["entry_id"].as_str().ok_or("invalid")?;
        let url = if check_site { r["url"].as_str().ok_or("invalid")? } else { "" };
        let e = vault.entry(id.into()).map_err(|_| "not_found")?;
        if in_recycle_bin(vault, &e.group_id) {
            return Err("not_found");
        }
        if check_site
            && r["confirmed"].as_bool() != Some(true)
            && !vault.entries_for_url(url.into()).iter().any(|s| s.id == id)
        {
            return Err("site_mismatch");
        }
        Ok(e)
    }

    fn remember(&self, id: &str) {
        let mut m = guard(&self.memory);
        m.recent.retain(|r| r != id);
        m.recent.insert(0, id.into());
        m.recent.truncate(10);
    }

    /// `recent` as summaries, without entries deleted since.
    fn recent_entries(&self, vault: &Vault) -> Vec<EntrySummary> {
        fn collect(g: &GroupNode, bin: Option<&str>, out: &mut HashMap<String, EntrySummary>) {
            if Some(g.id.as_str()) == bin {
                return;
            }
            out.extend(g.entries.iter().map(|e| (e.id.clone(), e.clone())));
            g.children.iter().for_each(|c| collect(c, bin, out));
        }
        let mut by_id = HashMap::new();
        collect(&vault.root(), vault.recycle_bin_id().as_deref(), &mut by_id);
        guard(&self.memory).recent.iter().filter_map(|id| by_id.get(id).cloned()).collect()
    }

    fn status(&self) -> Value {
        let session = self.app.state::<Mutex<Session>>();
        let s = lock(&session);
        json!({
            "state": if s.state() == State::Unlocked { "unlocked" } else { "locked" },
            "database": s.database(),
        })
    }
}

/// ponytail: fixed generator settings (the Mac app reads its preferences); add when Settings exist.
fn generate(kind: &str) -> Result<Value, Fail> {
    let generated = match kind {
        "password" => oxkey_core::generate_password(PasswordOptions {
            length: 20,
            lowercase: true,
            uppercase: true,
            digits: true,
            symbols: true,
            exclude_ambiguous: false,
        }),
        "passphrase" => oxkey_core::generate_passphrase(5, "-".into()),
        _ => return Err("invalid"),
    };
    Ok(json!({ "password": generated.map_err(|_| "invalid")?.password }))
}

fn totp(fields: Vec<oxkey_core::CustomField>) -> Result<oxkey_core::TotpCode, Fail> {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    oxkey_core::totp(fields, now).ok().flatten().ok_or("not_found")
}

fn code(e: VaultError) -> Fail {
    match e {
        VaultError::NotFound { .. } => "not_found",
        _ => "invalid",
    }
}

fn in_recycle_bin(vault: &Vault, group_id: &str) -> bool {
    fn find(g: &GroupNode, target: &str, in_bin: bool, bin: Option<&str>) -> Option<bool> {
        let in_bin = in_bin || Some(g.id.as_str()) == bin;
        if g.id == target {
            return Some(in_bin);
        }
        g.children.iter().find_map(|c| find(c, target, in_bin, bin))
    }
    find(&vault.root(), group_id, false, vault.recycle_bin_id().as_deref()).unwrap_or(false)
}

fn summaries(list: Vec<EntrySummary>) -> Vec<Value> {
    list.into_iter()
        .map(|e| json!({ "id": e.id, "title": e.title, "username": e.username, "url": e.url, "has_totp": e.has_totp }))
        .collect()
}

fn entries(list: Vec<EntrySummary>) -> Value {
    json!({ "entries": summaries(list) })
}

fn group_tree(g: &GroupNode, bin: Option<&str>) -> Value {
    let children: Vec<Value> =
        g.children.iter().filter(|c| Some(c.id.as_str()) != bin).map(|c| group_tree(c, bin)).collect();
    json!({ "id": g.id, "name": g.name, "children": children })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const PASSWORD: &str = "weakbox-test";

    struct Setup {
        _dir: tempfile::TempDir,
        bridge: Bridge<tauri::test::MockRuntime>,
        app: tauri::App<tauri::test::MockRuntime>,
        path: String,
    }

    fn setup(approve: bool) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx").to_str().unwrap().to_string();
        fs::copy(
            format!("{}/../../../core/tests/fixtures/kdbx4-password.kdbx", env!("CARGO_MANIFEST_DIR")),
            &path,
        )
        .unwrap();
        let app = tauri::test::mock_app();
        app.manage(Mutex::new(Session::default()));
        let bridge = Bridge::new(
            app.handle().clone(),
            Arc::new(MemoryStore::default()),
            Box::new(move |_, _| approve),
            Box::new(|| {}),
        );
        Setup { _dir: dir, bridge, app, path }
    }

    fn unlock(s: &Setup) {
        let session = s.app.state::<Mutex<Session>>();
        let mut g = lock(&session);
        let attempt = g.begin_unlock().unwrap();
        let opened = Vault::open(s.path.clone(), Some(PASSWORD.into()), None);
        g.finish_unlock(attempt, opened).unwrap().ok().unwrap();
    }

    fn call(s: &Setup, conn: &mut Conn, request: Value) -> Value {
        serde_json::from_str(&s.bridge.handle(conn, request.to_string().as_bytes())).unwrap()
    }

    /// Pairs and authenticates a fresh connection.
    fn paired(s: &Setup) -> Conn {
        let mut conn = Conn::new("Brave");
        let r = call(s, &mut conn, json!({ "id": 1, "type": "pair", "code": "123456" }));
        let secret = B64.decode(r["result"]["secret"].as_str().unwrap()).unwrap();
        let id = r["result"]["pairing_id"].as_str().unwrap().to_string();
        let r = call(s, &mut conn, json!({ "id": 2, "type": "hello" }));
        let nonce = B64.decode(r["result"]["nonce"].as_str().unwrap()).unwrap();
        let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(&secret).unwrap();
        m.update(&nonce);
        let mac = B64.encode(m.finalize().into_bytes());
        let r = call(s, &mut conn, json!({ "id": 3, "type": "auth", "pairing_id": id, "mac": mac }));
        assert_eq!(r["ok"], true, "{r}");
        conn
    }

    #[test]
    fn nothing_works_before_pairing_and_a_denied_pairing_stays_unpaired() {
        let s = setup(false);
        let mut conn = Conn::new("Brave");
        assert_eq!(call(&s, &mut conn, json!({ "id": 7, "type": "search", "query": "a" }))["error"], "unpaired");
        let r = call(&s, &mut conn, json!({ "id": 8, "type": "pair", "code": "123456" }));
        assert_eq!((r["id"].clone(), r["error"].clone()), (json!(8), json!("denied")));
        assert_eq!(call(&s, &mut conn, json!({ "id": 9, "type": "pair", "code": "12" }))["error"], "invalid");
        // wrong MAC, and the nonce is used up
        call(&s, &mut conn, json!({ "id": 1, "type": "hello" }));
        let bad = call(&s, &mut conn, json!({ "id": 2, "type": "auth", "pairing_id": "X", "mac": "AAAA" }));
        assert_eq!(bad["error"], "unpaired");
        assert_eq!(call(&s, &mut conn, json!({ "id": 3, "type": "status" }))["error"], "unpaired");
    }

    #[test]
    fn locked_database_answers_locked_but_generates() {
        let s = setup(true);
        let mut conn = paired(&s);
        let r = call(&s, &mut conn, json!({ "id": 4, "type": "status" }));
        assert_eq!(r["result"], json!({ "state": "locked", "database": null }));
        assert_eq!(call(&s, &mut conn, json!({ "id": 5, "type": "search", "query": "a" }))["error"], "locked");
        let r = call(&s, &mut conn, json!({ "id": 6, "type": "generate", "kind": "passphrase" }));
        assert!(r["result"]["password"].as_str().unwrap().contains('-'));
        assert_eq!(s.bridge.handle(&mut conn, b"not json"), r#"{"error":"invalid","id":0,"ok":false}"#);
    }

    #[test]
    fn save_fill_and_discard_only_what_the_browser_created() {
        let s = setup(true);
        unlock(&s);
        let mut conn = paired(&s);
        let saved = call(&s, &mut conn, json!({
            "id": 10, "type": "save_login", "url": "https://example.com/login", "username": "u", "password": "p1"
        }));
        assert_eq!(saved["result"]["kind"], "created", "{saved}");
        let entry = saved["result"]["entry_id"].as_str().unwrap().to_string();

        let found = call(&s, &mut conn, json!({ "id": 11, "type": "entries_for_url", "url": "https://example.com" }));
        assert_eq!(found["result"]["entries"][0]["id"], entry.as_str());
        assert!(!found.to_string().contains("p1"), "summaries never carry a password");

        let ask = |conn: &mut Conn, url: &str, confirmed: bool| call(&s, conn, json!({
            "id": 12, "type": "credentials", "entry_id": entry, "url": url, "confirmed": confirmed
        }));
        assert_eq!(ask(&mut conn, "https://example.com", false)["result"]["password"], "p1");
        assert_eq!(ask(&mut conn, "https://evil.test", false)["error"], "site_mismatch");
        assert_eq!(ask(&mut conn, "https://evil.test", true)["result"]["password"], "p1");

        let recent = call(&s, &mut conn, json!({ "id": 13, "type": "recent" }));
        assert_eq!(recent["result"]["entries"][0]["id"], entry.as_str());

        let other = s.app.state::<Mutex<Session>>();
        let older = lock(&other).vault().unwrap().0.root().entries.first().map(|e| e.id.clone());
        if let Some(older) = older {
            let r = call(&s, &mut conn, json!({ "id": 14, "type": "discard_entry", "entry_id": older }));
            assert_eq!(r["error"], "denied");
        }
        let r = call(&s, &mut conn, json!({ "id": 15, "type": "discard_entry", "entry_id": entry }));
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(call(&s, &mut conn, json!({ "id": 16, "type": "credentials", "entry_id": entry,
            "url": "https://example.com" }))["error"], "not_found");
    }
}
