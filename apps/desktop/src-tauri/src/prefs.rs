//! What the app remembers between launches: the last database and key file (paths only, never a
//! password), the settings and the window's place. A missing or unreadable file is the same as
//! a first launch; a field missing from an older file takes its default.

use std::{fs, path::Path};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Seconds without input until the database locks; 0 = never (sleep and screen lock still lock).
    pub idle_lock_secs: u64,
    pub autosave: bool,
    /// Fetch the site icon after saving an entry that has a URL and the default icon.
    pub download_icons: bool,
    /// Seconds until a copied secret leaves the clipboard; 0 = never.
    pub clipboard_clear_secs: u64,
    pub quick_shortcut: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            idle_lock_secs: 300,
            autosave: true,
            download_icons: true,
            clipboard_clear_secs: 30,
            quick_shortcut: "Ctrl+Shift+Space".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowState {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub database: Option<String>,
    pub keyfile: Option<String>,
    /// Recently unlocked databases, newest first, for the unlock screen's quiet "Recent" list.
    pub recent: Vec<Recent>,
    pub settings: Settings,
    pub window: Option<WindowState>,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recent {
    pub database: String,
    pub keyfile: Option<String>,
}

const RECENT_MAX: usize = 5;

impl Prefs {
    /// Remembers a successful unlock: it is the last database and goes first in the recent list.
    pub fn remember(&mut self, database: String, keyfile: Option<String>) {
        self.recent.retain(|r| r.database != database);
        self.recent.insert(0, Recent { database: database.clone(), keyfile: keyfile.clone() });
        self.recent.truncate(RECENT_MAX);
        self.database = Some(database);
        self.keyfile = keyfile;
    }
}

const FILE: &str = "prefs.json";

pub fn load(dir: &Path) -> Prefs {
    fs::read(dir.join(FILE))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

/// Reads, changes and writes the file. Best effort: failing to remember must never fail the app.
pub fn update(dir: &Path, change: impl FnOnce(&mut Prefs)) {
    let mut p = load(dir);
    change(&mut p);
    if fs::create_dir_all(dir).is_ok() {
        if let Ok(json) = serde_json::to_vec_pretty(&p) {
            let _ = fs::write(dir.join(FILE), json);
        }
    }
}

/// Whether `shortcut` looks like "Ctrl+Shift+Space": at least one modifier and one key.
pub fn valid_shortcut(shortcut: &str) -> bool {
    let parts: Vec<&str> = shortcut.split('+').collect();
    parts.len() >= 2 && parts.iter().all(|p| !p.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_list_is_newest_first_without_duplicates_and_capped() {
        let mut p = Prefs::default();
        for i in 0..7 {
            p.remember(format!("/v{i}.kdbx"), None);
        }
        p.remember("/v5.kdbx".into(), Some("/k.keyx".into()));
        let names: Vec<_> = p.recent.iter().map(|r| r.database.as_str()).collect();
        assert_eq!(names, ["/v5.kdbx", "/v6.kdbx", "/v4.kdbx", "/v3.kdbx", "/v2.kdbx"]);
        assert_eq!(p.recent[0].keyfile.as_deref(), Some("/k.keyx"));
        assert_eq!(p.database.as_deref(), Some("/v5.kdbx"));
    }

    #[test]
    fn remembers_keeps_settings_and_survives_garbage() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), Prefs::default());
        update(dir.path(), |p| p.settings.idle_lock_secs = 60);
        update(dir.path(), |p| p.database = Some("/a/b.kdbx".into()));
        let p = load(dir.path());
        assert_eq!(p.database.as_deref(), Some("/a/b.kdbx"));
        assert_eq!(p.settings.idle_lock_secs, 60);
        fs::write(dir.path().join(FILE), "{ nope").unwrap();
        assert_eq!(load(dir.path()), Prefs::default());
    }

    #[test]
    fn an_older_file_gets_defaults_for_new_fields() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), r#"{"database":"/x.kdbx","keyfile":null}"#).unwrap();
        let p = load(dir.path());
        assert_eq!(p.settings, Settings::default());
        assert_eq!(p.window, None);
    }

    #[test]
    fn shortcuts_need_a_modifier() {
        assert!(valid_shortcut("Ctrl+Shift+Space"));
        assert!(!valid_shortcut("Space"));
        assert!(!valid_shortcut("Ctrl+"));
    }
}
