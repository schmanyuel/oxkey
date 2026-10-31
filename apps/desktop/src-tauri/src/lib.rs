mod session;

use std::sync::{Mutex, MutexGuard};

use oxkey_core::{EntryDetail, EntrySummary, GroupNode, Vault};
use serde::Serialize;
use session::{ApiError, Session, State};
use tauri::Manager;

type SessionState<'a> = tauri::State<'a, Mutex<Session>>;

fn lock<'a>(s: &SessionState<'a>) -> MutexGuard<'a, Session> {
    s.inner().lock().unwrap_or_else(|e| e.into_inner())
}

/// Runs a slow core call off the async runtime's threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, ApiError> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| ApiError::new("internal", &e.to_string()))
}

#[tauri::command]
fn state(session: SessionState) -> State {
    lock(&session).state()
}

#[tauri::command]
async fn unlock(
    session: SessionState<'_>,
    path: String,
    password: Option<String>,
    keyfile: Option<String>,
) -> Result<GroupNode, ApiError> {
    let attempt = lock(&session).begin_unlock()?;
    let result = blocking(move || Vault::open(path, password, keyfile)).await?;
    match lock(&session).finish_unlock(attempt, result) {
        Some(Ok(vault)) => Ok(vault.root()),
        Some(Err(e)) => Err(e),
        None => Err(ApiError::new("cancelled", "the database was locked meanwhile")),
    }
}

#[tauri::command]
fn lock_database(session: SessionState) {
    lock(&session).lock();
}

#[tauri::command]
fn tree(session: SessionState) -> Result<GroupNode, ApiError> {
    Ok(lock(&session).vault()?.0.root())
}

#[tauri::command]
fn search(session: SessionState, query: String) -> Result<Vec<EntrySummary>, ApiError> {
    Ok(lock(&session).vault()?.0.search(query))
}

/// The passkey's private key never goes to the webview.
#[tauri::command]
fn entry(session: SessionState, id: String) -> Result<EntryDetail, ApiError> {
    let mut detail = lock(&session).vault()?.0.entry(id)?;
    if let Some(p) = detail.passkey.as_mut() {
        p.private_key.clear();
    }
    Ok(detail)
}

#[derive(Serialize)]
struct Saved {
    /// Another app had changed the file and its changes were merged: reload the tree.
    tree: Option<GroupNode>,
}

#[tauri::command]
async fn save(session: SessionState<'_>) -> Result<Saved, ApiError> {
    let (vault, token) = lock(&session).vault()?;
    let merged = blocking(move || vault.save().map(|merged| merged.then(|| vault.root()))).await??;
    if !lock(&session).is_current(token) {
        return Err(ApiError::new("cancelled", "the database was locked meanwhile"));
    }
    Ok(Saved { tree: merged })
}

#[tauri::command]
fn is_dirty(session: SessionState) -> Result<bool, ApiError> {
    Ok(lock(&session).vault()?.0.is_dirty())
}

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            app.manage(Mutex::new(Session::default()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            state,
            unlock,
            lock_database,
            tree,
            search,
            entry,
            save,
            is_dirty
        ])
        .run(tauri::generate_context!())
        .expect("error while running Oxkey");
}
