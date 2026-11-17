//! Pairing secrets of browser extensions: the secret in the OS credential store (one item per
//! pairing, user = pairing id), the list of pairings (id, browser, date) in a small JSON file next
//! to the app data, since credential stores cannot be listed portably.

use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use serde::{Deserialize, Serialize};

use crate::bridge::SecretStore;

const SERVICE: &str = "dev.oxkey.browser-pairing";

#[derive(Serialize, Deserialize, Clone)]
pub struct Pairing {
    pub id: String,
    pub browser: String,
    /// Unix seconds.
    pub paired: u64,
}

pub struct CredentialStore {
    index: PathBuf,
    lock: Mutex<()>,
}

impl CredentialStore {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { index: data_dir.join("pairings.json"), lock: Mutex::new(()) }
    }

    pub fn list(&self) -> Vec<Pairing> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.read()
    }

    fn read(&self) -> Vec<Pairing> {
        fs::read(&self.index).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    fn write(&self, list: &[Pairing]) -> Result<(), String> {
        if let Some(dir) = self.index.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        fs::write(&self.index, serde_json::to_vec(list).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
}

fn entry(id: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, id).map_err(|e| e.to_string())
}

impl SecretStore for CredentialStore {
    fn put(&self, id: &str, browser: &str, secret: &[u8]) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        // stored as base64 text: the Secret Service (KDE ksecretd) rejects non-UTF-8 values
        entry(id)?.set_password(&B64.encode(secret)).map_err(|e| e.to_string())?;
        let mut list = self.read();
        let paired = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        list.push(Pairing { id: id.into(), browser: browser.into(), paired });
        self.write(&list)
    }

    fn secret(&self, id: &str) -> Option<Vec<u8>> {
        // only pairings in the list count, so a stray credential cannot authenticate
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.read().iter().any(|p| p.id == id).then_some(())?;
        let e = entry(id).ok()?;
        match e.get_password().ok().and_then(|t| B64.decode(t).ok()) {
            Some(s) => Some(s),
            // pairings made before the base64 format hold the raw bytes
            None => e.get_secret().ok(),
        }
    }

    fn remove(&self, id: &str) {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        if let Ok(e) = entry(id) {
            let _ = e.delete_credential();
        }
        let list: Vec<Pairing> = self.read().into_iter().filter(|p| p.id != id).collect();
        let _ = self.write(&list);
    }
}
