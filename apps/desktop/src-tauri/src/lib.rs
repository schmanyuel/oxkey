mod bridge;
mod favicon;
mod integration;
mod platform;
mod qr;
mod prefs;
mod secrets;
mod session;
mod transport;

use std::sync::{Mutex, MutexGuard};

use oxkey_core::{
    AuditReport, BreachProbe, CsvTable, EntryDetail, EntryDraft, EntrySummary, GroupNode, ImportResult,
    Vault, VaultError,
};
use serde::{Deserialize, Serialize};
use session::{ApiError, Session, State};
use tauri::{AppHandle, Emitter, Manager, Runtime};

type SessionState<'a> = tauri::State<'a, Mutex<Session>>;
type SettingsState = Mutex<prefs::Settings>;

/// The current settings (defaults where the state is not managed, as in unit tests).
pub(crate) fn settings<R: Runtime>(app: &AppHandle<R>) -> prefs::Settings {
    app.try_state::<SettingsState>()
        .map(|s| s.lock().unwrap_or_else(|e| e.into_inner()).clone())
        .unwrap_or_default()
}

pub(crate) fn lock<'a>(s: &SessionState<'a>) -> MutexGuard<'a, Session> {
    s.inner().lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs a slow core call off the async runtime's threads.
async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> T + Send + 'static,
) -> Result<T, ApiError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| ApiError::new("internal", &e.to_string()))
}

#[tauri::command]
fn state(session: SessionState) -> State {
    lock(&session).state()
}

/// Opens (or creates) a database and makes it the session's. The KDF runs off the lock; a result
/// from an attempt that was locked away meanwhile is dropped.
async fn start_session(
    app: &AppHandle,
    session: &SessionState<'_>,
    path: String,
    keyfile: Option<String>,
    open: impl FnOnce() -> Result<std::sync::Arc<Vault>, VaultError> + Send + 'static,
) -> Result<GroupNode, ApiError> {
    let attempt = lock(session).begin_unlock()?;
    let name = std::path::Path::new(&path).file_name().map(|n| n.to_string_lossy().into_owned());
    let result = blocking(open).await?;
    // Bound first: a guard in the `match` head would live through the arms and deadlock on the next lock.
    let finished = lock(session).finish_unlock(attempt, result);
    match finished {
        Some(Ok(vault)) => {
            lock(session).set_database(name);
            if let Ok(dir) = app.path().app_config_dir() {
                prefs::update(&dir, |p| p.remember(path, keyfile));
            }
            Ok(vault.root())
        }
        Some(Err(e)) => Err(e),
        None => Err(ApiError::new("cancelled", "the database was locked meanwhile")),
    }
}

#[tauri::command]
async fn unlock(
    app: AppHandle,
    session: SessionState<'_>,
    path: String,
    password: Option<String>,
    keyfile: Option<String>,
) -> Result<GroupNode, ApiError> {
    let (p, k) = (path.clone(), keyfile.clone());
    start_session(&app, &session, path, keyfile, move || Vault::open(p, password, k)).await
}

/// Writes a new empty KDBX 4 database (replacing a file there; the dialog already asked) and opens it.
#[tauri::command]
async fn create_database(
    app: AppHandle,
    session: SessionState<'_>,
    path: String,
    password: String,
    keyfile: Option<String>,
    customer: bool,
) -> Result<GroupNode, ApiError> {
    let (p, k) = (path.clone(), keyfile.clone());
    start_session(&app, &session, path, keyfile, move || {
        let vault = Vault::create(p, password, k)?;
        if customer {
            vault.add_customer_template()?;
            vault.save()?;
        }
        Ok(vault)
    })
    .await
}

/// The database and key file of the last successful unlock, to prefill the unlock screen.
/// A file that has since been deleted is not offered.
#[tauri::command]
fn last_database(app: AppHandle) -> prefs::Prefs {
    let mut p = app.path().app_config_dir().map(|d| prefs::load(&d)).unwrap_or_default();
    p.window = None;
    let gone = |f: &Option<String>| f.as_deref().is_some_and(|f| !std::path::Path::new(f).exists());
    if gone(&p.database) { p.database = None; }
    if gone(&p.keyfile) { p.keyfile = None; }
    p.recent.retain(|r| std::path::Path::new(&r.database).exists());
    p
}

fn totp_now(fields: Vec<oxkey_core::CustomField>) -> Result<Option<oxkey_core::TotpCode>, ApiError> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    Ok(oxkey_core::totp(fields, now)?)
}

/// The current one-time code of an entry, or `None` when it has no TOTP secret.
#[tauri::command]
fn totp(session: SessionState, id: String) -> Result<Option<oxkey_core::TotpCode>, ApiError> {
    totp_now(lock(&session).vault()?.0.entry(id)?.custom_fields)
}

#[tauri::command]
fn generate_password(
    length: u32, lowercase: bool, uppercase: bool, digits: bool, symbols: bool, exclude_ambiguous: bool,
) -> Result<oxkey_core::GeneratedPassword, ApiError> {
    Ok(oxkey_core::generate_password(oxkey_core::PasswordOptions {
        length, lowercase, uppercase, digits, symbols, exclude_ambiguous,
    })?)
}

