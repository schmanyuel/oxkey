use std::{
    collections::HashSet,
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, MutexGuard},
};

use keepass::{
    config::{DatabaseConfig, DatabaseVersion, KdfConfig, OuterCipherConfig},
    db::{
        fields, AttachmentId, CustomDataItem, CustomDataValue, CustomIconId, DatabaseOpenError, DatabaseSaveError, Entry, EntryId,
        EntryRef, GroupId, GroupRef, History, Icon, Times, Value,
    },
    error::{CryptographyError, DatabaseKeyError},
    Database, DatabaseKey,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    audit::{self, AuditReport, BreachProbe, Credential},
    autofill::{new_entry_url, site_matches, url_site},
    error::VaultError,
    import::{import_rows, CsvTable, ImportResult},
    merge,
    model::{
        AttachmentInfo, Cipher, CredentialIdentity, CustomField, EncryptionSettings, EntryDetail, EntryDraft, EntryIcon,
        EntrySummary, GroupNode, HistoryVersion, Kdf, LoginCheck, LoginDraft, LoginSaved,
        PasskeyAssertion, PasskeyCreated, PasskeyMatch, VaultBytes,
    },
    passkey::{self, is_passkey_field, new_passkey, passkey, sign_assertion},
    save::{file_sha256, write_atomically},
    ssh::{self, AgentKey, SshAgentReply, SshKeyInfo},
};

struct State {
    db: Database,
    key: DatabaseKey,
    /// `None` for vaults opened from bytes; those cannot `save()`.
    path: Option<PathBuf>,
    /// SHA-256 of the file bytes read at open (or written by the last save); save compares it
    /// to detect on-disk changes.
    file_hash: [u8; 32],
    dirty: bool,
    /// Bumped by every edit; a save clears `dirty` only if no edit happened while it ran.
    generation: u64,
}

impl State {
    fn touch(&mut self) {
        self.dirty = true;
        self.generation += 1;
    }

    /// Records a save of the snapshot taken at `generation` that wrote `written`; `merged` is
    /// the database written if the save merged the file's changes into the snapshot.
    // ponytail: the in-memory database is kept, not re-read. Once an attachment was removed (or
    // history dropped the last user of a binary) its IDs have gaps the written file renumbers
    // away, so later merges in this session refuse with ChangedOnDisk. Upgrade: re-parse the
    // written bytes and keep that database (one more KDF run per save).
    fn saved(&mut self, generation: u64, written: &[u8], merged: Option<Database>) {
        let unchanged = self.generation == generation;
        match merged {
            None => {
                self.file_hash = Sha256::digest(written).into();
                if unchanged {
                    self.dirty = false;
                }
            }
            Some(merged) if unchanged => {
                self.db = merged;
                self.file_hash = Sha256::digest(written).into();
                self.dirty = false;
            }
            // The live database has edits the file lacks and lacks the file's merged changes.
            // Keep the old hash so the next save sees the file as changed and merges again.
            Some(_) => {}
        }
    }
}

