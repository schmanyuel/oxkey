//! Plain data crossing the FFI boundary. IDs are KeePass UUIDs, lowercase hyphenated.

/// An entry's or group's icon: one of KeePass' 69 built-in icons or an image stored in the
/// database (fetch the bytes with `Vault::custom_icon`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum EntryIcon {
    Builtin {
        index: u32,
    },
    /// `id` is a lowercase hyphenated UUID.
    Custom {
        id: String,
    },
}

#[derive(Debug, Clone, PartialEq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct EntrySummary {
    pub id: String,
    pub title: String,
    pub username: String,
    pub url: String,
    pub icon: EntryIcon,
    /// The custom fields hold TOTP settings that parse.
    pub has_totp: bool,
    /// The entry holds a passkey (a KeePassXC private key field).
    pub has_passkey: bool,
    /// The entry has an SSH key (`KeeAgent.settings` attachment).
    pub has_ssh_key: bool,
}

/// An entry as a suggestion for the system's AutoFill: where and as whom it logs in. No password.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct CredentialIdentity {
    pub entry_id: String,
    /// Host of the entry's URL, lowercase, without `www.`, with `:port` when not the default.
    pub host: String,
    pub username: String,
}

/// What to ask after a login form on a website was submitted (`Vault::check_login`).
#[derive(Debug, Clone, PartialEq, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum LoginCheck {
    /// No entry for the site has this username: offer "Save login".
    New,
    /// An entry for the site has this username and password: nothing to ask.
    Unchanged { entry_id: String },
    /// Entries for the site with this username and another password, exact host first:
    /// offer "Update password?" (the user picks when there are several).
    Changed { candidates: Vec<EntrySummary> },
    /// No entry for the site, but entries of other sites have exactly this username and password:
    /// offer "Add this URL?" (`Vault::add_login_url`) besides "Save login".
    KnownElsewhere { candidates: Vec<EntrySummary> },
    /// The generated entry's password was submitted and no other entry fits: update it silently.
    Generated { entry_id: String },
    /// The generated entry's password was submitted where entries for this username already exist
    /// (change-password form): offer "Update the existing entry for <host>?".
    ReplacesExisting {
        generated_id: String,
        candidates: Vec<EntrySummary>,
    },
}

/// A login submitted on a website, to save as a new entry (`entry_id: None`) or into an existing
/// one (`Vault::save_login`).
#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct LoginDraft {
    /// The page the form was submitted on.
    pub url: String,
    /// Title of a new entry; `None` or blank: the site (`example.com`, `host:5005`).
    pub title: Option<String>,
    pub username: String,
    pub password: String,
    /// Group of a new entry; `None`: the root group.
    pub group_id: Option<String>,
    pub entry_id: Option<String>,
}

/// The outcome of `Vault::save_login`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum, serde::Serialize, serde::Deserialize)]
pub enum LoginSaved {
    Created {
        entry_id: String,
    },
    Updated {
        entry_id: String,
    },
    /// The entry already had this login; nothing was written.
    Unchanged {
        entry_id: String,
    },
}

#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct GroupNode {
    pub id: String,
    pub name: String,
    pub icon: EntryIcon,
    pub children: Vec<GroupNode>,
    pub entries: Vec<EntrySummary>,
}

#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct CustomField {
    pub key: String,
    pub value: String,
    pub protected: bool,
}

/// A file attached to an entry. The data is fetched separately with `Vault::attachment`.
#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct AttachmentInfo {
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct EntryDetail {
    pub id: String,
    pub group_id: String,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
    pub custom_fields: Vec<CustomField>,
    /// The entry's other addresses (websites and `androidapp://<package>`), from the additional-URL
    /// fields `KP2A_URL`, `KP2A_URL_<n>` in number order. `custom_fields` still lists those fields.
    #[serde(default)]
    pub extra_urls: Vec<String>,
    pub tags: Vec<String>,
    pub icon: EntryIcon,
    /// Sorted by name.
    pub attachments: Vec<AttachmentInfo>,
    /// Stored in `KPEX_PASSKEY_*` fields, which `custom_fields` leaves out.
    pub passkey: Option<Passkey>,
}