#[tauri::command]
fn generate_passphrase(words: u32, separator: String) -> Result<oxkey_core::GeneratedPassword, ApiError> {
    Ok(oxkey_core::generate_passphrase(words, separator)?)
}

/// A custom icon as a `data:` URL for an `<img>`. Sniffs PNG/JPEG/GIF/SVG/ICO from the bytes.
#[tauri::command]
fn custom_icon(session: SessionState, id: String) -> Result<String, ApiError> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let bytes = lock(&session).vault()?.0.custom_icon(id)?;
    let mime = match bytes.as_slice() {
        [0x89, b'P', ..] => "image/png",
        [0xFF, 0xD8, ..] => "image/jpeg",
        [b'G', b'I', b'F', ..] => "image/gif",
        [0, 0, 1, 0, ..] => "image/x-icon",
        b if b.starts_with(b"<") => "image/svg+xml",
        _ => "image/png",
    };
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

/// Writes an attachment to a path the user chose.
#[tauri::command]
async fn save_attachment(session: SessionState<'_>, id: String, name: String, path: String) -> Result<(), ApiError> {
    let vault = lock(&session).vault()?.0;
    blocking(move || -> Result<(), ApiError> {
        let data = vault.attachment(id, name)?;
        std::fs::write(path, data).map_err(|e| ApiError::new("io", &e.to_string()))
    })
    .await?
}

/// Attaches a file under its own name (replacing one with that name; the old version goes to history).
#[tauri::command]
fn add_attachment(app: AppHandle, session: SessionState, id: String, path: String) -> Result<Edited<()>, ApiError> {
    let p = std::path::Path::new(&path);
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let data = std::fs::read(p).map_err(|e| ApiError::new("io", &e.to_string()))?;
    mutate(&app, &session, |v| v.add_attachment(id, name, data))
}

#[tauri::command]
fn set_entry_icon(app: AppHandle, session: SessionState, id: String, icon: oxkey_core::EntryIcon) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| v.set_entry_icon(id, icon))
}

/// The site's icon as base64 PNG, fetched from the network. Only runs when the user asks for it.
#[tauri::command]
async fn fetch_favicon(url: String) -> Result<String, ApiError> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    blocking(move || favicon::fetch(&url))
        .await?
        .map(|png| STANDARD.encode(png))
        .map_err(|m| ApiError::new("not_found", &m))
}

/// Uses a PNG (base64, at most 256 KB; the core checks) as the entry's icon.
#[tauri::command]
fn set_entry_icon_png(app: AppHandle, session: SessionState, id: String, png: String) -> Result<Edited<String>, ApiError> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let png = STANDARD.decode(png).map_err(|_| ApiError::new("invalid", "not a valid image"))?;
    mutate(&app, &session, |v| v.set_entry_icon_image(id, png))
}

#[tauri::command]
fn set_group_icon(app: AppHandle, session: SessionState, id: String, icon: oxkey_core::EntryIcon) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| v.set_group_icon(id, icon))
}

/// Uses a PNG file (at most 256 KB; the core checks) as the entry's icon.
#[tauri::command]
fn set_entry_icon_image(app: AppHandle, session: SessionState, id: String, path: String) -> Result<Edited<String>, ApiError> {
    let png = std::fs::read(&path).map_err(|e| ApiError::new("io", &e.to_string()))?;
    mutate(&app, &session, |v| v.set_entry_icon_image(id, png))
}

#[tauri::command]
fn remove_attachment(app: AppHandle, session: SessionState, id: String, name: String) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| v.remove_attachment(id, name))
}

/// Saves an unsaved edit so locking or quitting never throws it away.
fn save_if_dirty(session: &Mutex<Session>) -> Result<(), ApiError> {
    let s = session.lock().unwrap_or_else(|e| e.into_inner());
    let Ok((vault, _)) = s.vault() else { return Ok(()) };
    drop(s);
    if vault.is_dirty() {
        vault.save()?;
    }
    Ok(())
}

/// Locks. Saves first unless `discard`; if that fails the database stays open so the UI can ask.
#[tauri::command]
async fn lock_database(app: AppHandle, discard: bool) -> Result<(), ApiError> {
    if !discard {
        let handle = app.clone();
        blocking(move || save_if_dirty(&handle.state::<Mutex<Session>>())).await??;
    }
    lock(&app.state::<Mutex<Session>>()).lock();
    platform::clear_if_ours(None);
    Ok(())
}