#[derive(uniffi::Object)]
pub struct Vault {
    state: Mutex<State>,
    /// Held for a whole save, so saves run one at a time and an older snapshot never replaces a
    /// newer file. `state` itself is only held briefly, so edits continue during the slow KDF.
    save_lock: Mutex<()>,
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
        let keyfile = keyfile_path.map(fs::read).transpose()?;
        Self::from_bytes(bytes, password, keyfile, Some(PathBuf::from(path)))
    }

    /// Creates an empty KDBX 4 database at `path` and writes it right away (replacing an
    /// existing file there; the caller confirms that). A password is required, the key file is
    /// an existing one. The root group is named after the file.
    #[uniffi::constructor]
    pub fn create(
        path: String,
        password: String,
        keyfile_path: Option<String>,
    ) -> Result<Arc<Vault>, VaultError> {
        if password.is_empty() {
            return Err(VaultError::InvalidOperation {
                message: "a new database needs a password".into(),
            });
        }
        let mut key = DatabaseKey::new().with_password(&password);
        if let Some(k) = keyfile_path {
            key = key.with_keyfile(&mut fs::File::open(k)?)?;
        }
        let path = PathBuf::from(path);
        let name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Passwords".into());

        let mut st = State {
            db: empty_database(name),
            key,
            path: Some(path.clone()),
            file_hash: [0; 32],
            dirty: false,
            generation: 0,
        };
        let bytes = serialize(&st.db, st.key.clone())?;
        write_atomically(&path, &bytes)?;
        st.file_hash = Sha256::digest(&bytes).into();
        Ok(Arc::new(Vault {
            state: Mutex::new(st),
            save_lock: Mutex::new(()),
        }))
    }

    /// Creates an empty KDBX 4 database in memory, for clients without a file path (WASM,
    /// Android `content://`). It is dirty until the caller persisted `export_bytes()` and called
    /// `mark_saved(generation)`. A password is required, the key file is the file's content.
    #[uniffi::constructor]
    pub fn create_bytes(
        name: String,
        password: String,
        keyfile: Option<Vec<u8>>,
    ) -> Result<Arc<Vault>, VaultError> {
        if password.is_empty() {
            return Err(VaultError::InvalidOperation {
                message: "a new database needs a password".into(),
            });
        }
        let mut key = DatabaseKey::new().with_password(&password);
        if let Some(k) = &keyfile {
            key = key.with_keyfile(&mut k.as_slice())?;
        }
        Ok(Arc::new(Vault {
            state: Mutex::new(State {
                db: empty_database(name),
                key,
                path: None,
                file_hash: [0; 32],
                dirty: true,
                generation: 0,
            }),
            save_lock: Mutex::new(()),
        }))
    }

    /// Opens a database from memory (browser extension, Android `content://`, server). Such a
    /// vault has no path: persist `export_bytes()` yourself, then call `mark_saved(generation)`.
    #[uniffi::constructor]
    pub fn open_bytes(
        data: Vec<u8>,
        password: Option<String>,
        keyfile: Option<Vec<u8>>,
    ) -> Result<Arc<Vault>, VaultError> {
        Self::from_bytes(data, password, keyfile, None)
    }

    /// Serializes the database as KDBX 4. Does not touch `dirty`. Edits may continue meanwhile.
    pub fn to_bytes(&self) -> Result<Vec<u8>, VaultError> {
        self.export_bytes().map(|out| out.bytes)
    }

    /// True for KDBX 3.x (and older) databases: `save`/`to_bytes` refuse them until
    /// `upgrade_format()` was called. KDBX 4.0 needs no upgrade (opening bumps it to 4.1).
    pub fn needs_format_upgrade(&self) -> bool {
        !matches!(self.lock().db.config.version, DatabaseVersion::KDB4(_))
    }

    /// Switches the in-memory database to KDBX 4 (the next save writes the new format, which
    /// older KeePass versions cannot read). Cipher and KDF settings are kept (KDBX 4 supports
    /// AES-KDF). No-op if already KDBX 4.
    pub fn upgrade_format(&self) {
        let mut st = self.lock();
        if matches!(st.db.config.version, DatabaseVersion::KDB4(_)) {
            return;
        }
        st.db.config.version = DatabaseConfig::default().version;
        st.touch();
    }

    /// Like `to_bytes`, plus the edit generation the bytes contain. Persist `bytes`, then call
    /// `mark_saved(generation)`.
    pub fn export_bytes(&self) -> Result<VaultBytes, VaultError> {
        let (db, key, generation) = {
            let st = self.lock();
            (st.db.clone(), st.key.clone(), st.generation)
        };
        Ok(VaultBytes {
            bytes: serialize(&db, key)?,
            generation,
        })
    }

    /// Clears `dirty` after the caller persisted the bytes of `export_bytes()`, unless an edit
    /// happened since: those edits are not in the persisted bytes.
    pub fn mark_saved(&self, generation: u64) {
        let mut st = self.lock();
        if st.generation == generation {
            st.dirty = false;
        }
    }

    /// Replaces the vault's password and key file and saves right away, so the file on disk
    /// switches to the new credentials in one atomic write (pending edits are saved with it).
    /// At least one of them is required. On any error the old credentials stay in effect.
    /// `ChangedOnDisk` if another app changed the file meanwhile: it cannot be merged under a
    /// different key.
    pub fn change_credentials(
        &self,
        password: Option<String>,
        keyfile_path: Option<String>,
    ) -> Result<(), VaultError> {
        let password = password.filter(|p| !p.is_empty());
        if password.is_none() && keyfile_path.is_none() {
            return Err(VaultError::InvalidOperation {
                message: "a database needs a password or a key file".into(),
            });
        }
        let mut key = DatabaseKey::new();
        if let Some(p) = &password {
            key = key.with_password(p);
        }
        if let Some(k) = keyfile_path {
            key = key.with_keyfile(&mut fs::File::open(k)?)?;
        }
        let old = std::mem::replace(&mut self.lock().key, key);
        let saved = self.save();
        if saved.is_err() {
            self.lock().key = old;
        }
        saved.map(|_| ())
    }

    /// How the database is encrypted now.
    pub fn encryption_settings(&self) -> EncryptionSettings {
        let config = self.lock().db.config.clone();
        let cipher = match config.outer_cipher_config {
            OuterCipherConfig::AES256 => Cipher::Aes256,
            OuterCipherConfig::ChaCha20 => Cipher::ChaCha20,
            _ => Cipher::Twofish,
        };
        let mib = |bytes: u64| (bytes / (1024 * 1024)) as u32;
        match config.kdf_config {
            KdfConfig::Aes { rounds } => EncryptionSettings {
                cipher,
                kdf: Kdf::Aes,
                iterations: rounds,
                memory_mib: 0,
                parallelism: 0,
            },
            KdfConfig::Argon2 { iterations, memory, parallelism, .. } => EncryptionSettings {
                cipher,
                kdf: Kdf::Argon2d,
                iterations,
                memory_mib: mib(memory),
                parallelism,
            },
            KdfConfig::Argon2id { iterations, memory, parallelism, .. } => EncryptionSettings {
                cipher,
                kdf: Kdf::Argon2id,
                iterations,
                memory_mib: mib(memory),
                parallelism,
            },
            // the enum is non_exhaustive; no other KDF can be read today
            _ => EncryptionSettings { cipher, kdf: Kdf::Aes, iterations: 0, memory_mib: 0, parallelism: 0 },
        }
    }

    /// Re-encrypts the database with these settings and saves right away (pending edits are
    /// saved with it). The KDF becomes Argon2id (a legacy AES-KDF or Argon2d database moves
    /// over); the cipher must be AES-256 or ChaCha20. Limits: 8 to 1024 MiB, 1 to 1000
    /// iterations, 1 to 16 lanes. KDBX 3.1 databases keep their format until upgraded.
    /// On any error the old settings stay in effect.
    pub fn set_encryption(&self, settings: EncryptionSettings) -> Result<(), VaultError> {
        let old = self.swap_encryption(settings)?;
        let saved = self.save();
        if saved.is_err() {
            self.restore_encryption(old);
        }
        saved.map(|_| ())
    }

    /// Like `set_encryption`, but writes nothing: the vault becomes dirty, and the settings take
    /// effect with the next `export_bytes()` (for vaults without a file, i.e. Android). Returns
    /// the previous settings, which `set_encryption_unsaved` can put back if persisting fails.
    pub fn set_encryption_unsaved(
        &self,
        settings: EncryptionSettings,
    ) -> Result<EncryptionSettings, VaultError> {
        let previous = self.encryption_settings();
        self.swap_encryption(settings)?;
        self.lock().touch();
        Ok(previous)
    }

    /// Writes the database back to the file it was opened from, atomically (temp file in the
    /// same directory, fsync, rename). Returns `true` if the file had been changed by another
    /// app and its changes were merged into this database first (the caller reloads its tree),
    /// `false` for a plain save. Refuses with `ChangedOnDisk`, writing nothing, if a changed file
    /// cannot be merged safely (other key, other database, attachments that don't line up) or
    /// changes again during the save. Writes a snapshot taken at the start, so edits made during
    /// the save keep the vault dirty for the next one.
    pub fn save(&self) -> Result<bool, VaultError> {
        let _one_at_a_time = self.save_lock.lock().unwrap_or_else(|e| e.into_inner());
        let (db, key, path, file_hash, generation) = {
            let st = self.lock();
            let path = st
                .path
                .clone()
                .ok_or_else(|| VaultError::InvalidOperation {
                    message: "this vault was opened from bytes and has no file; use export_bytes()"
                        .into(),
                })?;
            (
                st.db.clone(),
                st.key.clone(),
                path,
                st.file_hash,
                st.generation,
            )
        };
        // Serialize first: it runs the slow KDF (seconds), and a sync client may write the file
        // meanwhile. Check the file only after that, right before the rename.
        let bytes = serialize(&db, key.clone())?;
        let on_disk = fs::read(&path)?;
        let disk_hash: [u8; 32] = Sha256::digest(&on_disk).into();
        // ponytail: a write between a check and the rename (microseconds) is still lost; a lock
        // file or an OS compare-and-swap rename would close that window.
        if disk_hash == file_hash {
            write_atomically(&path, &bytes)?;
            self.lock().saved(generation, &bytes, None);
            return Ok(false);
        }

        let theirs = parse(&on_disk, key.clone()).map_err(|_| VaultError::ChangedOnDisk)?;
        let mut merged = merge::merge(&db, &theirs).ok_or(VaultError::ChangedOnDisk)?;
        trim_all_histories(&mut merged);
        let bytes = serialize(&merged, key)?;
        // ponytail: no retry when the file changed again during the merge; the next save merges.
        if file_sha256(&path)? != disk_hash {
            return Err(VaultError::ChangedOnDisk);
        }
        write_atomically(&path, &bytes)?;
        self.lock().saved(generation, &bytes, Some(merged));
        Ok(true)
    }

    /// Merges another copy of this database (the file as another app or device changed it,
    /// read by the caller) into the open one, for clients that write the file themselves. Same
    /// rules as the merge in `save`: entries and groups match by UUID, the newer version wins and
    /// the other one goes into the history, deletions of both sides apply. The vault is dirty
    /// afterwards: persist `export_bytes()` next. `ChangedOnDisk`, changing nothing, if `other`
    /// does not open with this vault's key or cannot be merged safely.
    pub fn merge_bytes(&self, other: Vec<u8>) -> Result<(), VaultError> {
        // the slow KDF runs outside the state lock, as in `save`
        let key = self.lock().key.clone();
        let theirs = parse(&other, key).map_err(|_| VaultError::ChangedOnDisk)?;
        let mut st = self.lock();
        let mut merged = merge::merge(&st.db, &theirs).ok_or(VaultError::ChangedOnDisk)?;
        trim_all_histories(&mut merged);
        st.db = merged;
        st.touch();
        Ok(())
    }

    pub fn root(&self) -> GroupNode {
        group_node(self.lock().db.root())
    }

    /// Entries whose title, username, URLs (see `entry_urls`), notes or tags contain every whitespace-separated word
    /// of `query`, case-insensitively, in tree order. The recycle bin is skipped. An empty query
    /// returns nothing.
    pub fn search(&self, query: String) -> Vec<EntrySummary> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits = Vec::new();
        self.visit_entries(|e| {
            let haystack = [fields::TITLE, fields::USERNAME, fields::NOTES]
                .iter()
                .map(|k| field(e, k))
                .chain(entry_urls(e))
                .chain(e.tags.iter().cloned())
                .collect::<Vec<_>>()
                .join("\n")
                .to_lowercase();
            if words.iter().all(|w| haystack.contains(w.as_str())) {
                hits.push(entry_summary(e));
            }
        });
        hits
    }

    /// Entries for a request from `url` (a web address or a bare domain): those with a URL (any of
    /// `entry_urls`) of the same host or a parent domain of it, ignoring `www.`, and the same
    /// port (none = default). An entry appears once. Entries with a URL of the exact host come
    /// first, then parent-domain ones; tree order in each group. Recycle bin skipped. Nothing
    /// for an address that is not http(s).
    pub fn entries_for_url(&self, url: String) -> Vec<EntrySummary> {
        if self.save_only() {
            return Vec::new();
        }
        let Some(page) = url_site(&url) else {
            return Vec::new();
        };
        let mut hits = Vec::new();
        self.visit_entries(|e| {
            // `Some(true)`: only parent-domain URLs match; one exact-host URL makes it `Some(false)`
            let parent_only = entry_urls(e)
                .iter()
                .filter_map(|u| url_site(u))
                .filter(|s| site_matches(s, &page))
                .map(|s| s.host != page.host)
                .reduce(|a, b| a && b);
            if let Some(parent) = parent_only {
                hits.push((parent, entry_summary(e)));
            }
        });
        hits.sort_by_key(|(parent, _)| *parent); // stable
        hits.into_iter().map(|(_, e)| e).collect()
    }

    /// Entries for the Android app `package`: those with a URL (any of `entry_urls`) exactly `androidapp://<package>`
    /// (the KeePass convention of KeePassDX and Keepass2Android; package names are case-sensitive).
    /// No parent matching: a package is an identity, not a domain. Recycle bin skipped, tree order.
    pub fn entries_for_android_app(&self, package: String) -> Vec<EntrySummary> {
        let package = package.trim();
        let mut hits = Vec::new();
        if package.is_empty() || self.save_only() {
            return hits;
        }
        self.visit_entries(|e| {
            if entry_urls(e).iter().any(|u| u.strip_prefix("androidapp://") == Some(package)) {
                hits.push(entry_summary(e));
            }
        });
        hits
    }

    /// Passkeys for a WebAuthn request from page `origin` (`https://host`, or `http://localhost`)
    /// for `rp_id`: the entries outside the recycle bin whose passkey has this relying party and,
    /// when `allow_ids` is not empty, one of these credential IDs (base64url). Tree order.
    /// `InvalidOperation` if `rp_id` is not the origin's host or a parent domain of it.
    pub fn passkeys_for_rp(
        &self,
        origin: String,
        rp_id: String,
        allow_ids: Vec<String>,
    ) -> Result<Vec<PasskeyMatch>, VaultError> {
        let rp_id = check_rp_id(&origin, &rp_id)?;
        let mut hits = Vec::new();
        if self.save_only() {
            return Ok(hits);
        }
        self.visit_entries(|e| {
            let Some(p) = passkey(|k| e.get(k).map(String::from)) else {
                return;
            };
            if p.relying_party.to_lowercase() == rp_id
                && (allow_ids.is_empty() || allow_ids.contains(&p.credential_id))
            {
                hits.push(PasskeyMatch {
                    entry_id: e.id().uuid().to_string(),
                    title: field(e, fields::TITLE),
                    username: p.username,
                    credential_id: p.credential_id,
                });
            }
        });
        Ok(hits)
    }

    /// Signs a WebAuthn assertion with the passkey of `entry_id` (outside the recycle bin,
    /// `NotFound`; no P-256 passkey for this `rp_id` and `origin`: `InvalidOperation`).
    /// `user_verified` sets the UV flag; the caller asks the user first.
    pub fn passkey_assert(
        &self,
        entry_id: String,
        origin: String,
        rp_id: String,
        client_data_hash: Vec<u8>,
        user_verified: bool,
    ) -> Result<PasskeyAssertion, VaultError> {
        let rp_id = check_rp_id(&origin, &rp_id)?;
        let st = self.lock();
        if is_save_only(&st.db) {
            return Err(VaultError::InvalidOperation {
                message: "this vault is save only".into(),
            });
        }
        let e = live_entry(&st.db, parse_entry_id(&entry_id)?)
            .ok_or(VaultError::NotFound { id: entry_id })?;
        let invalid = || VaultError::InvalidOperation {
            message: "no usable passkey for this site".into(),
        };
        let p = passkey(|k| e.get(k).map(String::from))
            .filter(|p| p.relying_party.to_lowercase() == rp_id)
            .ok_or_else(invalid)?;
        let (authenticator_data, signature) =
            sign_assertion(&p.private_key, &rp_id, &client_data_hash, user_verified)
                .ok_or_else(invalid)?;
        Ok(PasskeyAssertion {
            credential_id: p.credential_id,
            user_handle: p.user_handle,
            authenticator_data,
            signature,
        })
    }

    /// Creates a passkey for a WebAuthn registration from page `origin` for `rp_id` (same rule as
    /// `passkeys_for_rp`) and saves it as a new entry in the root group, titled `rp_name` (the
    /// relying party ID if empty) with URL `https://<rp_id>`. `user_handle` is base64url.
    /// `user_verified` sets the UV flag; the caller asks the user first.
    pub fn passkey_create(
        &self,
        origin: String,
        rp_id: String,
        rp_name: String,
        user_name: String,
        user_handle: String,
        user_verified: bool,
    ) -> Result<PasskeyCreated, VaultError> {
        let rp_id = check_rp_id(&origin, &rp_id)?;
        let new = new_passkey(&rp_id, user_verified).ok_or_else(|| VaultError::Io {
            message: "no randomness available".into(),
        })?;
        let title = Some(rp_name.trim()).filter(|t| !t.is_empty()).unwrap_or(&rp_id);
        let entry_id = self.save_entry(
            self.root().id,
            EntryDraft {
                id: None,
                title: title.into(),
                username: user_name.clone(),
                password: String::new(),
                url: format!("https://{rp_id}"),
                notes: String::new(),
                custom_fields: None,
                tags: None,
                extra_urls: None,
            },
        )?;
        let mut st = self.lock();
        let mut e = st
            .db
            .entry_mut(parse_entry_id(&entry_id)?)
            .ok_or_else(|| VaultError::NotFound { id: entry_id.clone() })?;
        e.set_unprotected(passkey::RELYING_PARTY, &rp_id);
        e.set_unprotected(passkey::USERNAME, &user_name);
        e.set_unprotected(passkey::CREDENTIAL_ID, &new.credential_id);
        e.set_unprotected(passkey::USER_HANDLE, &user_handle);
        e.set_protected(passkey::PRIVATE_KEY_PEM, &new.private_key_pem);
        st.touch();
        Ok(PasskeyCreated {
            entry_id,
            credential_id: new.credential_id,
            authenticator_data: new.authenticator_data,
            public_key: new.public_key,
            attestation_object: new.attestation_object,
        })
    }

    /// Answers one SSH agent message (without the length prefix) with the keys of the entries
    /// outside the recycle bin that have `KeeAgent.settings` allowing use. A sign request for a key
    /// with a confirm constraint returns `Confirm` until it is repeated with `approved`.
    pub fn ssh_agent_handle(&self, request: Vec<u8>, approved: bool) -> SshAgentReply {
        let mut keys = Vec::new();
        self.visit_entries(|e| {
            let attachment = |name: &str| e.attachment_by_name(name).map(|a| a.get().clone());
            keys.extend(AgentKey::from_entry(
                field(e, fields::TITLE),
                field(e, fields::PASSWORD),
                attachment,
            ));
        });
        ssh::handle(&keys, &request, approved)
    }

    /// The SSH keys of the entries outside the recycle bin (an OpenSSH key attachment named by
    /// `KeeAgent.settings`), also the ones the agent does not offer. Tree order.
    pub fn ssh_keys(&self) -> Vec<SshKeyInfo> {
        let mut keys = Vec::new();
        self.visit_entries(|e| {
            let attachment = |name: &str| e.attachment_by_name(name).map(|a| a.get().clone());
            keys.extend(ssh::info(e.id().uuid().to_string(), field(e, fields::TITLE), attachment));
        });
        keys
    }

    /// Stores `key` (an OpenSSH private key file) on the entry the way KeePassXC does: the key as
    /// an attachment and `KeeAgent.settings` next to it, replacing a key the entry already has.
    /// `confirm`: every use asks the user. A key with a passphrase needs it as the entry's
    /// password. `InvalidOperation` carries the reason for the user if the key cannot be used.
    pub fn add_ssh_key(
        &self,
        entry_id: String,
        key: Vec<u8>,
        confirm: bool,
    ) -> Result<SshKeyInfo, VaultError> {
        {
            let mut st = self.lock();
            let eid = parse_entry_id(&entry_id)?;
            let e = live_entry(&st.db, eid).ok_or(VaultError::NotFound { id: entry_id.clone() })?;
            let new = ssh::validate(&key, &field(&e, fields::PASSWORD), confirm)
                .map_err(|message| VaultError::InvalidOperation { message })?;
            let old = e
                .attachment_by_name(ssh::SETTINGS_ATTACHMENT)
                .and_then(|a| ssh::key_attachment_name(a.get()));
            snapshot_into_history(&mut st.db, eid);
            for name in old.iter().map(String::as_str).chain([new.name, ssh::SETTINGS_ATTACHMENT]) {
                detach_attachment(&mut st.db, eid, name);
            }
            let mut e = st.db.entry_mut(eid).expect("entry checked above");
            e.add_attachment(new.name.to_string(), Value::protected(key));
            e.add_attachment(ssh::SETTINGS_ATTACHMENT.to_string(), Value::protected(new.settings));
            st.db.remove_unused_attachments();
            st.touch();
        }
        self.ssh_keys()
            .into_iter()
            .find(|k| k.entry_id == entry_id)
            .ok_or(VaultError::NotFound { id: entry_id })
    }

    /// Changes whether the agent offers the entry's key and whether every use asks the user.
    pub fn set_ssh_key_options(
        &self,
        entry_id: String,
        allow_use: bool,
        confirm: bool,
    ) -> Result<(), VaultError> {
        let mut st = self.lock();
        let eid = parse_entry_id(&entry_id)?;
        let e = live_entry(&st.db, eid).ok_or(VaultError::NotFound { id: entry_id.clone() })?;
        let name = e
            .attachment_by_name(ssh::SETTINGS_ATTACHMENT)
            .and_then(|a| ssh::key_attachment_name(a.get()))
            .ok_or(VaultError::NotFound { id: entry_id })?;
        snapshot_into_history(&mut st.db, eid);
        detach_attachment(&mut st.db, eid, ssh::SETTINGS_ATTACHMENT);
        st.db.entry_mut(eid).expect("entry checked above").add_attachment(
            ssh::SETTINGS_ATTACHMENT.to_string(),
            Value::protected(ssh::settings_xml(&name, allow_use, confirm)),
        );
        st.db.remove_unused_attachments();
        st.touch();
        Ok(())
    }

    /// Removes the entry's SSH key and its settings. They stay in the entry's history.
    pub fn remove_ssh_key(&self, entry_id: String) -> Result<(), VaultError> {
        let mut st = self.lock();
        let eid = parse_entry_id(&entry_id)?;
        let e = live_entry(&st.db, eid).ok_or(VaultError::NotFound { id: entry_id.clone() })?;
        let name = e
            .attachment_by_name(ssh::SETTINGS_ATTACHMENT)
            .and_then(|a| ssh::key_attachment_name(a.get()))
            .ok_or(VaultError::NotFound { id: entry_id })?;
        snapshot_into_history(&mut st.db, eid);
        detach_attachment(&mut st.db, eid, &name);
        detach_attachment(&mut st.db, eid, ssh::SETTINGS_ATTACHMENT);
        st.touch();
        Ok(())
    }

    /// What to ask after a login form on `url` was submitted with `username` and `password`.
    /// `generated_id` is the entry the browser created when it generated a password on this page.
    /// - Not a web address (or `androidapp://<package>`, matched like `entries_for_android_app`):
    ///   `InvalidOperation`.
    /// - The site's entries are `entries_for_url(url)` without the generated entry. Usernames
    ///   compare trimmed and case-insensitively; an empty `username` (password-only change form)
    ///   matches every entry of the site.
    /// - The generated entry exists outside the recycle bin and has `password`:
    ///   `ReplacesExisting` with the site's entries for the username, or `Generated` if none.
    /// - Otherwise an entry for the username with `password`: `Unchanged`; entries for the
    ///   username: `Changed` (exact host first); none: `New`.
    /// - Instead of `New`, on a web page: `KnownElsewhere` with the entries that have this
    ///   username and password (both non-empty; never in a save-only vault).
    pub fn check_login(
        &self,
        url: String,
        username: String,
        password: String,
        generated_id: Option<String>,
    ) -> Result<LoginCheck, VaultError> {
        let app = android_package(&url).map(str::to_string);
        if app.is_none() && url_site(&url).is_none() {
            return Err(not_a_web_address());
        }
        let generated = generated_id
            .and_then(|id| Uuid::parse_str(&id).ok())
            .map(|u| u.to_string());
        let web = app.is_none();
        let site_entries = match app {
            Some(package) => self.entries_for_android_app(package),
            None => self.entries_for_url(url),
        };
        let same_user: Vec<EntrySummary> = site_entries
            .into_iter()
            .filter(|e| Some(&e.id) != generated.as_ref())
            .filter(|e| username.trim().is_empty() || same_username(&e.username, &username))
            .collect();
        let st = self.lock();
        let has_password = |id: &str| {
            Uuid::parse_str(id)
                .ok()
                .and_then(|u| live_entry(&st.db, EntryId::from_uuid(u)))
                .is_some_and(|e| e.get(fields::PASSWORD).unwrap_or_default() == password)
        };
        if let Some(g) = generated.clone().filter(|g| has_password(g)) {
            return Ok(if same_user.is_empty() {
                LoginCheck::Generated { entry_id: g }
            } else {
                LoginCheck::ReplacesExisting {
                    generated_id: g,
                    candidates: same_user,
                }
            });
        }
        Ok(match same_user.iter().find(|e| has_password(&e.id)) {
            Some(e) => LoginCheck::Unchanged {
                entry_id: e.id.clone(),
            },
            None if same_user.is_empty() => {
                let mut candidates = Vec::new();
                if web && !username.trim().is_empty() && !password.is_empty() && !is_save_only(&st.db) {
                    let bin = st.db.recycle_bin().map(|g| g.id());
                    visit_group(st.db.root(), bin, &mut |e| {
                        if same_username(&field(e, fields::USERNAME), &username)
                            && field(e, fields::PASSWORD) == password
                            && Some(e.id().uuid().to_string()) != generated
                        {
                            candidates.push(entry_summary(e));
                        }
                    });
                }
                if candidates.is_empty() {
                    LoginCheck::New
                } else {
                    LoginCheck::KnownElsewhere { candidates }
                }
            }
            None => LoginCheck::Changed {
                candidates: same_user,
            },
        })
    }

    /// Saves a login submitted on `login.url` (not a web address: `InvalidOperation`).
    /// - `entry_id` set: the entry must exist outside the recycle bin (`NotFound`) and its URL
    ///   must fit the page (`InvalidOperation`). Sets the password and, when the submitted
    ///   username is not empty and differs (trimmed, case-insensitively), the trimmed username,
    ///   keeping the old version in history. Nothing differs: `Unchanged`, nothing is written.
    /// - `entry_id` empty: creates an entry in `group_id` (default: root) titled `title`, or the
    ///   site (`example.com`, `host:5005`) when blank, with the URL `scheme://host[:port]`.
    pub fn save_login(&self, login: LoginDraft) -> Result<LoginSaved, VaultError> {
        // an Android app (`androidapp://<package>`) is an identity like a site, matched exactly
        let app = android_package(&login.url).map(str::to_string);
        let page = match app {
            Some(_) => None,
            None => Some(url_site(&login.url).ok_or_else(not_a_web_address)?),
        };
        let username = login.username.trim();
        let Some(raw) = login.entry_id else {
            let group = login.group_id.unwrap_or_else(|| self.root().id);
            let title = login
                .title
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| match (&app, &page) {
                    (Some(package), _) => package.clone(),
                    (None, Some(page)) => page.label(),
                    (None, None) => unreachable!("checked above"),
                });
            let url = match &app {
                Some(package) => format!("androidapp://{package}"),
                None => new_entry_url(&login.url).ok_or_else(not_a_web_address)?,
            };
            let draft = EntryDraft {
                id: None,
                title,
                username: username.into(),
                password: login.password,
                url,
                notes: String::new(),
                custom_fields: None,
                tags: None,
                extra_urls: None,
            };
            let entry_id = self.save_entry(group, draft)?;
            return Ok(LoginSaved::Created { entry_id });
        };
        // One lock from lookup to write: a concurrent save() may swap in a merged database that
        // moved, recycled or re-pointed this entry.
        let mut st = self.lock();
        let eid = parse_entry_id(&raw)?;
        let e = live_entry(&st.db, eid).ok_or_else(|| VaultError::NotFound { id: raw.clone() })?;
        let urls = entry_urls(&e);
        let fits = match (&app, &page) {
            (Some(package), _) => urls.iter().any(|u| android_package(u) == Some(package.as_str())),
            (None, Some(page)) => urls
                .iter()
                .any(|u| url_site(u).is_some_and(|s| site_matches(&s, page))),
            (None, None) => false,
        };
        if !fits {
            return Err(VaultError::InvalidOperation {
                message: "entry belongs to another site".into(),
            });
        }
        let new_username =
            !username.is_empty() && !same_username(&field(&e, fields::USERNAME), username);
        if !new_username && field(&e, fields::PASSWORD) == login.password {
            return Ok(LoginSaved::Unchanged { entry_id: raw });
        }
        // Only the password and username change, with history as in `save_entry`.
        let mut e = st.db.entry_mut(eid).expect("entry checked above");
        e.edit_tracking(|e| {
            e.set_protected(fields::PASSWORD, &login.password);
            if new_username {
                // keep the field's protection flag, like `set_fields`
                if e.fields
                    .get(fields::USERNAME)
                    .is_some_and(|f| f.is_protected())
                {
                    e.set_protected(fields::USERNAME, username);
                } else {
                    e.set_unprotected(fields::USERNAME, username);
                }
            }
            e.times.last_modification = Some(Times::now());
        });
        move_snapshot_last(&mut st.db, eid);
        st.touch();
        Ok(LoginSaved::Updated {
            entry_id: eid.uuid().to_string(),
        })
    }

    /// Adds the origin of `url` to an entry, for a login used on another site (`KnownElsewhere`):
    /// as `URL` when that is empty, else as an additional URL; the old version goes to history.
    /// The caller must know the entry's login: `username` (trimmed, case-insensitive) and
    /// `password` must be the entry's, else `InvalidOperation`, as for a non-web `url` and a
    /// save-only vault. The URL already fits: `Unchanged`.
    pub fn add_login_url(
        &self,
        entry_id: String,
        url: String,
        username: String,
        password: String,
    ) -> Result<LoginSaved, VaultError> {
        let page = url_site(&url).ok_or_else(not_a_web_address)?;
        let origin = new_entry_url(&url).ok_or_else(not_a_web_address)?;
        // one lock from check to write, as in `save_login`
        let mut st = self.lock();
        let eid = parse_entry_id(&entry_id)?;
        let e = live_entry(&st.db, eid)
            .ok_or_else(|| VaultError::NotFound { id: entry_id.clone() })?;
        if is_save_only(&st.db)
            || password.is_empty()
            || field(&e, fields::PASSWORD) != password
            || !same_username(&field(&e, fields::USERNAME), &username)
        {
            return Err(VaultError::InvalidOperation {
                message: "not this entry's login".into(),
            });
        }
        let fits = entry_urls(&e)
            .iter()
            .any(|u| url_site(u).is_some_and(|s| site_matches(&s, &page)));
        if fits {
            return Ok(LoginSaved::Unchanged { entry_id });
        }
        let mut e = st.db.entry_mut(eid).expect("entry checked above");
        e.edit_tracking(|e| {
            let main = e.get(fields::URL).unwrap_or_default().to_string();
            if main.trim().is_empty() {
                e.set_unprotected(fields::URL, &origin);
            } else {
                let mut list = extra_urls(e, &main);
                list.push(origin.clone());
                set_extra_urls(e, &main, &list);
            }
            e.times.last_modification = Some(Times::now());
        });
        move_snapshot_last(&mut st.db, eid);
        st.touch();
        Ok(LoginSaved::Updated {
            entry_id: eid.uuid().to_string(),
        })
    }

    /// Every entry with a web URL, as the system's AutoFill suggestions (host and username, no
    /// password): one per distinct site among the entry's URLs (`entry_urls`), so `entry_id`
    /// can repeat. Tree order, recycle bin skipped.
    pub fn credential_identities(&self) -> Vec<CredentialIdentity> {
        let mut identities = Vec::new();
        if self.save_only() {
            return identities;
        }
        self.visit_entries(|e| {
            let mut hosts = HashSet::new();
            for site in entry_urls(e).iter().filter_map(|u| url_site(u)) {
                let host = site.label();
                if hosts.insert(host.clone()) {
                    identities.push(CredentialIdentity {
                        entry_id: e.id().uuid().to_string(),
                        host,
                        username: field(e, fields::USERNAME),
                    });
                }
            }
        });
        identities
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
        if let Some(custom) = &draft.custom_fields {
            check_custom_fields(custom)?;
        }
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
                let current = st
                    .db
                    .entry(eid)
                    .ok_or_else(|| VaultError::NotFound { id: raw.clone() })?;
                let moved = current.parent().id() != gid;
                // Tracking always snapshots into history, so a no-op edit must not start one.
                if !moved && unchanged(&current, &draft) {
                    return Ok(eid.uuid().to_string());
                }
                let mut e = st.db.entry_mut(eid).expect("entry checked above");
                let mut moved_to = Ok(());
                e.edit_tracking(|e| {
                    set_fields(e, &draft);
                    e.times.last_modification = Some(Times::now());
                    if moved {
                        moved_to = e.move_to(gid);
                    }
                });
                move_snapshot_last(&mut st.db, eid);
                // The fields are already edited at this point, so mark dirty before bailing out.
                st.touch();
                moved_to.map_err(|_| VaultError::NotFound { id: group_id })?;
                eid
            }
        };
        st.touch();
        Ok(id.uuid().to_string())
    }

    /// The data of an entry's attachment, for viewing or exporting.
    pub fn attachment(&self, entry_id: String, name: String) -> Result<Vec<u8>, VaultError> {
        let st = self.lock();
        let entry = st
            .db
            .entry(parse_entry_id(&entry_id)?)
            .ok_or(VaultError::NotFound { id: entry_id })?;
        let data = entry
            .attachment_by_name(&name)
            .ok_or(VaultError::NotFound { id: name })?
            .get()
            .clone();
        Ok(data)
    }

    /// Attaches `data` as `name`, replacing an attachment with the same name. The previous
    /// version of the entry, with its attachments, goes into the history.
    pub fn add_attachment(
        &self,
        entry_id: String,
        name: String,
        data: Vec<u8>,
    ) -> Result<(), VaultError> {
        if name.trim().is_empty() {
            return Err(VaultError::InvalidOperation {
                message: "An attachment needs a name.".into(),
            });
        }
        let mut st = self.lock();
        let eid = parse_entry_id(&entry_id)?;
        if st.db.entry(eid).is_none() {
            return Err(VaultError::NotFound { id: entry_id });
        }
        snapshot_into_history(&mut st.db, eid);
        detach_attachment(&mut st.db, eid, &name);
        st.db
            .entry_mut(eid)
            .expect("entry checked above")
            .add_attachment(name, Value::protected(data));
        // the snapshot shifted the history positions the attachments refer to
        st.db.remove_unused_attachments();
        st.touch();
        Ok(())
    }

    /// Removes an attachment from the entry. It stays in the entry's history.
    pub fn remove_attachment(&self, entry_id: String, name: String) -> Result<(), VaultError> {
        let mut st = self.lock();
        let eid = parse_entry_id(&entry_id)?;
        let entry = st
            .db
            .entry(eid)
            .ok_or(VaultError::NotFound { id: entry_id })?;
        if entry.attachment_by_name(&name).is_none() {
            return Err(VaultError::NotFound { id: name });
        }
        snapshot_into_history(&mut st.db, eid);
        detach_attachment(&mut st.db, eid, &name);
        st.touch();
        Ok(())
    }

    /// The image bytes of a custom icon (`EntryIcon::Custom`).
    pub fn custom_icon(&self, id: String) -> Result<Vec<u8>, VaultError> {
        let st = self.lock();
        find_custom_icon(&st.db, &id)
            .and_then(|cid| st.db.custom_icon(cid).map(|i| i.data.clone()))
            .ok_or(VaultError::NotFound { id })
    }

    /// Sets the entry's icon. The previous version of the entry goes into the history; setting
    /// the icon it already has changes nothing.
    pub fn set_entry_icon(&self, entry_id: String, icon: EntryIcon) -> Result<(), VaultError> {
        let mut st = self.lock();
        let eid = parse_entry_id(&entry_id)?;
        let current = icon_of(
            st.db
                .entry(eid)
                .ok_or(VaultError::NotFound { id: entry_id })?
                .icon(),
            DEFAULT_ENTRY_ICON,
        );
        if current == icon {
            return Ok(());
        }
        let new = match &icon {
            EntryIcon::Builtin { index } if *index >= BUILTIN_ICON_COUNT => {
                return Err(VaultError::InvalidOperation {
                    message: "That icon does not exist.".into(),
                });
            }
            EntryIcon::Builtin { index } => Icon::BuiltIn(*index as usize),
            EntryIcon::Custom { id } => Icon::Custom(
                find_custom_icon(&st.db, id)
                    .ok_or_else(|| VaultError::NotFound { id: id.clone() })?,
            ),
        };
        snapshot_into_history(&mut st.db, eid);
        let mut e = st.db.entry_mut(eid).expect("entry checked above");
        match new {
            Icon::BuiltIn(i) => e.set_icon_builtin(i),
            Icon::Custom(cid) => e.set_icon_custom(cid).expect("icon checked above"),
        }
        st.touch();
        Ok(())
    }

    /// Sets the group's icon. Groups only use built-in icons; setting the one it already has
    /// changes nothing.
    pub fn set_group_icon(&self, group_id: String, icon: EntryIcon) -> Result<(), VaultError> {
        let mut st = self.lock();
        let gid = parse_group_id(&group_id)?;
        let current = icon_of(
            st.db
                .group(gid)
                .ok_or(VaultError::NotFound { id: group_id })?
                .icon(),
            DEFAULT_GROUP_ICON,
        );
        let index = match icon {
            EntryIcon::Builtin { index } if index < BUILTIN_ICON_COUNT => index,
            EntryIcon::Builtin { .. } => {
                return Err(VaultError::InvalidOperation {
                    message: "That icon does not exist.".into(),
                })
            }
            EntryIcon::Custom { .. } => {
                return Err(VaultError::InvalidOperation {
                    message: "Groups can only use built-in icons.".into(),
                })
            }
        };
        if current == (EntryIcon::Builtin { index }) {
            return Ok(());
        }
        let mut g = st.db.group_mut(gid).expect("group checked above");
        g.track_changes()
            .edit(|g| g.as_mut().set_icon_builtin(index as usize));
        st.touch();
        Ok(())
    }

    /// Uses a PNG (at most 256 KB) as the entry's icon and returns its custom icon id. An
    /// identical image already in the database is reused, and if that is already the entry's icon
    /// nothing changes. Otherwise the previous version of the entry goes into the history.
    pub fn set_entry_icon_image(
        &self,
        entry_id: String,
        png: Vec<u8>,
    ) -> Result<String, VaultError> {
        if !png.starts_with(&PNG_SIGNATURE) || png.len() > MAX_ICON_BYTES {
            return Err(VaultError::InvalidOperation {
                message: "The icon must be a PNG image of at most 256 KB.".into(),
            });
        }
        let mut st = self.lock();
        let eid = parse_entry_id(&entry_id)?;
        if st.db.entry(eid).is_none() {
            return Err(VaultError::NotFound { id: entry_id });
        }
        let existing = st
            .db
            .iter_all_custom_icons()
            .find(|i| i.data == png)
            .map(|i| i.id());
        let current = st.db.entry(eid).and_then(|e| e.icon().cloned());
        if let (Some(cid), Some(Icon::Custom(cur))) = (existing, current) {
            if cid == cur {
                return Ok(cid.uuid().to_string());
            }
        }
        snapshot_into_history(&mut st.db, eid);
        let mut e = st.db.entry_mut(eid).expect("entry checked above");
        let id = match existing {
            Some(cid) => {
                e.set_icon_custom(cid).expect("icon exists");
                cid
            }
            None => e.set_icon_custom_new(png).id(),
        };
        st.touch();
        Ok(id.uuid().to_string())
    }

    /// Imports the rows of a CSV file (from `read_csv`, mapping reviewed by the user) into a new
    /// group `group_name` inside `parent_id`. Rows without any mapped value are skipped.
    pub fn import_csv(
        &self,
        parent_id: String,
        group_name: String,
        table: CsvTable,
    ) -> Result<ImportResult, VaultError> {
        let mut st = self.lock();
        let parent = parse_group_id(&parent_id)?;
        let result = import_rows(&mut st.db, parent, &group_name, &table)?;
        st.touch();
        Ok(result)
    }

    /// The entry's older versions, oldest first.
    pub fn entry_history(&self, id: String) -> Result<Vec<HistoryVersion>, VaultError> {
        let st = self.lock();
        let entry = st
            .db
            .entry(parse_entry_id(&id)?)
            .ok_or(VaultError::NotFound { id })?;
        let count = entry.history.as_ref().map_or(0, |h| h.get_entries().len());
        Ok((0..count)
            .filter_map(|i| entry.historical(i))
            .enumerate()
            .map(|(i, v)| HistoryVersion {
                index: i as u32,
                modified: v.times.last_modification.map(|t| t.and_utc().timestamp()),
                entry: entry_detail(&v),
            })
            .collect())
    }

    /// Makes history version `index` the current one: fields, tags, icon, auto-type, colors and
    /// attachments. The current version goes into the history first, so the
    /// restore can be undone the same way.
    pub fn restore_version(&self, entry_id: String, index: u32) -> Result<(), VaultError> {
        let mut st = self.lock();
        let eid = parse_entry_id(&entry_id)?;
        let not_found = || VaultError::NotFound {
            id: format!("{entry_id} version {index}"),
        };
        let (old, files) = {
            let entry = st.db.entry(eid).ok_or_else(not_found)?;
            let version = entry.historical(index as usize).ok_or_else(not_found)?;
            let files: Vec<(String, AttachmentId, Value<Vec<u8>>)> = version
                .attachments_named()
                .map(|(name, a)| (name.to_string(), a.id(), a.data.clone()))
                .collect();
            ((*version).clone(), files)
        };
        snapshot_into_history(&mut st.db, eid);
        let icon = old.icon().cloned();
        {
            let mut e = st.db.entry_mut(eid).expect("entry checked above");
            match icon {
                Some(Icon::BuiltIn(i)) => e.set_icon_builtin(i),
                Some(Icon::Custom(cid)) => {
                    // the icon may have been removed from the database since
                    if e.set_icon_custom(cid).is_err() {
                        e.set_icon_none();
                    }
                }
                None => e.set_icon_none(),
            }
            e.fields = old.fields;
            e.tags = old.tags;
            e.autotype = old.autotype;
            e.custom_data = old.custom_data;
            e.foreground_color = old.foreground_color;
            e.background_color = old.background_color;
            e.override_url = old.override_url;
            e.quality_check = old.quality_check;
        }
        let current: Vec<(String, AttachmentId)> = st
            .db
            .entry(eid)
            .expect("entry checked above")
            .attachments_named()
            .map(|(name, a)| (name.to_string(), a.id()))
            .collect();
        for (name, id) in &current {
            if !files.iter().any(|(n, f, _)| n == name && f == id) {
                detach_attachment(&mut st.db, eid, name);
            }
        }
        for (name, id, data) in files {
            if !current.iter().any(|(n, c)| *n == name && *c == id) {
                // ponytail: re-adds a copy of the binary the history version uses, so the file
                // stores it twice; the crate has no public way to share a binary between versions
                st.db
                    .entry_mut(eid)
                    .expect("entry checked above")
                    .add_attachment(name, data);
            }
        }
        st.db.remove_unused_attachments();
        st.touch();
        Ok(())
    }

    /// Moves the entry to the recycle bin, which is created on first use. An entry already in the
    /// bin, or in a database whose bin is turned off, is deleted for good (`deletes_permanently`).
    pub fn delete_entry(&self, id: String) -> Result<(), VaultError> {
        let mut st = self.lock();
        let eid = parse_entry_id(&id)?;
        let parent = st
            .db
            .entry(eid)
            .ok_or(VaultError::NotFound { id })?
            .parent()
            .id();
        let target = recycle_target(&mut st.db, parent, None);
        let mut e = st.db.entry_mut(eid).expect("entry checked above");
        match target {
            Some(bin) => e.track_changes().move_to(bin).expect("the bin exists"),
            None => e.track_changes().remove(),
        }
        move_snapshot_last(&mut st.db, eid);
        st.touch();
        Ok(())
    }

    /// True if deleting this entry or group removes it for good instead of moving it to the
    /// recycle bin.
    pub fn deletes_permanently(&self, id: String) -> bool {
        let st = self.lock();
        let Ok(uuid) = Uuid::parse_str(&id) else {
            return false;
        };
        let db = &st.db;
        let (group, deleted) = match db.entry(EntryId::from_uuid(uuid)) {
            Some(e) => (e.parent().id(), None),
            None => (GroupId::from_uuid(uuid), Some(GroupId::from_uuid(uuid))),
        };
        !bin_enabled(db)
            || db
                .recycle_bin()
                .is_some_and(|bin| bin_blocks(db, bin.id(), group, deleted))
    }

    /// Id of the recycle bin group, if the database has one.
    pub fn recycle_bin_id(&self) -> Option<String> {
        self.lock()
            .db
            .recycle_bin()
            .map(|g| g.id().uuid().to_string())
    }

    /// Moves an entry or group out of the recycle bin, back to where it was deleted from (or to
    /// the root group if that place is gone or itself in the bin). Returns the group it is now in.
    pub fn restore(&self, id: String) -> Result<String, VaultError> {
        let mut st = self.lock();
        let uuid = Uuid::parse_str(&id).map_err(|_| VaultError::NotFound { id: id.clone() })?;
        let db = &mut st.db;
        let bin = db.recycle_bin().map(|g| g.id());
        let back = |db: &Database, previous: Option<GroupId>| {
            previous
                .filter(|p| bin.is_none_or(|bin| !within(db, *p, bin)))
                .unwrap_or_else(|| db.root().id())
        };
        let target = if let Some(e) = db.entry(EntryId::from_uuid(uuid)) {
            let target = back(db, e.previous_parent().map(|g| g.id()));
            let mut e = db
                .entry_mut(EntryId::from_uuid(uuid))
                .expect("entry checked above");
            e.track_changes().move_to(target).expect("target exists");
            move_snapshot_last(db, EntryId::from_uuid(uuid));
            target
        } else if let Some(g) = db.group(GroupId::from_uuid(uuid)) {
            if Some(g.id()) == bin || g.parent().is_none() {
                return Err(VaultError::InvalidOperation {
                    message: "This group cannot be restored.".into(),
                });
            }
            let target = back(db, g.previous_parent().map(|g| g.id()));
            let mut g = db
                .group_mut(GroupId::from_uuid(uuid))
                .expect("group checked above");
            g.track_changes()
                .move_to(target)
                .expect("target is outside the group");
            target
        } else {
            return Err(VaultError::NotFound { id });
        };
        st.touch();
        Ok(target.uuid().to_string())
    }

    /// Moves an entry or group into another group (drag and drop). The recycle bin is no target:
    /// deleting has its own method. A group cannot go into itself or one of its subgroups.
    pub fn move_to_group(&self, id: String, group_id: String) -> Result<(), VaultError> {
        let mut st = self.lock();
        let uuid = Uuid::parse_str(&id).map_err(|_| VaultError::NotFound { id: id.clone() })?;
        let target = GroupId::from_uuid(
            Uuid::parse_str(&group_id).map_err(|_| VaultError::NotFound { id: group_id.clone() })?,
        );
        let db = &mut st.db;
        if db.group(target).is_none() {
            return Err(VaultError::NotFound { id: group_id });
        }
        if db.recycle_bin().is_some_and(|bin| within(db, target, bin.id())) {
            return Err(VaultError::InvalidOperation {
                message: "Use delete to move items to the recycle bin.".into(),
            });
        }
        if let Some(e) = db.entry(EntryId::from_uuid(uuid)) {
            if e.parent().id() == target {
                return Ok(());
            }
            let eid = e.id();
            db.entry_mut(eid)
                .expect("entry checked above")
                .track_changes()
                .move_to(target)
                .expect("target exists");
            move_snapshot_last(db, eid);
        } else if let Some(g) = db.group(GroupId::from_uuid(uuid)) {
            let gid = g.id();
            if g.parent().is_none() || within(db, target, gid) {
                return Err(VaultError::InvalidOperation {
                    message: "A group cannot be moved into itself.".into(),
                });
            }
            if g.parent().is_some_and(|p| p.id() == target) {
                return Ok(());
            }
            db.group_mut(gid)
                .expect("group checked above")
                .track_changes()
                .move_to(target)
                .expect("target is outside the group");
        } else {
            return Err(VaultError::NotFound { id });
        }
        st.touch();
        Ok(())
    }

    /// Deletes everything in the recycle bin for good. The bin itself stays.
    pub fn empty_recycle_bin(&self) -> Result<(), VaultError> {
        let mut st = self.lock();
        let Some(bin) = st.db.recycle_bin() else {
            return Ok(());
        };
        let entries: Vec<EntryId> = bin.entries().map(|e| e.id()).collect();
        let groups: Vec<GroupId> = bin.groups().map(|g| g.id()).collect();
        if entries.is_empty() && groups.is_empty() {
            return Ok(());
        }
        for id in entries {
            st.db
                .entry_mut(id)
                .expect("child of the bin")
                .track_changes()
                .remove();
        }
        for id in groups {
            st.db
                .group_mut(id)
                .expect("child of the bin")
                .track_changes()
                .remove()
                .expect("not the root group");
        }
        st.touch();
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
        st.touch();
        Ok(id)
    }

    /// True for a vault that only stores logins: browser extension, AutoFill and Autofill never
    /// get entries or passkeys from it (`entries_for_url`, `entries_for_android_app`,
    /// `credential_identities`, `passkeys_for_rp`, `passkey_assert`). Saving new logins into it,
    /// search and copy in the app still work. Stored in the file's custom data.
    pub fn save_only(&self) -> bool {
        is_save_only(&self.lock().db)
    }

    pub fn set_save_only(&self, on: bool) {
        let mut st = self.lock();
        if is_save_only(&st.db) == on {
            return;
        }
        if on {
            st.db.meta.custom_data.insert(
                SAVE_ONLY_KEY.into(),
                CustomDataItem {
                    value: Some(CustomDataValue::Binary(SAVE_ONLY_VALUE.to_vec())),
                    last_modification_time: None,
                },
            );
        } else {
            st.db.meta.custom_data.remove(SAVE_ONLY_KEY);
        }
        st.touch();
    }

    /// Adds the starter groups of the customer vault template under the root group and sets
    /// `save_only`. Meant for a freshly created vault; calling it again adds the groups a second
    /// time.
    pub fn add_customer_template(&self) -> Result<(), VaultError> {
        self.set_save_only(true);
        let root = self.root().id;
        for name in CUSTOMER_GROUPS {
            self.create_group(root.clone(), name.to_string())?;
        }
        Ok(())
    }

    pub fn rename_group(&self, id: String, name: String) -> Result<(), VaultError> {
        let mut st = self.lock();
        let mut g = st
            .db
            .group_mut(parse_group_id(&id)?)
            .ok_or(VaultError::NotFound { id })?;
        g.track_changes().edit(|g| g.name = name);
        st.touch();
        Ok(())
    }

    /// Removes the group with all subgroups and entries. The root group cannot be deleted.
    /// Moves the group with everything in it to the recycle bin, like `delete_entry`. The bin
    /// itself, groups in it, and a group that contains the bin are deleted for good.
    pub fn delete_group(&self, id: String) -> Result<(), VaultError> {
        let mut st = self.lock();
        let gid = parse_group_id(&id)?;
        match st.db.group(gid) {
            None => return Err(VaultError::NotFound { id }),
            Some(g) if g.parent().is_none() => {
                return Err(VaultError::InvalidOperation {
                    message: "The root group cannot be deleted.".into(),
                })
            }
            Some(_) => {}
        }
        let target = recycle_target(&mut st.db, gid, Some(gid));
        let mut g = st.db.group_mut(gid).expect("group checked above");
        match target {
            Some(bin) => g
                .track_changes()
                .move_to(bin)
                .expect("the bin is outside the group"),
            // the keepass crate only fails for the root group, which is refused above
            None => g
                .track_changes()
                .remove()
                .map_err(|e| VaultError::InvalidOperation {
                    message: e.to_string(),
                })?,
        }
        st.touch();
        Ok(())
    }

    /// Weak (zxcvbn score below 3) and reused passwords. The recycle bin and empty passwords are
    /// skipped. Slow for big databases: call it off the main thread.
    pub fn audit(&self) -> AuditReport {
        audit::audit(self.credentials())
    }

    /// SHA-1 prefix and suffix of every non-empty password outside the recycle bin, for the
    /// breach check: send only the prefix, match the suffix with `breach_count`.
    pub fn breach_probes(&self) -> Vec<BreachProbe> {
        audit::probes(self.credentials())
    }

    /// True once an edit succeeded since open.
    pub fn is_dirty(&self) -> bool {
        self.lock().dirty
    }
}

