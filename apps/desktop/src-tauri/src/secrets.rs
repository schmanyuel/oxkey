//! Pairing secrets of browser extensions: the secret in the OS credential store (one item per
//! pairing, user = pairing id), the list of pairings (id, browser, date) in a small JSON file next
//! to the app data, since credential stores cannot be listed portably.

use std::{
    fs,
    path::PathBuf,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};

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

#[cfg(any(windows, target_os = "macos"))]
fn entry(id: &str) -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, id).map_err(|e| e.to_string())
}

impl SecretStore for CredentialStore {
    #[cfg(any(windows, target_os = "macos"))]
    fn put(&self, id: &str, browser: &str, secret: &[u8]) -> Result<(), String> {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        entry(id)?.set_secret(secret).map_err(|e| e.to_string())?;
        let mut list = self.read();
        let paired = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        list.push(Pairing { id: id.into(), browser: browser.into(), paired });
        self.write(&list)
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    fn put(&self, _id: &str, _browser: &str, _secret: &[u8]) -> Result<(), String> {
        let _ = (SERVICE, SystemTime::now(), UNIX_EPOCH); // ponytail: Secret Service arrives with the Linux port
        Err("no credential store on this platform yet".into())
    }

    #[cfg(any(windows, target_os = "macos"))]
    fn secret(&self, id: &str) -> Option<Vec<u8>> {
        // only pairings in the list count, so a stray credential cannot authenticate
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        self.read().iter().any(|p| p.id == id).then_some(())?;
        entry(id).ok()?.get_secret().ok()
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    fn secret(&self, _id: &str) -> Option<Vec<u8>> {
        None
    }

    fn remove(&self, id: &str) {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        #[cfg(any(windows, target_os = "macos"))]
        if let Ok(e) = entry(id) {
            let _ = e.delete_credential();
        }
        let list: Vec<Pairing> = self.read().into_iter().filter(|p| p.id != id).collect();
        let _ = self.write(&list);
    }
}
