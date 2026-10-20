use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

use keepass::{
    db::{fields, DatabaseOpenError, Entry, EntryId, EntryRef, GroupId, GroupRef, Times},
    error::{CryptographyError, DatabaseKeyError},
    Database, DatabaseKey,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    error::VaultError,
    model::{CustomField, EntryDetail, EntryDraft, EntrySummary, GroupNode},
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
        let entry = st
            .db
            .entry(parse_entry_id(&id)?)
            .ok_or(VaultError::NotFound { id })?;
        Ok(entry_detail(&entry))
    }

    /// Creates (`draft.id == None`) or updates an entry in `group_id` and returns its id.
    /// An update snapshots the previous version into history, keeps custom fields and
    /// attachments, and moves the entry if it lives in another group.
    pub fn save_entry(&self, group_id: String, draft: EntryDraft) -> Result<String, VaultError> {
        let mut st = self.lock();
        let gid = parse_group_id(&group_id)?;
        if st.db.group(gid).is_none() {
            return Err(VaultError::NotFound { id: group_id });
        }
        let id = match &draft.id {
            None => {
                let mut g = st.db.group_mut(gid).expect("group checked above");
                let mut e = g.add_entry();
                set_fields(&mut e, &draft);
                e.id()
            }
            Some(raw) => {
                let eid = parse_entry_id(raw)?;
                let mut e = st
                    .db
                    .entry_mut(eid)
                    .ok_or_else(|| VaultError::NotFound { id: raw.clone() })?;
                let moved = e.as_ref().parent().id() != gid;
                e.edit_tracking(|e| {
                    set_fields(e, &draft);
                    e.times.last_modification = Some(Times::now());
                    if moved {
                        // the target group's existence was checked above
                        let _ = e.move_to(gid);
                    }
                });
                eid
            }
        };
        st.dirty = true;
        Ok(id.uuid().to_string())
    }

    /// Hard delete; the recycle bin is on the roadmap.
    pub fn delete_entry(&self, id: String) -> Result<(), VaultError> {
        let mut st = self.lock();
        let mut e = st
            .db
            .entry_mut(parse_entry_id(&id)?)
            .ok_or(VaultError::NotFound { id })?;
        e.track_changes().remove();
        st.dirty = true;
        Ok(())
    }

    pub fn create_group(&self, parent_id: String, name: String) -> Result<String, VaultError> {
        let mut st = self.lock();
        let mut parent = st
            .db
            .group_mut(parse_group_id(&parent_id)?)
            .ok_or(VaultError::NotFound { id: parent_id })?;
        let mut g = parent.add_group();
        g.name = name;
        let id = g.id().uuid().to_string();
        st.dirty = true;
        Ok(id)
    }

    pub fn rename_group(&self, id: String, name: String) -> Result<(), VaultError> {
        let mut st = self.lock();
        let mut g = st
            .db
            .group_mut(parse_group_id(&id)?)
            .ok_or(VaultError::NotFound { id })?;
        g.track_changes().edit(|g| g.name = name);
        st.dirty = true;
        Ok(())
    }

    /// Removes the group with all subgroups and entries. The root group cannot be deleted.
    pub fn delete_group(&self, id: String) -> Result<(), VaultError> {
        let mut st = self.lock();
        let mut g = st
            .db
            .group_mut(parse_group_id(&id)?)
            .ok_or(VaultError::NotFound { id })?;
        g.track_changes()
            .remove()
            .map_err(|_| VaultError::InvalidOperation {
                message: "the root group cannot be deleted".into(),
            })?;
        st.dirty = true;
        Ok(())
    }

    /// True once an edit succeeded since open.
    pub fn is_dirty(&self) -> bool {
        self.lock().dirty
    }
}

impl Vault {
    fn lock(&self) -> MutexGuard<'_, State> {
        // Poisoned = a thread panicked while holding the lock, possibly mid-edit. Edits mutate
        // the keepass tree step by step, so such an edit may be half applied, but the tree itself
        // stays structurally valid. Keep serving it rather than bricking an open vault.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn parse_entry_id(id: &str) -> Result<EntryId, VaultError> {
    Uuid::parse_str(id)
        .map(EntryId::from_uuid)
        .map_err(|_| VaultError::NotFound { id: id.into() })
}

fn parse_group_id(id: &str) -> Result<GroupId, VaultError> {
    Uuid::parse_str(id)
        .map(GroupId::from_uuid)
        .map_err(|_| VaultError::NotFound { id: id.into() })
}

fn set_fields(e: &mut Entry, d: &EntryDraft) {
    e.set_unprotected(fields::TITLE, d.title.as_str());
    e.set_unprotected(fields::USERNAME, d.username.as_str());
    e.set_protected(fields::PASSWORD, d.password.as_str());
    e.set_unprotected(fields::URL, d.url.as_str());
    e.set_unprotected(fields::NOTES, d.notes.as_str());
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

#[cfg(test)]
mod tests {
    use super::*;

    fn open() -> Arc<Vault> {
        Vault::open(
            format!(
                "{}/tests/fixtures/kdbx4-password.kdbx",
                env!("CARGO_MANIFEST_DIR")
            ),
            Some("weakbox-test".into()),
            None,
        )
        .unwrap()
    }

    /// History and attachments are not part of the FFI surface, so check them on the tree.
    #[test]
    fn edit_entry_adds_history_and_keeps_custom_fields() {
        let v = open();
        let id = v.root().children[1].entries[0].id.clone(); // Banking / Bank Login
        let eid = parse_entry_id(&id).unwrap();
        let snapshot = |v: &Vault| {
            let st = v.lock();
            let e = st.db.entry(eid).unwrap();
            (
                e.history.as_ref().unwrap().get_entries().len(),
                e.attachments_named()
                    .map(|(n, _)| n.to_string())
                    .collect::<Vec<_>>(),
                e.times.last_modification,
                e.history
                    .as_ref()
                    .unwrap()
                    .get_entries()
                    .first()
                    .map(|h| h.get(fields::PASSWORD).unwrap().to_string()),
            )
        };
        let (len0, att0, mod0, _) = snapshot(&v);
        assert_eq!((len0, att0.as_slice()), (2, &["note.txt".to_string()][..]));

        let before = v.entry(id.clone()).unwrap();
        v.save_entry(
            before.group_id.clone(),
            EntryDraft {
                id: Some(id.clone()),
                title: before.title.clone(),
                username: before.username.clone(),
                password: "changed".into(),
                url: before.url.clone(),
                notes: before.notes.clone(),
            },
        )
        .unwrap();

        let (len1, att1, mod1, newest) = snapshot(&v);
        assert_eq!(len1, 3);
        assert_eq!(att1, att0);
        assert_eq!(newest.as_deref(), Some("bank-pass-3")); // snapshot holds the old password
        assert!(mod1 > mod0);
        assert!(v.lock().db.entry(eid).unwrap().fields[fields::PASSWORD].is_protected());
        assert!(v
            .entry(id)
            .unwrap()
            .custom_fields
            .iter()
            .any(|f| f.key == "PIN"));
    }
}