/// Quit after the user chose to drop unsaved changes.
#[tauri::command]
fn force_quit(app: AppHandle) {
    app.exit(0);
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Field {
    Username,
    Password,
    Url,
    Totp,
    Custom(String),
}

/// Copies a field without it ever reaching the webview.
#[tauri::command]
fn copy_field(app: AppHandle, session: SessionState, id: String, field: Field) -> Result<(), ApiError> {
    let detail = lock(&session).vault()?.0.entry(id)?;
    let text = match field {
        Field::Totp => totp_now(detail.custom_fields)?
            .ok_or_else(|| ApiError::new("not_found", "this entry has no one-time code"))?
            .code,
        Field::Username => detail.username,
        Field::Password => detail.password,
        Field::Url => detail.url,
        Field::Custom(key) => detail
            .custom_fields
            .into_iter()
            .find(|f| f.key == key)
            .map(|f| f.value)
            .ok_or_else(|| ApiError::new("not_found", "no such field"))?,
    };
    platform::copy_sensitive(&text, settings(&app).clipboard_clear_secs).map_err(|m| ApiError::new("clipboard", &m))
}

#[tauri::command]
fn tree(session: SessionState) -> Result<GroupNode, ApiError> {
    Ok(lock(&session).vault()?.0.root())
}

/// The recycle bin's group id, if the database has one. The UI must not guess it from a name.
#[tauri::command]
fn recycle_bin_id(session: SessionState) -> Result<Option<String>, ApiError> {
    Ok(lock(&session).vault()?.0.recycle_bin_id())
}

#[tauri::command]
fn search(session: SessionState, query: String) -> Result<Vec<EntrySummary>, ApiError> {
    Ok(lock(&session).vault()?.0.search(query))
}

/// An entry as the webview sees it: the TOTP settings (secret key included) stay in Rust.
#[derive(Serialize)]
struct EntryView {
    #[serde(flatten)]
    detail: EntryDetail,
    has_totp: bool,
}

/// The passkey's private key and the TOTP secret never go to the webview.
#[tauri::command]
fn entry(session: SessionState, id: String) -> Result<EntryView, ApiError> {
    let mut detail = lock(&session).vault()?.0.entry(id)?;
    if let Some(p) = detail.passkey.as_mut() {
        p.private_key.clear();
    }
    let before = detail.custom_fields.len();
    detail.custom_fields.retain(|f| !oxkey_core::is_totp_field(f.key.clone()));
    let has_totp = detail.custom_fields.len() != before;
    Ok(EntryView { detail, has_totp })
}

/// Older versions of an entry, newest first, with the same redactions as `entry`.
#[tauri::command]
fn entry_history(session: SessionState, id: String) -> Result<Vec<oxkey_core::HistoryVersion>, ApiError> {
    let mut versions = lock(&session).vault()?.0.entry_history(id)?;
    for v in &mut versions {
        v.entry.custom_fields.retain(|f| !oxkey_core::is_totp_field(f.key.clone()));
        if let Some(p) = v.entry.passkey.as_mut() {
            p.private_key.clear();
        }
    }
    versions.sort_by_key(|v| std::cmp::Reverse(v.index));
    Ok(versions)
}

#[tauri::command]
fn restore_version(app: AppHandle, session: SessionState, id: String, index: u32) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| v.restore_version(id, index))
}

/// Moves an entry or a group into another group.
#[tauri::command]
fn move_to_group(app: AppHandle, session: SessionState, id: String, group_id: String) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| v.move_to_group(id, group_id))
}

/// Writes the database as it is in memory to a new file, so a failed save never costs the edits.
#[tauri::command]
async fn save_copy(session: SessionState<'_>, path: String) -> Result<(), ApiError> {
    let vault = lock(&session).vault()?.0;
    blocking(move || -> Result<(), ApiError> {
        let bytes = vault.to_bytes()?;
        std::fs::write(path, bytes).map_err(|e| ApiError::new("io", &e.to_string()))
    })
    .await?
}

/// New master password and/or key file; saves right away (slow: key derivation).
#[tauri::command]
async fn change_credentials(
    session: SessionState<'_>,
    password: Option<String>,
    keyfile: Option<String>,
) -> Result<(), ApiError> {
    let (vault, token) = lock(&session).vault()?;
    blocking(move || vault.change_credentials(password, keyfile)).await??;
    if !lock(&session).is_current(token) {
        return Err(ApiError::new("cancelled", "the database was locked meanwhile"));
    }
    Ok(())
}

#[tauri::command]
fn needs_format_upgrade(session: SessionState) -> Result<bool, ApiError> {
    Ok(lock(&session).vault()?.0.needs_format_upgrade())
}

/// KDBX 3 to 4; the caller asked the user first. The next save writes the new format.
#[tauri::command]
fn upgrade_format(app: AppHandle, session: SessionState) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| {
        v.upgrade_format();
        Ok(())
    })
}

/// The text of the QR code in a PNG file, to fill the one-time code setup.
#[tauri::command]
async fn read_qr_file(path: String) -> Result<String, ApiError> {
    blocking(move || qr::read_file(&path)).await?.map_err(|m| ApiError::new("invalid", &m))
}

/// The text of the QR code in the screenshot on the clipboard.
#[tauri::command]
async fn read_qr_clipboard() -> Result<String, ApiError> {
    blocking(qr::read_clipboard).await?.map_err(|m| ApiError::new("invalid", &m))
}