impl Vault {
    /// Validates `settings` and puts them in the open database, returning the replaced cipher and KDF.
    fn swap_encryption(
        &self,
        settings: EncryptionSettings,
    ) -> Result<(OuterCipherConfig, KdfConfig), VaultError> {
        let invalid = |message: &str| VaultError::InvalidOperation { message: message.into() };
        let outer = match settings.cipher {
            Cipher::Aes256 => OuterCipherConfig::AES256,
            Cipher::ChaCha20 => OuterCipherConfig::ChaCha20,
            Cipher::Twofish => return Err(invalid("Twofish cannot be chosen")),
        };
        if !(8..=1024).contains(&settings.memory_mib)
            || !(1..=1000).contains(&settings.iterations)
            || !(1..=16).contains(&settings.parallelism)
        {
            return Err(invalid("encryption settings out of range"));
        }
        if self.needs_format_upgrade() {
            return Err(invalid("KDBX 3.1 supports only AES-KDF; upgrade the database to KDBX 4 first"));
        }
        let kdf = KdfConfig::Argon2id {
            iterations: settings.iterations,
            memory: u64::from(settings.memory_mib) * 1024 * 1024,
            parallelism: settings.parallelism,
            version: argon2::Version::Version13,
        };
        let mut st = self.lock();
        Ok((
            std::mem::replace(&mut st.db.config.outer_cipher_config, outer),
            std::mem::replace(&mut st.db.config.kdf_config, kdf),
        ))
    }

