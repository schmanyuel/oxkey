//! Plain data crossing the FFI boundary. IDs are KeePass UUIDs, lowercase hyphenated.

/// An entry's or group's icon: one of KeePass' 69 built-in icons or an image stored in the
/// database (fetch the bytes with `Vault::custom_icon`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum EntryIcon {
    Builtin {
        index: u32,
    },
    /// `id` is a lowercase hyphenated UUID.
    Custom {
        id: String,
    },
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EntrySummary {
    pub id: String,
    pub title: String,
    pub username: String,
    pub url: String,
    pub icon: EntryIcon,
    /// The custom fields hold TOTP settings that parse.
    pub has_totp: bool,
}

/// An entry as a suggestion for the system's AutoFill: where and as whom it logs in. No password.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CredentialIdentity {
    pub entry_id: String,
    /// Host of the entry's URL, lowercase, without `www.`, with `:port` when not the default.
    pub host: String,
    pub username: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct GroupNode {
    pub id: String,
    pub name: String,
    pub icon: EntryIcon,
    pub children: Vec<GroupNode>,
    pub entries: Vec<EntrySummary>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CustomField {
    pub key: String,
    pub value: String,
    pub protected: bool,
}

/// A file attached to an entry. The data is fetched separately with `Vault::attachment`.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AttachmentInfo {
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct EntryDetail {
    pub id: String,
    pub group_id: String,
    pub title: String,
    pub username: String,
    pub password: String,
    pub url: String,
    pub notes: String,
    pub custom_fields: Vec<CustomField>,
    pub tags: Vec<String>,
    pub icon: EntryIcon,
    /// Sorted by name.
    pub attachments: Vec<AttachmentInfo>,
    /// Stored in `KPEX_PASSKEY_*` fields, which `custom_fields` leaves out.
    pub passkey: Option<Passkey>,
}

/// A passkey in KeePassXC's format. Credential ID and user handle are base64url, as stored.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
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

/// An older version of an entry, from its history.
#[derive(Debug, Clone, uniffi::Record)]
pub struct HistoryVersion {
    /// Position in the history, 0 = oldest. Pass it to `Vault::restore_version`.
    pub index: u32,
    /// When this version was last modified, in Unix seconds; `None` if the file does not say.
    pub modified: Option<i64>,
    pub entry: EntryDetail,
}

/// Input for creating (`id: None`) or editing an entry. Attachments of an existing entry are
/// left untouched.
#[derive(Debug, Clone, uniffi::Record)]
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
}