/// Checks a secret key or `otpauth://` URI the way saving does, so the editor can say so at once.
#[tauri::command]
fn check_totp(input: String) -> Result<(), ApiError> {
    oxkey_core::set_totp(vec![], input, String::new(), String::new())?;
    Ok(())
}

/// The webview's custom fields hold no TOTP settings. Puts the entry's own back, or applies
/// `totp` (a secret key or URI; empty removes; `None` keeps what is there).
fn with_totp(vault: &Vault, mut draft: EntryDraft, totp: Option<String>) -> Result<EntryDraft, ApiError> {
    let existing = match &draft.id {
        Some(id) => vault.entry(id.clone())?.custom_fields,
        None => vec![],
    };
    let (kept, others): (Vec<_>, Vec<_>) =
        existing.into_iter().partition(|f| oxkey_core::is_totp_field(f.key.clone()));
    if draft.custom_fields.is_none() && totp.is_none() {
        return Ok(draft);
    }
    let mut fields = draft.custom_fields.take().unwrap_or(others);
    fields.extend(match totp {
        None => kept,
        Some(input) => oxkey_core::set_totp(kept, input, draft.title.clone(), draft.username.clone())?,
    });
    draft.custom_fields = Some(fields);
    Ok(draft)
}

#[derive(Serialize, Clone)]
struct Saved {
    /// Another app had changed the file and its changes were merged: reload the tree.
    tree: Option<GroupNode>,
}

#[tauri::command]
async fn save(session: SessionState<'_>) -> Result<Saved, ApiError> {
    let (vault, token) = lock(&session).vault()?;
    let merged =
        blocking(move || vault.save().map(|merged| merged.then(|| vault.root()))).await??;
    if !lock(&session).is_current(token) {
        return Err(ApiError::new(
            "cancelled",
            "the database was locked meanwhile",
        ));
    }
    Ok(Saved { tree: merged })
}

/// What the webview needs after an edit: the new tree and whether anything is unsaved.
#[derive(Serialize)]
struct Edited<T> {
    value: T,
    tree: GroupNode,
    dirty: bool,
}

/// Every edit goes through here: run it, report the new state, then save in the background.
pub(crate) fn mutate<R: Runtime, T>(
    app: &AppHandle<R>,
    session: &SessionState,
    edit: impl FnOnce(&Vault) -> Result<T, VaultError>,
) -> Result<Edited<T>, ApiError> {
    let vault = lock(session).vault()?.0;
    let value = edit(&vault)?;
    let edited = Edited {
        value,
        tree: vault.root(),
        dirty: vault.is_dirty(),
    };
    if settings(app).autosave && lock(session).request_autosave() {
        spawn_autosave(app.clone());
    }
    Ok(edited)
}

fn spawn_autosave<R: Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        let session = app.state::<Mutex<Session>>();
        loop {
            let current = lock(&session).vault();
            if let Ok((vault, token)) = current {
                let saved =
                    blocking(move || vault.save().map(|merged| merged.then(|| vault.root()))).await;
                if lock(&session).is_current(token) {
                    let _ = match saved {
                        Ok(Ok(tree)) => app.emit("saved", Saved { tree }),
                        Ok(Err(e)) => app.emit("save-failed", ApiError::from(e)),
                        Err(e) => app.emit("save-failed", e),
                    };
                }
            }
            if !lock(&session).autosave_done() {
                break;
            }
        }
    });
}

#[tauri::command]
fn save_entry(
    app: AppHandle,
    session: SessionState,
    group_id: String,
    draft: EntryDraft,
    totp: Option<String>,
) -> Result<Edited<String>, ApiError> {
    mutate(&app, &session, |v| {
        let draft = with_totp(v, draft, totp).map_err(|e| VaultError::InvalidOperation { message: e.message })?;
        v.save_entry(group_id, draft)
    })
}

/// Whether the open database is `save_only` (never offered for filling); `None` while locked.
#[tauri::command]
fn get_save_only(session: SessionState) -> Option<bool> {
    lock(&session).vault().ok().map(|v| v.0.save_only())
}

#[tauri::command]
fn set_save_only(app: AppHandle, session: SessionState, on: bool) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| {
        v.set_save_only(on);
        Ok(())
    })
}

#[tauri::command]
fn delete_entry(app: AppHandle, session: SessionState, id: String) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| v.delete_entry(id))
}

#[tauri::command]
fn restore(app: AppHandle, session: SessionState, id: String) -> Result<Edited<String>, ApiError> {
    mutate(&app, &session, |v| v.restore(id))
}

#[tauri::command]
fn empty_recycle_bin(app: AppHandle, session: SessionState) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| v.empty_recycle_bin())
}

#[tauri::command]
fn create_group(
    app: AppHandle,
    session: SessionState,
    parent_id: String,
    name: String,
) -> Result<Edited<String>, ApiError> {
    mutate(&app, &session, |v| v.create_group(parent_id, name))
}

#[tauri::command]
fn rename_group(
    app: AppHandle,
    session: SessionState,
    id: String,
    name: String,
) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| v.rename_group(id, name))
}