/// Serialized database plus the edit generation it contains; pass `generation` to
/// `Vault::mark_saved` once the bytes are persisted.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct VaultBytes {
    pub bytes: Vec<u8>,
    pub generation: u64,
}

/// A passkey in KeePassXC's format. Credential ID and user handle are base64url, as stored.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct Passkey {
    /// The website's domain (WebAuthn relying party ID).
    pub relying_party: String,
    pub username: String,
    pub credential_id: String,
    pub user_handle: String,
    /// PEM, derived from the private key; `None` if it is not a P-256 (ES256) key.
    pub public_key: Option<String>,
    /// PKCS#8 PEM.
    pub private_key: String,
}

/// A passkey that fits a WebAuthn request. No key material.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PasskeyMatch {
    pub entry_id: String,
    pub title: String,
    pub username: String,
    /// base64url, as stored.
    pub credential_id: String,
}

/// The parts of a WebAuthn assertion the entry's passkey produces.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PasskeyAssertion {
    /// base64url, as stored.
    pub credential_id: String,
    /// base64url, as stored; empty if the entry has none.
    pub user_handle: String,
    pub authenticator_data: Vec<u8>,
    /// ES256, ASN.1 DER.
    pub signature: Vec<u8>,
}

/// A passkey Oxkey created for a WebAuthn registration.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PasskeyCreated {
    pub entry_id: String,
    /// base64url
    pub credential_id: String,
    pub authenticator_data: Vec<u8>,
    /// SubjectPublicKeyInfo DER.
    pub public_key: Vec<u8>,
    /// CBOR, attestation format `none`.
    pub attestation_object: Vec<u8>,
}

/// An older version of an entry, from its history.
#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct HistoryVersion {
    /// Position in the history, 0 = oldest. Pass it to `Vault::restore_version`.
    pub index: u32,
    /// When this version was last modified, in Unix seconds; `None` if the file does not say.
    pub modified: Option<i64>,
    pub entry: EntryDetail,
}

/// Input for creating (`id: None`) or editing an entry. Attachments of an existing entry are
/// left untouched.
#[derive(Debug, Clone, uniffi::Record, serde::Serialize, serde::Deserialize)]
pub struct EntryDraft {
    pub id: Option<String>,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
    /// `Some`: the complete list of custom fields, replacing the entry's current ones (names must
    /// be unique, non-empty and not a standard field). `None`: custom fields stay as they are.
    #[uniffi(default = None)]
    pub custom_fields: Option<Vec<CustomField>>,
    /// `Some`: the complete tag list, replacing the entry's current one. Items are split on `,`
    /// and `;`, trimmed, and de-duplicated case-insensitively. `None`: tags stay as they are.
    #[uniffi(default = None)]
    pub tags: Option<Vec<String>>,
    /// `Some`: the complete list of the entry's other addresses, replacing the current one (trimmed,
    /// de-duplicated, empty ones and the main `url` dropped). The additional-URL fields
    /// (`is_extra_url_key`) in `custom_fields` are then ignored and left as they are when the list
    /// equals the current one. `None`: the addresses are whatever `custom_fields` says.
    #[uniffi(default = None)]
    pub extra_urls: Option<Vec<String>>,
}

/// The cipher that encrypts the database file. Twofish can be read but not chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Cipher {
    Aes256,
    ChaCha20,
    Twofish,
}

/// The function that turns the master key into the encryption key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Kdf {
    /// Legacy; `iterations` are AES rounds, `memory_mib` and `parallelism` are 0.
    Aes,
    Argon2d,
    Argon2id,
}

/// How the open database is encrypted (see docs/SECURITY.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct EncryptionSettings {
    pub cipher: Cipher,
    pub kdf: Kdf,
    pub iterations: u64,
    pub memory_mib: u32,
    pub parallelism: u32,
}
