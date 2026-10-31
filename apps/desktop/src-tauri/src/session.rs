//! Which database is open and in what state. Orchestration only: dirty tracking, save and merge,
//! atomic write and every edit are `oxkey-core` calls. Slow core calls (the KDF) run outside the
//! lock, so a result can arrive after the session was locked or reopened; the `attempt` token
//! makes those results get dropped (same idea as `VaultSession.swift`).

use std::sync::Arc;

use oxkey_core::{Vault, VaultError};
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Locked,
    Unlocking,
    Unlocked,
}

/// Error sent to the webview. `kind` is stable for code, `message` is for people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApiError {
    pub kind: &'static str,
    pub message: String,
}

impl ApiError {
    pub fn new(kind: &'static str, message: &str) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl From<VaultError> for ApiError {
    fn from(e: VaultError) -> Self {
        let kind = match e {
            VaultError::WrongCredentials => "wrong_credentials",
            VaultError::InvalidFile { .. } => "invalid_file",
            VaultError::Io { .. } => "io",
            VaultError::NotFound { .. } => "not_found",
            VaultError::ChangedOnDisk => "changed_on_disk",
            VaultError::InvalidOperation { .. } => "invalid_operation",
        };
        Self {
            kind,
            message: e.to_string(),
        }
    }
}

pub struct Session {
    state: State,
    vault: Option<Arc<Vault>>,
    attempt: u64,
    /// An auto-save loop is running, and an edit came in while it was.
    autosaving: bool,
    autosave_again: bool,
    /// File name of the open database, for the browser extension's status line.
    database: Option<String>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            state: State::Locked,
            vault: None,
            attempt: 0,
            autosaving: false,
            autosave_again: false,
            database: None,
        }
    }
}

impl Session {
    pub fn state(&self) -> State {
        self.state
    }

    /// Marks an unlock as running and returns its token; refuses unless locked.
    pub fn begin_unlock(&mut self) -> Result<u64, ApiError> {
        if self.state != State::Locked {
            return Err(ApiError::new("busy", "a database is already open"));
        }
        self.state = State::Unlocking;
        self.attempt += 1;
        Ok(self.attempt)
    }

    /// Applies the result of an unlock. A result from an attempt that was locked away meanwhile
    /// is dropped and reported as `None`.
    pub fn finish_unlock(
        &mut self,
        attempt: u64,
        result: Result<Arc<Vault>, VaultError>,
    ) -> Option<Result<Arc<Vault>, ApiError>> {
        if attempt != self.attempt || self.state != State::Unlocking {
            return None;
        }
        Some(match result {
            Ok(vault) => {
                self.state = State::Unlocked;
                self.vault = Some(vault.clone());
                Ok(vault)
            }
            Err(e) => {
                self.state = State::Locked;
                Err(e.into())
            }
        })
    }

    pub fn database(&self) -> Option<&str> {
        self.database.as_deref().filter(|_| self.state == State::Unlocked)
    }

    pub fn set_database(&mut self, name: Option<String>) {
        self.database = name;
    }

    /// Drops the vault (its keys with it) and invalidates every running attempt.
    pub fn lock(&mut self) {
        self.attempt += 1;
        self.state = State::Locked;
        self.vault = None;
    }

    /// The open vault and the token of the session it belongs to.
    pub fn vault(&self) -> Result<(Arc<Vault>, u64), ApiError> {
        match (&self.vault, self.state) {
            (Some(v), State::Unlocked) => Ok((v.clone(), self.attempt)),
            _ => Err(ApiError::new("locked", "no database is open")),
        }
    }

    /// An edit wants a save. Returns `true` if the caller must start the save loop; otherwise a
    /// running loop saves again when its current save is done, so a burst of edits costs one
    /// extra save, not one per edit.
    pub fn request_autosave(&mut self) -> bool {
        if self.autosaving {
            self.autosave_again = true;
            return false;
        }
        self.autosaving = true;
        true
    }

    /// The save loop finished one save. Returns `true` if it must save again.
    pub fn autosave_done(&mut self) -> bool {
        if self.autosave_again {
            self.autosave_again = false;
            return true;
        }
        self.autosaving = false;
        false
    }

    /// Whether results computed for `attempt` still belong to the open session.
    pub fn is_current(&self, attempt: u64) -> bool {
        self.attempt == attempt && self.state == State::Unlocked
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "weakbox-test";

    fn fixture() -> String {
        format!(
            "{}/../../../core/tests/fixtures/kdbx4-password.kdbx",
            env!("CARGO_MANIFEST_DIR")
        )
    }

    fn open() -> Result<Arc<Vault>, VaultError> {
        Vault::open(fixture(), Some(PASSWORD.into()), None)
    }

    #[test]
    fn unlock_then_lock_clears_the_vault() {
        let mut s = Session::default();
        let a = s.begin_unlock().unwrap();
        assert_eq!(s.state(), State::Unlocking);
        assert!(s.finish_unlock(a, open()).unwrap().is_ok());
        assert_eq!(s.state(), State::Unlocked);
        assert!(s.vault().is_ok());

        s.lock();
        assert_eq!(s.state(), State::Locked);
        assert_eq!(s.vault().err().unwrap().kind, "locked");
    }

    #[test]
    fn wrong_password_returns_to_locked() {
        let mut s = Session::default();
        let a = s.begin_unlock().unwrap();
        let bad = Vault::open(fixture(), Some("nope".into()), None);
        let err = s.finish_unlock(a, bad).unwrap().err().unwrap();
        assert_eq!(err.kind, "wrong_credentials");
        assert_eq!(s.state(), State::Locked);
        assert!(s.begin_unlock().is_ok());
    }

    #[test]
    fn unlock_result_after_lock_is_dropped() {
        let mut s = Session::default();
        let a = s.begin_unlock().unwrap();
        s.lock();
        assert!(s.finish_unlock(a, open()).is_none());
        assert_eq!(s.state(), State::Locked);
        assert!(s.vault().is_err());
    }

    #[test]
    fn second_unlock_while_open_is_refused() {
        let mut s = Session::default();
        let a = s.begin_unlock().unwrap();
        assert_eq!(s.begin_unlock().unwrap_err().kind, "busy");
        s.finish_unlock(a, open());
        assert_eq!(s.begin_unlock().unwrap_err().kind, "busy");
    }

    #[test]
    fn work_from_an_earlier_session_is_not_current() {
        let mut s = Session::default();
        let a = s.begin_unlock().unwrap();
        s.finish_unlock(a, open());
        let (_, token) = s.vault().unwrap();
        assert!(s.is_current(token));
        s.lock();
        assert!(!s.is_current(token));
    }

    #[test]
    fn edits_during_a_save_cost_one_more_save() {
        let mut s = Session::default();
        assert!(s.request_autosave());
        assert!(!s.request_autosave());
        assert!(!s.request_autosave());
        assert!(s.autosave_done());
        assert!(!s.autosave_done());
        assert!(s.request_autosave());
    }
}