#[tauri::command]
fn delete_group(app: AppHandle, session: SessionState, id: String) -> Result<Edited<()>, ApiError> {
    mutate(&app, &session, |v| v.delete_group(id))
}

#[tauri::command]
fn is_dirty(session: SessionState) -> Result<bool, ApiError> {
    Ok(lock(&session).vault()?.0.is_dirty())
}

const QUICK: &str = "quick";

/// Hides the quick-search window; the webview forgets its results when it hears `quick-closed`.
/// Reads an export (CSV, Bitwarden JSON, KeePass XML, 1Password .1pux) for the review dialog.
/// Nothing is written until `import_csv`.
#[tauri::command]
async fn read_import(path: String) -> Result<CsvTable, ApiError> {
    Ok(blocking(move || oxkey_core::read_import_file(path)).await??)
}

#[tauri::command]
fn import_csv(
    app: AppHandle,
    session: SessionState,
    parent_id: String,
    group_name: String,
    table: CsvTable,
) -> Result<Edited<ImportResult>, ApiError> {
    mutate(&app, &session, |v| v.import_csv(parent_id, group_name, table))
}

/// Weak and reused passwords. Slow for big databases, so off the async runtime.
#[tauri::command]
async fn audit(session: SessionState<'_>) -> Result<AuditReport, ApiError> {
    let vault = lock(&session).vault()?.0;
    blocking(move || vault.audit()).await
}

/// The distinct five-character SHA-1 prefixes the breach check asks the service about. The webview
/// makes the request (the app's one network access besides icons, only when asked); the matching
/// below stays here, so no password hash ever reaches the webview.
#[tauri::command]
async fn breach_prefixes(session: SessionState<'_>) -> Result<Vec<String>, ApiError> {
    let vault = lock(&session).vault()?.0;
    blocking(move || {
        let mut prefixes: Vec<String> = vault.breach_probes().into_iter().map(|p| p.prefix).collect();
        prefixes.sort();
        prefixes.dedup();
        prefixes
    })
    .await
}

#[derive(Serialize, Debug, PartialEq)]
struct BreachHit {
    entry_id: String,
    count: u64,
}

/// Entries whose password is listed in the service's answer for `prefix`.
fn breach_hits(probes: Vec<BreachProbe>, prefix: &str, response: &str) -> Vec<BreachHit> {
    probes
        .into_iter()
        .filter(|p| p.prefix == prefix)
        .filter_map(|p| {
            let count = oxkey_core::breach_count(response.to_string(), p.suffix);
            (count > 0).then_some(BreachHit { entry_id: p.entry_id, count })
        })
        .collect()
}

#[tauri::command]
async fn breach_matches(
    session: SessionState<'_>,
    prefix: String,
    response: String,
) -> Result<Vec<BreachHit>, ApiError> {
    let vault = lock(&session).vault()?.0;
    blocking(move || breach_hits(vault.breach_probes(), &prefix, &response)).await
}

#[tauri::command]
fn hide_quick(app: AppHandle) {
    if let Some(w) = app.get_webview_window(QUICK) {
        let _ = w.hide();
        let _ = app.emit("quick-closed", ());
    }
}

/// The global shortcut toggles a small floating search window (same webview app, `#quick`).
/// While locked it brings up the main window for the password instead.
fn setup_quick_search(app: &AppHandle) -> tauri::Result<()> {
    tauri::WebviewWindowBuilder::new(app, QUICK, tauri::WebviewUrl::App("index.html#quick".into()))
        .title("Oxkey Quick Search")
        .inner_size(560.0, 380.0)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .content_protected(true)
        .visible(false)
        .center()
        .build()?;
    // A shortcut another app already holds must not stop the app from starting.
    let _ = bind_quick_shortcut(app, &settings(app).quick_shortcut);
    Ok(())
}

