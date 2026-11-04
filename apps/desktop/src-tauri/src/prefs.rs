//! What the app remembers between launches: the last database and key file. Paths only, never
//! a password. A missing or unreadable file is the same as a first launch.

use std::{fs, path::Path};

use serde::{Deserialize, Serialize};

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefs {
    pub database: Option<String>,
    pub keyfile: Option<String>,
}

const FILE: &str = "prefs.json";

pub fn load(dir: &Path) -> Prefs {
    fs::read(dir.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Best effort: failing to remember must never fail an unlock.
pub fn store(dir: &Path, prefs: &Prefs) {
    if fs::create_dir_all(dir).is_ok() {
        if let Ok(json) = serde_json::to_vec_pretty(prefs) {
            let _ = fs::write(dir.join(FILE), json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_and_survives_garbage() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), Prefs::default());
        let p = Prefs { database: Some("/a/b.kdbx".into()), keyfile: None };
        store(dir.path(), &p);
        assert_eq!(load(dir.path()), p);
        fs::write(dir.path().join(FILE), "{ nope").unwrap();
        assert_eq!(load(dir.path()), Prefs::default());
    }
}