    fn restore_encryption(&self, old: (OuterCipherConfig, KdfConfig)) {
        let mut st = self.lock();
        st.db.config.outer_cipher_config = old.0;
        st.db.config.kdf_config = old.1;
    }

    fn from_bytes(
        bytes: Vec<u8>,
        password: Option<String>,
        keyfile: Option<Vec<u8>>,
        path: Option<PathBuf>,
    ) -> Result<Arc<Vault>, VaultError> {
        let mut key = DatabaseKey::new();
        if let Some(p) = &password {
            key = key.with_password(p);
        }
        if let Some(k) = &keyfile {
            key = key.with_keyfile(&mut k.as_slice())?;
        }

        let db = parse(&bytes, key.clone()).map_err(map_open_error)?;
        let file_hash = Sha256::digest(&bytes).into();

        Ok(Arc::new(Vault {
            state: Mutex::new(State {
                db,
                key,
                path,
                file_hash,
                dirty: false,
                generation: 0,
            }),
            save_lock: Mutex::new(()),
        }))
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // Poisoned = a thread panicked while holding the lock, possibly mid-edit. Edits mutate
        // the keepass tree step by step, so such an edit may be half applied, but the tree itself
        // stays structurally valid. Keep serving it rather than bricking an open vault.
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Every entry with its password, so the slow analysis runs without the state lock.
    fn credentials(&self) -> Vec<Credential> {
        let mut credentials = Vec::new();
        self.visit_entries(|e| {
            credentials.push(Credential {
                entry: entry_summary(e),
                password: field(e, fields::PASSWORD),
            })
        });
        credentials
    }

    /// Calls `f` for every entry in tree order, outside the recycle bin.
    fn visit_entries(&self, mut f: impl FnMut(&EntryRef<'_>)) {
        let st = self.lock();
        let bin = st.db.recycle_bin().map(|g| g.id());
        visit_group(st.db.root(), bin, &mut f);
    }
}

/// Settings for new databases. The keepass crate's default KDF (Argon2d, 1 MiB) is far too weak,
/// so use Argon2id with 64 MiB like KeePassXC and tune the iterations to this machine.
fn empty_database(name: String) -> Database {
    let mut db = Database::with_config(new_database_config());
    db.meta.database_name = Some(name.clone());
    db.meta.generator = Some("Oxkey".into());
    db.meta.history_max_items = Some(DEFAULT_HISTORY_ITEMS);
    db.meta.history_max_size = Some(DEFAULT_HISTORY_SIZE);
    db.root_mut().name = name;
    db
}

fn new_database_config() -> DatabaseConfig {
    let mut config = DatabaseConfig::default();
    config.kdf_config = KdfConfig::Argon2id {
        iterations: calibrate_iterations(KDF_MEMORY, KDF_PARALLELISM, KDF_TARGET),
        memory: KDF_MEMORY,
        parallelism: KDF_PARALLELISM,
        version: argon2::Version::Version13,
    };
    config
}

const KDF_MEMORY: u64 = 64 * 1024 * 1024;
const KDF_PARALLELISM: u32 = 4;
const KDF_TARGET: std::time::Duration = std::time::Duration::from_secs(1);
// Floor: a fast machine must not end up with a weak KDF. Ceiling: a slow one must not make
// unlocking on faster devices pointless, or the database unusable on a phone.
const KDF_MIN_ITERATIONS: u64 = 10;
const KDF_MAX_ITERATIONS: u64 = 200;

/// Iterations that make one Argon2id run with this memory and these lanes take about `target`
/// on this machine, like KeePassXC's benchmark. Two timed runs give the cost per iteration; a
/// single run would also count the one-off setup (allocating the memory, starting threads) and
/// undershoot.
fn calibrate_iterations(memory: u64, lanes: u32, target: std::time::Duration) -> u64 {
    // `Instant::now()` panics on wasm32-unknown-unknown, so no timing there: the floor takes
    // about 0.6 s at 64 MiB in Node.
    if cfg!(target_arch = "wasm32") {
        return KDF_MIN_ITERATIONS;
    }
    let time = |iterations: u32| {
        let config = argon2::Config {
            variant: argon2::Variant::Argon2id,
            version: argon2::Version::Version13,
            mem_cost: (memory / 1024) as u32,
            time_cost: iterations,
            lanes,
            thread_mode: argon2::ThreadMode::Parallel, // same as the keepass crate
            ..argon2::Config::default()
        };
        let start = std::time::Instant::now();
        argon2::hash_raw(b"oxkey-benchmark", b"oxkey-benchmark-salt", &config)
            .map(|_| start.elapsed())
            .ok()
    };
    match (time(1), time(5)) {
        (Some(one), Some(five)) => iterations_for(five.saturating_sub(one) / 4, target),
        _ => KDF_MIN_ITERATIONS,
    }
}

fn iterations_for(per_iteration: std::time::Duration, target: std::time::Duration) -> u64 {
    let n = target.as_nanos() / per_iteration.as_nanos().max(1);
    n.clamp(KDF_MIN_ITERATIONS as u128, KDF_MAX_ITERATIONS as u128) as u64
}

/// Times Argon2id on this machine and returns the iteration count that makes one unlock with
/// `memory_mib` and `parallelism` take about `target_ms` (limited to 10 to 200). Runs about
/// 6 iterations' worth of work, so it takes a fraction of a second; call it off the main thread.
#[uniffi::export]
pub fn measure_iterations(memory_mib: u32, parallelism: u32, target_ms: u32) -> u64 {
    calibrate_iterations(
        u64::from(memory_mib.clamp(8, 1024)) * 1024 * 1024,
        parallelism.clamp(1, 16),
        std::time::Duration::from_millis(u64::from(target_ms)),
    )
}

fn parse(bytes: &[u8], key: DatabaseKey) -> Result<Database, DatabaseOpenError> {
    let mut db = Database::parse(bytes, key)?;
    // The crate writes only the current KDBX 4 minor version. 4.0 files (e.g. KeePassXC with
    // CustomData) are bumped silently: 4.x readers accept newer minors. Not dirty: the bump
    // reaches the disk with the next real edit.
    if matches!(db.config.version, DatabaseVersion::KDB4(_)) {
        db.config.version = DatabaseConfig::default().version;
    }
    Ok(db)
}

fn serialize(db: &Database, key: DatabaseKey) -> Result<Vec<u8>, VaultError> {
    let mut out = Vec::new();
    db.save(&mut out, key).map_err(|e| match e {
        DatabaseSaveError::Io(e) => e.into(),
        DatabaseSaveError::UnsupportedVersion => VaultError::InvalidOperation {
            message: "saving is supported for KDBX 4 only; this database uses an older format"
                .into(),
        },
        other => VaultError::InvalidOperation {
            message: other.to_string(),
        },
    })?;
    Ok(out)
}

fn parse_entry_id(id: &str) -> Result<EntryId, VaultError> {
    Uuid::parse_str(id)
        .map(EntryId::from_uuid)
        .map_err(|_| VaultError::NotFound { id: id.into() })
}

/// KeePass turns the recycle bin on unless the database says otherwise.
fn bin_enabled(db: &Database) -> bool {
    db.meta.recyclebin_enabled != Some(false)
}

/// `group` is `ancestor` or inside it.
fn within(db: &Database, group: GroupId, ancestor: GroupId) -> bool {
    let mut current = Some(group);
    while let Some(id) = current {
        if id == ancestor {
            return true;
        }
        current = db.group(id).and_then(|g| g.parent().map(|p| p.id()));
    }
    false
}

/// Deleting from `group` (or deleting the group `deleted`) cannot use `bin`: it already is in the
/// bin, or the deleted group contains the bin.
fn bin_blocks(db: &Database, bin: GroupId, group: GroupId, deleted: Option<GroupId>) -> bool {
    within(db, group, bin) || deleted.is_some_and(|d| within(db, bin, d))
}

/// Where a deletion from `group` goes: the recycle bin (created if missing), or `None` for a
/// permanent delete. `deleted` is the group being deleted, if it is a group.
fn recycle_target(db: &mut Database, group: GroupId, deleted: Option<GroupId>) -> Option<GroupId> {
    if !bin_enabled(db) {
        return None;
    }
    if let Some(bin) = db.recycle_bin().map(|g| g.id()) {
        return (!bin_blocks(db, bin, group, deleted)).then_some(bin);
    }
    // a group cannot contain a bin that does not exist yet
    let id = {
        let mut root = db.root_mut();
        let mut bin = root.add_group();
        // the same as KeePass: trash icon, left out of search and auto-type
        bin.name = "Recycle Bin".into();
        bin.set_icon_builtin(43);
        bin.enable_autotype = Some(false);
        bin.enable_searching = Some(false);
        bin.id()
    };
    db.meta.recyclebin_uuid = Some(id.uuid());
    db.meta.recyclebin_changed = Some(Times::now());
    Some(id)
}

/// Puts the entry as it is now into its history and stamps the modification time.
fn snapshot_into_history(db: &mut Database, eid: EntryId) {
    if let Some(mut e) = db.entry_mut(eid) {
        e.edit_tracking(|e| e.times.last_modification = Some(Times::now()));
    }
    move_snapshot_last(db, eid);
}

/// keepass 0.17's change tracking puts the new snapshot at the front of the history, but KeePass
/// and KeePassXC keep it oldest first and trim from the front when `HistoryMaxItems` is reached,
/// which would drop the newest snapshot first. Moves it to the end. Call right after every
/// tracked entry change; an entry that was deleted for good is skipped.
fn move_snapshot_last(db: &mut Database, eid: EntryId) {
    let Some(mut e) = db.entry_mut(eid) else {
        return;
    };
    let Some(history) = e.history.take() else {
        return;
    };
    let mut versions = history.get_entries().clone();
    if !versions.is_empty() {
        let newest = versions.remove(0);
        versions.push(newest);
    }
    // add_entry inserts at the front, so add newest first
    let mut ordered = History::default();
    for v in versions.into_iter().rev() {
        ordered.add_entry(v);
    }
    e.history = Some(ordered);
    // the attachments refer to history positions, which changed
    db.remove_unused_attachments();
    trim_history(db, eid);
}

/// What KeePass uses when the database sets no history limit.
const DEFAULT_HISTORY_ITEMS: isize = 10;
const DEFAULT_HISTORY_SIZE: isize = 6 * 1024 * 1024;

/// Enforces `HistoryMaxItems` and `HistoryMaxSize` (the KeePass defaults when the database sets
/// none; a negative value means unlimited) on one entry by dropping its oldest versions; the
/// keepass crate ignores both. Call after every history change. Binaries that only the dropped
/// versions used go too.
/// A merge adds the other side's versions to the histories; applies the size limits again.
fn trim_all_histories(db: &mut Database) {
    let mut ids = Vec::new();
    visit_group(db.root(), None, &mut |e| ids.push(e.id()));
    for id in ids {
        trim_history(db, id);
    }
}

fn trim_history(db: &mut Database, eid: EntryId) {
    let limit = |v: Option<isize>, default: isize| usize::try_from(v.unwrap_or(default)).ok();
    let max_items = limit(db.meta.history_max_items, DEFAULT_HISTORY_ITEMS);
    let max_size = limit(db.meta.history_max_size, DEFAULT_HISTORY_SIZE);
    let Some(entry) = db.entry(eid) else {
        return;
    };
    let count = entry.history.as_ref().map_or(0, |h| h.get_entries().len());
    // KeePass counts field names and values plus attachment data of every version
    let sizes: Vec<usize> = (0..count)
        .filter_map(|i| entry.historical(i))
        .map(|v| {
            let fields: usize = v.fields.iter().map(|(k, f)| k.len() + f.get().len()).sum();
            fields + v.attachments().map(|a| a.get().len()).sum::<usize>()
        })
        .collect();
    let mut dropped = count.saturating_sub(max_items.unwrap_or(usize::MAX));
    let mut total: usize = sizes.iter().skip(dropped).sum();
    if let Some(max_size) = max_size {
        while total > max_size && dropped < sizes.len() {
            total -= sizes[dropped];
            dropped += 1;
        }
    }
    if dropped == 0 {
        return;
    }
    let Some(mut e) = db.entry_mut(eid) else {
        return;
    };
    let Some(history) = e.history.take() else {
        return;
    };
    // oldest first; add_entry inserts at the front, so add the newest first
    let mut kept = History::default();
    for v in history.get_entries().iter().skip(dropped).rev() {
        kept.add_entry(v.clone());
    }
    e.history = Some(kept);
    db.remove_unused_attachments();
}

/// Removes attachment `name` from the current version of the entry only; a missing name is a
/// no-op. keepass 0.17's `remove_attachment_by_name` also drops the history's references and
/// deletes the binary when nothing else uses it, so history versions would point to a missing
/// binary and the saved file would be broken. While removing, the history is parked on a
/// temporary entry, which keeps the binary referenced.
fn detach_attachment(db: &mut Database, eid: EntryId, name: &str) {
    if db
        .entry(eid)
        .is_none_or(|e| e.attachment_by_name(name).is_none())
    {
        return;
    }
    let history = db.entry_mut(eid).and_then(|mut e| e.history.take());
    let holder = db.root_mut().add_entry().id();
    db.entry_mut(holder).expect("just added").history = history;
    db.remove_unused_attachments();
    db.entry_mut(eid)
        .expect("checked above")
        .remove_attachment_by_name(name);
    let mut h = db.entry_mut(holder).expect("just added");
    let history = h.history.take();
    // no attachments and no history left, so this touches no binary and records no deletion
    h.remove();
    db.entry_mut(eid).expect("checked above").history = history;
    db.remove_unused_attachments();
}

/// The package of an `androidapp://<package>` URL (letters, digits, `.`, `_`, `-`), else `None`.
fn android_package(url: &str) -> Option<&str> {
    url.trim().strip_prefix("androidapp://").filter(|p| {
        !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
    })
}

fn not_a_web_address() -> VaultError {
    VaultError::InvalidOperation {
        message: "not a web address".into(),
    }
}

/// Usernames as typed into login forms: surrounding spaces and case do not matter.
fn same_username(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

/// The relying party ID (lowercase) if a page on `origin` may use it: https (or http on
/// `localhost`), and `rp_id` is the origin's host or a parent domain of it. Ports do not matter.
/// There is no public suffix list, so `co.uk` passes for `a.co.uk`.
fn check_rp_id(origin: &str, rp_id: &str) -> Result<String, VaultError> {
    let invalid = || VaultError::InvalidOperation {
        message: "relying party does not fit the page".into(),
    };
    let origin = origin.trim().to_lowercase();
    let (scheme, rest) = origin.split_once("://").ok_or_else(invalid)?;
    let host = rest.split(['/', ':']).next().unwrap_or_default();
    let rp = rp_id.trim().to_lowercase();
    let valid_host = |h: &str| {
        !h.is_empty()
            && h.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
            && h.parse::<std::net::Ipv4Addr>().is_err()
    };
    let secure = scheme == "https" || (scheme == "http" && host == "localhost");
    let fits = rp == host
        || (rp.contains('.')
            && host
                .strip_suffix(rp.as_str())
                .is_some_and(|sub| sub.ends_with('.')));
    if secure && valid_host(host) && valid_host(&rp) && fits {
        Ok(rp)
    } else {
        Err(invalid())
    }
}

/// The entry, unless it is missing or in the recycle bin.
fn live_entry(db: &Database, eid: EntryId) -> Option<EntryRef<'_>> {
    let e = db.entry(eid)?;
    let bin = db.recycle_bin().map(|g| g.id());
    (!bin.is_some_and(|bin| within(db, e.parent().id(), bin))).then_some(e)
}

fn parse_group_id(id: &str) -> Result<GroupId, VaultError> {
    Uuid::parse_str(id)
        .map(GroupId::from_uuid)
        .map_err(|_| VaultError::NotFound { id: id.into() })
}

fn draft_fields(d: &EntryDraft) -> [(&'static str, &str); 5] {
    [
        (fields::TITLE, &d.title),
        (fields::USERNAME, &d.username),
        (fields::PASSWORD, &d.password),
        (fields::URL, &d.url),
        (fields::NOTES, &d.notes),
    ]
}

fn unchanged(e: &Entry, d: &EntryDraft) -> bool {
    let standard = draft_fields(d)
        .iter()
        .all(|(k, v)| e.get(k).unwrap_or_default() == *v);
    let by_list = d.extra_urls.is_some();
    let ours = |k: &str| !(by_list && extra_url_number(k).is_some());
    let custom = d.custom_fields.as_ref().is_none_or(|list| {
        let current = e
            .fields
            .keys()
            .filter(|k| !is_standard(k) && !is_passkey_field(k) && ours(k))
            .count();
        let list: Vec<&CustomField> = list.iter().filter(|f| ours(&f.key)).collect();
        list.len() == current
            && list.iter().all(|f| {
                e.fields
                    .get(&f.key)
                    .is_some_and(|v| *v.get() == f.value && v.is_protected() == f.protected)
            })
    });
    let urls = d
        .extra_urls
        .as_ref()
        .is_none_or(|list| extra_urls(e, &d.url) == clean_extra_urls(list, &d.url));
    let tags = d
        .tags
        .as_ref()
        .is_none_or(|list| normalize_tags(list) == e.tags);
    standard && custom && tags && urls
}

/// KeePass separates tags with `,` or `;`. Duplicates differing only in case collapse into the
/// first spelling.
fn normalize_tags(list: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    list.iter()
        .flat_map(|t| t.split([',', ';']))
        .map(str::trim)
        .filter(|t| !t.is_empty() && seen.insert(t.to_lowercase()))
        .map(String::from)
        .collect()
}

pub(crate) fn is_standard(key: &str) -> bool {
    fields::KNOWN_FIELDS.contains(&key)
}

fn check_custom_fields(list: &[CustomField]) -> Result<(), VaultError> {
    let invalid = |message: String| Err(VaultError::InvalidOperation { message });
    let mut seen = HashSet::new();
    for f in list {
        if f.key.trim().is_empty() {
            return invalid("Every custom field needs a name.".into());
        }
        if is_standard(&f.key) {
            return invalid(format!("\u{201C}{}\u{201D} is a standard field.", f.key));
        }
        if !seen.insert(f.key.as_str()) {
            return invalid(format!(
                "There are two custom fields named \u{201C}{}\u{201D}.",
                f.key
            ));
        }
    }
    Ok(())
}

/// Writes the five standard fields and, if given, the custom fields and tags. Another client may have
/// protected e.g. Notes, so an existing standard field keeps its protection flag; the password
/// is always protected. Custom fields take the flag from the draft.
pub(crate) fn set_fields(e: &mut Entry, d: &EntryDraft) {
    for (k, v) in draft_fields(d) {
        let protect = k == fields::PASSWORD || e.fields.get(k).is_some_and(|f| f.is_protected());
        if protect {
            e.set_protected(k, v);
        } else {
            e.set_unprotected(k, v);
        }
    }
    let by_list = d.extra_urls.is_some(); // then `extra_urls` owns the additional-URL fields
    if let Some(list) = &d.custom_fields {
        e.fields.retain(|k, _| {
            is_standard(k)
                || is_passkey_field(k)
                || (by_list && extra_url_number(k).is_some())
                || list.iter().any(|f| f.key == *k)
        });
        for f in list.iter().filter(|f| !(by_list && extra_url_number(&f.key).is_some())) {
            if f.protected {
                e.set_protected(&f.key, &f.value);
            } else {
                e.set_unprotected(&f.key, &f.value);
            }
        }
    }
    if let Some(list) = &d.tags {
        e.tags = normalize_tags(list);
    }
    if let Some(list) = &d.extra_urls {
        set_extra_urls(e, &d.url, list);
    }
}

fn field(e: &EntryRef<'_>, name: &str) -> String {
    e.get(name).unwrap_or_default().to_string()
}

/// Every address of an entry: its `URL`, then the additional URLs of Keepass2Android and
/// KeePassXC (`KP2A_URL`, then `KP2A_URL_<n>` by number). Keys match case-sensitively and `<n>`
/// is digits only; other `KP2A_URL*` keys are ignored. Values are trimmed; empty ones and exact
/// duplicates (first kept) are dropped. Nothing here writes those fields.
fn entry_urls(e: &Entry) -> Vec<String> {
    urls_with_main(e, e.get(fields::URL).unwrap_or_default())
}

fn urls_with_main(e: &Entry, main: &str) -> Vec<String> {
    let extra = e
        .fields
        .keys()
        .filter_map(|k| Some((extra_url_number(k)?, k.as_str())))
        .collect::<Vec<_>>();
    urls_in_order(main, extra, |k| e.get(k).unwrap_or_default().to_string())
}

/// The addresses of an entry besides its main `url` (trimmed), in the order of `entry_urls`.
fn extra_urls(e: &Entry, url: &str) -> Vec<String> {
    let url = url.trim();
    urls_with_main(e, "").into_iter().filter(|u| u != url).collect()
}

/// `list` as stored: trimmed, de-duplicated (first kept), without empty ones and the main `url`.
fn clean_extra_urls(list: &[String], url: &str) -> Vec<String> {
    let url = url.trim();
    let mut out: Vec<String> = Vec::new();
    for u in list.iter().map(|u| u.trim()) {
        if !u.is_empty() && u != url && !out.iter().any(|o| o == u) {
            out.push(u.to_string());
        }
    }
    out
}

/// True for the fields that hold additional URLs: `KP2A_URL` and `KP2A_URL_<n>` (digits only,
/// case-sensitive). Editors that edit the addresses as a list leave these out of the custom fields.
#[uniffi::export]
pub fn is_extra_url_key(key: String) -> bool {
    extra_url_number(&key).is_some()
}

/// Writes the additional-URL fields from `list` (see `EntryDraft::extra_urls`) unless the entry
/// already has these addresses, so foreign key names and their order survive an unrelated edit.
fn set_extra_urls(e: &mut Entry, url: &str, list: &[String]) {
    let wanted = clean_extra_urls(list, url);
    if extra_urls(e, url) == wanted {
        return;
    }
    e.fields.retain(|k, _| extra_url_number(k).is_none());
    for (i, u) in wanted.iter().enumerate() {
        e.set_unprotected(&format!("KP2A_URL_{}", i + 1), u);
    }
}

/// The position of an additional-URL field: `KP2A_URL` is 0, `KP2A_URL_<n>` is `n`.
fn extra_url_number(key: &str) -> Option<u32> {
    let rest = key.strip_prefix("KP2A_URL")?;
    if rest.is_empty() {
        return Some(0);
    }
    let digits = rest.strip_prefix('_')?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// `main`, then the values of `extra` (number, key) sorted by number and key, cleaned as in `entry_urls`.
fn urls_in_order(
    main: &str,
    mut extra: Vec<(u32, &str)>,
    value: impl Fn(&str) -> String,
) -> Vec<String> {
    extra.sort_unstable();
    let mut urls: Vec<String> = Vec::new();
    for v in std::iter::once(main.to_string()).chain(extra.into_iter().map(|(_, k)| value(k))) {
        let v = v.trim();
        if !v.is_empty() && !urls.iter().any(|u| u == v) {
            urls.push(v.to_string());
        }
    }
    urls
}

/// KeePass' defaults when a file names no icon: key for entries, folder for groups.
const SAVE_ONLY_KEY: &str = "oxkey_save_only";
// Binary, not String: the keepass crate reads every CustomData value back as base64 binary.
const SAVE_ONLY_VALUE: &[u8] = b"true";

fn is_save_only(db: &Database) -> bool {
    matches!(
        db.meta.custom_data.get(SAVE_ONLY_KEY).and_then(|i| i.value.as_ref()),
        Some(CustomDataValue::Binary(v)) if v == SAVE_ONLY_VALUE
    )
}

/// Starter groups of the customer vault template.
const CUSTOMER_GROUPS: [&str; 6] = [
    "Servers",
    "Network & Wi-Fi",
    "Microsoft 365",
    "Mail",
    "Admin access",
    "Licenses",
];

const DEFAULT_ENTRY_ICON: u32 = 0;
const DEFAULT_GROUP_ICON: u32 = 48;
/// KeePass ships 69 built-in icons, indices 0 to 68.
const BUILTIN_ICON_COUNT: u32 = 69;
const MAX_ICON_BYTES: usize = 256 * 1024;
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

fn icon_of(icon: Option<&Icon>, default: u32) -> EntryIcon {
    match icon {
        Some(Icon::BuiltIn(i)) => EntryIcon::Builtin { index: *i as u32 },
        Some(Icon::Custom(id)) => EntryIcon::Custom {
            id: id.uuid().to_string(),
        },
        None => EntryIcon::Builtin { index: default },
    }
}

fn find_custom_icon(db: &Database, id: &str) -> Option<CustomIconId> {
    let uuid = Uuid::parse_str(id).ok()?;
    db.iter_all_custom_icons()
        .map(|i| i.id())
        .find(|i| i.uuid() == uuid)
}

fn entry_summary(e: &EntryRef<'_>) -> EntrySummary {
    EntrySummary {
        id: e.id().uuid().to_string(),
        title: field(e, fields::TITLE),
        username: field(e, fields::USERNAME),
        url: field(e, fields::URL),
        icon: icon_of(e.icon(), DEFAULT_ENTRY_ICON),
        has_totp: crate::totp::has_totp(&custom_fields(e)),
        has_passkey: e.get(crate::passkey::PRIVATE_KEY_PEM).is_some_and(|k| !k.trim().is_empty()),
        has_ssh_key: e.attachment_by_name(ssh::SETTINGS_ATTACHMENT).is_some(),
    }
}

fn group_node(g: GroupRef<'_>) -> GroupNode {
    GroupNode {
        id: g.id().uuid().to_string(),
        name: g.name.clone(),
        icon: icon_of(g.icon(), DEFAULT_GROUP_ICON),
        children: g.groups().map(group_node).collect(),
        entries: g.entries().map(|e| entry_summary(&e)).collect(),
    }
}

/// Calls `f` for every entry below `g` in tree order, skipping the group `bin` and its contents.
fn visit_group(g: GroupRef<'_>, bin: Option<GroupId>, f: &mut impl FnMut(&EntryRef<'_>)) {
    if Some(g.id()) == bin {
        return;
    }
    for e in g.entries() {
        f(&e);
    }
    for child in g.groups() {
        visit_group(child, bin, f);
    }
}

fn custom_fields(e: &EntryRef<'_>) -> Vec<CustomField> {
    let mut custom_fields: Vec<CustomField> = e
        .fields
        .iter()
        .filter(|(k, _)| !is_standard(k) && !is_passkey_field(k))
        .map(|(k, v)| CustomField {
            key: k.clone(),
            value: v.get().clone(),
            protected: v.is_protected(),
        })
        .collect();
    custom_fields.sort_by(|a, b| a.key.cmp(&b.key));
    custom_fields
}

fn entry_detail(e: &EntryRef<'_>) -> EntryDetail {
    let mut attachments: Vec<AttachmentInfo> = e
        .attachments_named()
        .map(|(name, a)| AttachmentInfo {
            name: name.to_string(),
            size: a.get().len() as u64,
        })
        .collect();
    attachments.sort_by(|a, b| a.name.cmp(&b.name));

    EntryDetail {
        id: e.id().uuid().to_string(),
        group_id: e.parent().id().uuid().to_string(),
        title: field(e, fields::TITLE),
        username: field(e, fields::USERNAME),
        password: field(e, fields::PASSWORD),
        url: field(e, fields::URL),
        notes: field(e, fields::NOTES),
        custom_fields: custom_fields(e),
        extra_urls: extra_urls(e, &field(e, fields::URL)),
        tags: e.tags.clone(),
        icon: icon_of(e.icon(), DEFAULT_ENTRY_ICON),
        attachments,
        passkey: passkey(|k| e.get(k).map(String::from)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iterations_scale_to_the_target_and_stay_clamped() {
        let ms = std::time::Duration::from_millis;
        let one_s = KDF_TARGET;
        assert_eq!(iterations_for(ms(25), one_s), 40); // the default, 1 s / 25 ms
        assert_eq!(iterations_for(ms(25), ms(1500)), 60); // a longer target
        assert_eq!(iterations_for(ms(25), ms(500)), 20); // a shorter one
        assert_eq!(iterations_for(ms(1), one_s), KDF_MAX_ITERATIONS); // very fast machine
        assert_eq!(iterations_for(ms(500), one_s), KDF_MIN_ITERATIONS); // very slow machine
        assert_eq!(iterations_for(std::time::Duration::ZERO, one_s), KDF_MAX_ITERATIONS);
    }

    #[test]
    fn extra_url_keys_and_their_order() {
        for (key, n) in [
            ("KP2A_URL", Some(0)),
            ("KP2A_URL_0", Some(0)),
            ("KP2A_URL_1", Some(1)),
            ("KP2A_URL_01", Some(1)),
            ("KP2A_URL_10", Some(10)),
            ("KP2A_URL_99999999999", None),
            ("KP2A_URL_", None),
            ("KP2A_URL_a", None),
            ("KP2A_URL_-1", None),
            ("KP2A_URLX", None),
            ("kp2a_url", None),
            ("URL", None),
        ] {
            assert_eq!(extra_url_number(key), n, "{key}");
        }
        let values = |k: &str| format!(" https://{k}.example ");
        let order = |main: &str, keys: &[&str]| {
            let extra = keys.iter().filter_map(|k| Some((extra_url_number(k)?, *k))).collect();
            urls_in_order(main, extra, values)
        };
        assert_eq!(
            order(" https://main.example", &["KP2A_URL_10", "KP2A_URL_2", "KP2A_URL", "KP2A_URL_1", "KP2A_URLX"]),
            ["https://main.example", "https://KP2A_URL.example", "https://KP2A_URL_1.example", "https://KP2A_URL_2.example", "https://KP2A_URL_10.example"]
        );
        assert_eq!(order("", &["KP2A_URL_3", "KP2A_URL_1"]), ["https://KP2A_URL_1.example", "https://KP2A_URL_3.example"]);
        // an exact duplicate of an earlier address is dropped, the first one stays
        assert_eq!(urls_in_order("a", vec![(1, "k1"), (2, "k2")], |_| "a".into()), ["a"]);
        assert!(urls_in_order("  ", vec![(1, "k1")], |_| String::new()).is_empty());
    }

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
                    .last()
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
                custom_fields: None,
                tags: None,
                extra_urls: None,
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

    fn titles(hits: Vec<EntrySummary>) -> Vec<String> {
        hits.into_iter().map(|e| e.title).collect()
    }

    #[test]
    fn search_matches_all_words_case_insensitively_across_fields() {
        let v = open();
        assert_eq!(titles(v.search("MAIL".into())), ["Work Mail"]);
        assert_eq!(titles(v.search("alice mail.example".into())), ["Work Mail"]); // username + URL
        assert_eq!(titles(v.search("ÜNÏCØDÉ".into())), ["Ünïcødé 🔑"]); // title and notes
        assert!(v.search("alice ünï".into()).is_empty()); // words of two different entries
        assert!(v.search("   ".into()).is_empty());
        // passwords are not searched
        assert!(v.search("mail-pass-1".into()).is_empty());
    }

    #[test]
    fn search_finds_tags_and_skips_recycle_bin() {
        let v = open();
        let bank = parse_entry_id(&v.search("Bank Login".into())[0].id).unwrap();
        let visa = parse_group_id(&v.root().children[1].children[0].id).unwrap(); // Banking / Cards
        {
            let mut st = v.lock();
            st.db.entry_mut(bank).unwrap().tags.push("Finance".into());
            st.db.meta.recyclebin_uuid = Some(visa.uuid());
        }
        assert_eq!(titles(v.search("finance".into())), ["Bank Login"]);
        assert!(v.search("Visa".into()).is_empty());
    }

    /// `edit_tracking` + `move_to` stamps `location_changed`, which KeePass merge relies on.
    #[test]
    fn moving_an_entry_updates_location_changed() {
        let v = open();
        let id = v.root().children[1].entries[0].id.clone(); // Banking / Bank Login
        let eid = parse_entry_id(&id).unwrap();
        let loc = |v: &Vault| v.lock().db.entry(eid).unwrap().times.location_changed;
        let before = loc(&v);
        let email = v.root().children[0].id.clone();
        let e = v.entry(id.clone()).unwrap();
        v.save_entry(
            email,
            EntryDraft {
                id: Some(id),
                title: e.title,
                username: e.username,
                password: e.password,
                url: e.url,
                notes: e.notes,
                custom_fields: None,
                tags: None,
                extra_urls: None,
            },
        )
        .unwrap();
        assert!(loc(&v) > before);
    }

    /// A merging save that saw an edit while it ran keeps the live database and the old file
    /// hash, so the next save merges the file (which has the other app's changes) again.
    #[test]
    fn merged_save_with_an_edit_during_it_keeps_the_live_database() {
        let v = open();
        let mut st = v.lock();
        let mut merged = st.db.clone();
        merged.root_mut().add_group().name = "From the file".into();
        let (hash, db) = (st.file_hash, st.db.clone());
        let snapshot = st.generation;
        st.touch();

        st.saved(snapshot, b"written", Some(merged.clone()));
        assert_eq!(st.file_hash, hash);
        assert!(st.dirty);
        assert_eq!(st.db, db);

        let current = st.generation;
        st.saved(current, b"written", Some(merged.clone()));
        assert_eq!(st.file_hash, <[u8; 32]>::from(Sha256::digest(b"written")));
        assert!(!st.dirty);
        assert_eq!(st.db, merged);
    }
}