/// Makes `shortcut` toggle the quick-search window (or bring up the main window while locked).
fn bind_quick_shortcut(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
    let handle = app.clone();
    app.global_shortcut()
        .on_shortcut(shortcut, move |_, _, event| {
            if event.state != ShortcutState::Pressed {
                return;
            }
            let Some(quick) = handle.get_webview_window(QUICK) else { return };
            if quick.is_visible().unwrap_or(false) {
                hide_quick(handle.clone());
            } else if lock(&handle.state::<Mutex<Session>>()).state() == State::Unlocked {
                let _ = quick.center();
                let _ = quick.show();
                let _ = quick.set_focus();
                let _ = handle.emit("quick-opened", ());
            } else if let Some(main) = handle.get_webview_window("main") {
                let _ = main.show();
                let _ = main.unminimize();
                let _ = main.set_focus();
            }
        })
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings(app: AppHandle) -> prefs::Settings {
    settings(&app)
}

/// Applies and remembers new settings. A shortcut that is invalid or taken by another app is
/// refused and the old one stays.
#[tauri::command]
fn set_settings(app: AppHandle, new: prefs::Settings) -> Result<prefs::Settings, ApiError> {
    use tauri_plugin_global_shortcut::GlobalShortcutExt;
    let old = settings(&app);
    if new.quick_shortcut != old.quick_shortcut {
        let bad = |m: &str| ApiError::new("shortcut", m);
        if !prefs::valid_shortcut(&new.quick_shortcut) {
            return Err(bad("Use at least one modifier key and one other key."));
        }
        let _ = app.global_shortcut().unregister(old.quick_shortcut.as_str());
        if bind_quick_shortcut(&app, &new.quick_shortcut).is_err() {
            let _ = bind_quick_shortcut(&app, &old.quick_shortcut);
            return Err(bad("That shortcut is taken by another app or not valid."));
        }
    }
    *app.state::<SettingsState>().lock().unwrap_or_else(|e| e.into_inner()) = new.clone();
    if let Ok(dir) = app.path().app_config_dir() {
        prefs::update(&dir, |p| p.settings = new.clone());
    }
    Ok(new)
}

/// The browser integration while it is on: the pairing store and the task serving the endpoint.
struct BrowserState {
    data_dir: std::path::PathBuf,
    store: std::sync::Arc<secrets::CredentialStore>,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

/// Starts answering the browser extension (pipe/socket, pairing prompt, secret store).
fn start_browser_bridge(app: &AppHandle) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
    let state = app.state::<BrowserState>();
    let confirm = {
        let app = app.clone();
        move |browser: &str, code: &str| {
            app.dialog()
                .message(format!(
                    "{browser} wants to connect to Oxkey.\n\nThe extension shows the code {code}. Only pair if it matches."
                ))
                .title("Pair browser")
                .buttons(MessageDialogButtons::OkCancelCustom("Pair".into(), "Cancel".into()))
                .blocking_show()
        }
    };
    let open_main = {
        let app = app.clone();
        move || {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }
    };
    let bridge = std::sync::Arc::new(bridge::Bridge::new(
        app.clone(),
        state.store.clone(),
        Box::new(confirm),
        Box::new(open_main),
    ));
    // Fails when another Oxkey already serves the endpoint; then that one answers the browser.
    let task = tauri::async_runtime::spawn(async move {
        let _ = transport::listen(bridge).await;
    });
    let old = state.task.lock().unwrap_or_else(|e| e.into_inner()).replace(task);
    if let Some(old) = old {
        old.abort();
    }
}

#[derive(Serialize)]
struct BrowserSettings {
    enabled: bool,
    pairings: Vec<secrets::Pairing>,
}

#[tauri::command]
fn browser_integration(state: tauri::State<BrowserState>) -> BrowserSettings {
    BrowserSettings { enabled: integration::enabled(&state.data_dir), pairings: state.store.list() }
}

#[tauri::command]
fn set_browser_integration(app: AppHandle, enabled: bool) -> Result<(), ApiError> {
    let state = app.state::<BrowserState>();
    let fail = |m: String| ApiError::new("io", &m);
    if enabled {
        integration::register(&state.data_dir, true).map_err(fail)?;
        integration::save_enabled(&state.data_dir, true).map_err(fail)?;
        start_browser_bridge(&app);
    } else {
        integration::save_enabled(&state.data_dir, false).map_err(fail)?;
        if let Some(task) = state.task.lock().unwrap_or_else(|e| e.into_inner()).take() {
            task.abort();
        }
        integration::register(&state.data_dir, false).map_err(fail)?;
    }
    Ok(())
}

#[tauri::command]
fn remove_pairing(state: tauri::State<BrowserState>, id: String) {
    use bridge::SecretStore;
    state.store.remove(&id);
}

/// Locks after the configured idle time without input, when the Windows session locks, and after the
/// machine slept (a tick that arrives much later than scheduled). Skips while an edit is
/// unsaved (auto-save is running or failed), so a lock never throws edits away; it retries on
/// the next tick.
fn spawn_idle_lock(app: AppHandle) {
    const TICK: std::time::Duration = std::time::Duration::from_secs(5);
    std::thread::spawn(move || {
        let mut last = std::time::Instant::now();
        loop {
            std::thread::sleep(TICK);
            let slept = last.elapsed() > TICK * 3;
            last = std::time::Instant::now();
            let limit = settings(&app).idle_lock_secs;
            let idle = limit > 0 && platform::idle_seconds().is_some_and(|s| s >= limit);
            if !(idle || slept || platform::session_locked()) {
                continue;
            }
            let session = app.state::<Mutex<Session>>();
            let mut s = lock(&session);
            if s.state() != State::Unlocked || s.vault().is_ok_and(|(v, _)| v.is_dirty()) {
                continue;
            }
            s.lock();
            drop(s);
            platform::clear_if_ours(None);
            let _ = app.emit("locked", ());
        }
    });
}

/// Puts the main window back where the user left it, unless that place is off every screen now.
fn restore_window(app: &AppHandle, w: &tauri::WebviewWindow) {
    let Some(st) = app.path().app_config_dir().ok().and_then(|d| prefs::load(&d).window) else { return };
    let on_screen = w.available_monitors().unwrap_or_default().iter().any(|m| {
        let (p, z) = (m.position(), m.size());
        // the window's title bar corner must be reachable
        st.x + 40 >= p.x && st.x + 40 < p.x + z.width as i32 && st.y >= p.y && st.y < p.y + z.height as i32 - 40
    });
    let _ = w.set_size(tauri::PhysicalSize::new(st.width.max(720), st.height.max(480)));
    if on_screen {
        let _ = w.set_position(tauri::PhysicalPosition::new(st.x, st.y));
    }
    if st.maximized {
        let _ = w.maximize();
    }
}

/// Remembers the window's place. While maximized only the flag changes, so un-maximizing comes
/// back to the old size; a minimized window has no meaningful position and is skipped.
fn remember_window(app: &AppHandle, w: &tauri::WebviewWindow) {
    if w.is_minimized().unwrap_or(false) {
        return;
    }
    let (Ok(pos), Ok(size), Ok(maximized)) = (w.outer_position(), w.inner_size(), w.is_maximized()) else { return };
    let Ok(dir) = app.path().app_config_dir() else { return };
    prefs::update(&dir, |p| {
        p.window = Some(match (maximized, p.window) {
            (true, Some(old)) => prefs::WindowState { maximized: true, ..old },
            _ => prefs::WindowState { x: pos.x, y: pos.y, width: size.width, height: size.height, maximized },
        });
    });
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            app.manage(Mutex::new(Session::default()));
            let stored = app.path().app_config_dir().map(|d| prefs::load(&d).settings).unwrap_or_default();
            app.manage::<SettingsState>(Mutex::new(stored));
            // A password manager's window should not show up in screenshots or screen shares.
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_content_protected(true);
                restore_window(app.handle(), &w);
            }
            spawn_idle_lock(app.handle().clone());
            setup_quick_search(app.handle())?;
            let data_dir = app.path().app_data_dir()?;
            app.manage(BrowserState {
                store: std::sync::Arc::new(secrets::CredentialStore::new(data_dir.clone())),
                task: Mutex::new(None),
                data_dir: data_dir.clone(),
            });
            if integration::enabled(&data_dir) {
                let _ = integration::register(&data_dir, true); // the app may have moved
                start_browser_bridge(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == QUICK {
                if let tauri::WindowEvent::Focused(false) = event {
                    hide_quick(window.app_handle().clone());
                }
                return;
            }
            // The hidden quick-search window must not keep the app alive.
            if let tauri::WindowEvent::Destroyed = event {
                window.app_handle().exit(0);
            }
            // Closing with an unsaved edit saves first; if that fails the window stays open
            // and the webview asks whether to quit anyway.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle().clone();
                if let Some(w) = app.get_webview_window("main") {
                    remember_window(&app, &w);
                }
                if app.state::<Mutex<Session>>().lock().is_ok_and(|s| {
                    s.vault().is_ok_and(|(v, _)| v.is_dirty())
                }) {
                    api.prevent_close();
                    std::thread::spawn(move || {
                        match save_if_dirty(&app.state::<Mutex<Session>>()) {
                            Ok(()) => app.exit(0),
                            Err(e) => {
                                let _ = app.emit("close-failed", e.message);
                            }
                        }
                    });
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            state,
            unlock,
            create_database,
            get_save_only,
            set_save_only,
            last_database,
            get_settings,
            set_settings,
            totp,
            check_totp,
            read_qr_file,
            read_qr_clipboard,
            entry_history,
            restore_version,
            move_to_group,
            save_copy,
            change_credentials,
            needs_format_upgrade,
            upgrade_format,
            generate_password,
            generate_passphrase,
            custom_icon,
            save_attachment,
            add_attachment,
            remove_attachment,
            set_entry_icon,
            set_group_icon,
            set_entry_icon_image,
            fetch_favicon,
            set_entry_icon_png,
            lock_database,
            force_quit,
            hide_quick,
            browser_integration,
            set_browser_integration,
            remove_pairing,
            copy_field,
            tree,
            recycle_bin_id,
            search,
            entry,
            save,
            save_entry,
            delete_entry,
            restore,
            empty_recycle_bin,
            create_group,
            rename_group,
            delete_group,
            read_import,
            import_csv,
            audit,
            breach_prefixes,
            breach_matches,
            is_dirty
        ])
        .run(tauri::generate_context!())
        .expect("error while running Oxkey");
}

#[cfg(test)]
mod tests {
    use std::{fs, sync::mpsc, time::Duration};

    use tauri::Listener;

    use super::*;

    const PASSWORD: &str = "weakbox-test";

    #[test]
    fn an_edit_is_saved_in_the_background() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx").to_str().unwrap().to_string();
        fs::copy(
            format!(
                "{}/../../../core/tests/fixtures/kdbx4-password.kdbx",
                env!("CARGO_MANIFEST_DIR")
            ),
            &path,
        )
        .unwrap();

        let app = tauri::test::mock_app();
        app.manage(Mutex::new(Session::default()));
        let handle = app.handle().clone();
        let session = handle.state::<Mutex<Session>>();
        {
            let mut s = lock(&session);
            let attempt = s.begin_unlock().unwrap();
            let opened = Vault::open(path.clone(), Some(PASSWORD.into()), None);
            s.finish_unlock(attempt, opened).unwrap().ok().unwrap();
        }
        let (saved_tx, saved_rx) = mpsc::channel();
        handle.listen("saved", move |_| saved_tx.send(()).unwrap());

        let root = lock(&session).vault().ok().unwrap().0.root().id;
        let edited = mutate(&handle, &session, |v| {
            v.create_group(root, "From desktop".into())
        })
        .ok()
        .unwrap();
        assert!(edited.dirty);
        assert!(edited
            .tree
            .children
            .iter()
            .any(|g| g.name == "From desktop"));

        saved_rx.recv_timeout(Duration::from_secs(60)).unwrap();
        let reopened = Vault::open(path, Some(PASSWORD.into()), None).unwrap();
        assert!(reopened
            .root()
            .children
            .iter()
            .any(|g| g.name == "From desktop"));
    }

    #[test]
    fn locking_saves_an_unsaved_edit_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx").to_str().unwrap().to_string();
        fs::copy(
            format!("{}/../../../core/tests/fixtures/kdbx4-password.kdbx", env!("CARGO_MANIFEST_DIR")),
            &path,
        )
        .unwrap();
        let session = Mutex::new(Session::default());
        let vault = {
            let mut s = session.lock().unwrap();
            let attempt = s.begin_unlock().unwrap();
            let opened = Vault::open(path.clone(), Some(PASSWORD.into()), None);
            s.finish_unlock(attempt, opened).unwrap().ok().unwrap()
        };
        vault.create_group(vault.root().id, "Unsaved".into()).unwrap();
        assert!(vault.is_dirty());
        save_if_dirty(&session).ok().unwrap();
        assert!(!vault.is_dirty());
        let reopened = Vault::open(path, Some(PASSWORD.into()), None).unwrap();
        assert!(reopened.root().children.iter().any(|g| g.name == "Unsaved"));
    }

    #[test]
    fn breach_hits_match_the_suffix_within_the_prefix_only() {
        let probe = |id: &str, prefix: &str, suffix: &str| BreachProbe {
            entry_id: id.into(),
            prefix: prefix.into(),
            suffix: suffix.into(),
        };
        let probes = vec![probe("a", "ABCDE", "111"), probe("b", "ABCDE", "222"), probe("c", "FFFFF", "111")];
        let hits = breach_hits(probes, "ABCDE", "111:42\r\n333:0\r\n222:0");
        assert_eq!(hits, vec![BreachHit { entry_id: "a".into(), count: 42 }]);
    }

    #[test]
    fn import_adds_the_rows_as_one_edit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx").to_str().unwrap().to_string();
        fs::copy(
            format!("{}/../../../core/tests/fixtures/kdbx4-password.kdbx", env!("CARGO_MANIFEST_DIR")),
            &path,
        )
        .unwrap();
        let app = tauri::test::mock_app();
        app.manage(Mutex::new(Session::default()));
        let handle = app.handle().clone();
        let session = handle.state::<Mutex<Session>>();
        {
            let mut s = lock(&session);
            let attempt = s.begin_unlock().unwrap();
            let opened = Vault::open(path, Some(PASSWORD.into()), None);
            s.finish_unlock(attempt, opened).unwrap().ok().unwrap();
        }
        let table = oxkey_core::read_import("Title,Username,Password\nSite,me,hunter2\n".into()).unwrap();
        let root = lock(&session).vault().ok().unwrap().0.root().id;
        let edited = mutate(&handle, &session, |v| v.import_csv(root, "Imported".into(), table))
            .ok()
            .unwrap();
        assert_eq!(edited.value.entries, 1);
        assert!(edited.dirty);
    }

    #[test]
    fn editor_saves_keep_set_and_remove_totp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.kdbx").to_str().unwrap().to_string();
        let vault = Vault::create(path, PASSWORD.into(), None).unwrap();
        let root = vault.root().id;
        let draft = |id: Option<String>| EntryDraft {
            id,
            title: "Site".into(),
            username: "me".into(),
            password: "pw".into(),
            url: String::new(),
            notes: String::new(),
            custom_fields: Some(vec![]),
            tags: None,
            extra_urls: None,
        };
        let code = |id: &str| oxkey_core::totp(vault.entry(id.into()).unwrap().custom_fields, 0).unwrap();

        let d = with_totp(&vault, draft(None), Some("jbsw y3dp ehpk 3pxp".into())).unwrap();
        let id = vault.save_entry(root, d).unwrap();
        assert!(code(&id).is_some());
        // an edit that does not touch the one-time code keeps it
        let d = with_totp(&vault, draft(Some(id.clone())), None).unwrap();
        vault.save_entry(vault.root().id, d).unwrap();
        assert!(code(&id).is_some());
        // an empty input removes it
        let d = with_totp(&vault, draft(Some(id.clone())), Some(String::new())).unwrap();
        vault.save_entry(vault.root().id, d).unwrap();
        assert!(code(&id).is_none());
        assert!(check_totp("not base32 !!".into()).is_err());
    }
}
