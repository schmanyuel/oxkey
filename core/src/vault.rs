use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

use keepass::{
    db::{fields, DatabaseOpenError, EntryId, EntryRef, GroupRef},
    error::{CryptographyError, DatabaseKeyError},
    Database, DatabaseKey,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    error::VaultError,
    model::{CustomField, EntryDetail, EntrySummary, GroupNode},
};

// ponytail: fields below are read by the save path (later task); kept here so open() records them once.
#[allow(dead_code)]
struct State {
    db: Database,
    key: DatabaseKey,
    path: PathBuf,
    /// SHA-256 of the file bytes read at open; save compares it to detect on-disk changes.
    file_hash: [u8; 32],
    dirty: bool,
}

#[derive(uniffi::Object)]
pub struct Vault {
    state: Mutex<State>,
}

fn map_open_error(e: DatabaseOpenError) -> VaultError {
    match e {
        DatabaseOpenError::Key(DatabaseKeyError::IncorrectKey | DatabaseKeyError::EmptyKey) => {
            VaultError::WrongCredentials
        }
        // KDBX3 has no up-front key check: a wrong key usually surfaces as bad padding.
        DatabaseOpenError::Cryptography(CryptographyError::InvalidPadding(_)) => {
            VaultError::WrongCredentials
        }
        // Data is already in memory when we parse, so an I/O error here means truncated input.
        other => VaultError::InvalidFile {
            message: other.to_string(),
        },
    }
}

#[uniffi::export]
impl Vault {
    #[uniffi::constructor]
    pub fn open(
        path: String,
        password: Option<String>,
        keyfile_path: Option<String>,
    ) -> Result<Arc<Vault>, VaultError> {
        let bytes = fs::read(&path)?;

        let mut key = DatabaseKey::new();
        if let Some(p) = &password {
            key = key.with_password(p);
        }
        if let Some(k) = &keyfile_path {
            key = key.with_keyfile(&mut fs::File::open(k)?)?;
        }

        let db = Database::parse(&bytes, key.clone()).map_err(map_open_error)?;
        let file_hash = Sha256::digest(&bytes).into();

        Ok(Arc::new(Vault {
            state: Mutex::new(State {
                db,
                key,
                path: PathBuf::from(path),
                file_hash,
                dirty: false,
            }),
        }))
    }

    pub fn root(&self) -> GroupNode {
        group_node(self.lock().db.root())
    }

    pub fn entry(&self, id: String) -> Result<EntryDetail, VaultError> {
        let st = self.lock();
        let not_found = || VaultError::NotFound { id: id.clone() };
        let uuid = Uuid::parse_str(&id).map_err(|_| not_found())?;
        let entry = st
            .db
            .entry(EntryId::from_uuid(uuid))
            .ok_or_else(not_found)?;
        Ok(entry_detail(&entry))
    }
}

impl Vault {
    fn lock(&self) -> MutexGuard<'_, State> {
        // A poisoned lock only means another thread panicked mid-read; the data is still usable.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn field(e: &EntryRef<'_>, name: &str) -> String {
    e.get(name).unwrap_or_default().to_string()
}

fn group_node(g: GroupRef<'_>) -> GroupNode {
    GroupNode {
        id: g.id().uuid().to_string(),
        name: g.name.clone(),
        children: g.groups().map(group_node).collect(),
        entries: g
            .entries()
            .map(|e| EntrySummary {
                id: e.id().uuid().to_string(),
                title: field(&e, fields::TITLE),
                username: field(&e, fields::USERNAME),
                url: field(&e, fields::URL),
            })
            .collect(),
    }
}

fn entry_detail(e: &EntryRef<'_>) -> EntryDetail {
    let mut custom_fields: Vec<CustomField> = e
        .fields
        .iter()
        .filter(|(k, _)| !fields::KNOWN_FIELDS.contains(&k.as_str()))
        .map(|(k, v)| CustomField {
            key: k.clone(),
            value: v.get().clone(),
            protected: v.is_protected(),
        })
        .collect();
    custom_fields.sort_by(|a, b| a.key.cmp(&b.key));

    EntryDetail {
        id: e.id().uuid().to_string(),
        group_id: e.parent().id().uuid().to_string(),
        title: field(e, fields::TITLE),
        username: field(e, fields::USERNAME),
        password: field(e, fields::PASSWORD),
        url: field(e, fields::URL),
        notes: field(e, fields::NOTES),
        custom_fields,
    }
}
