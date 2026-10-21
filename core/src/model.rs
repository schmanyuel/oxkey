//! Plain data crossing the FFI boundary. IDs are KeePass UUIDs, lowercase hyphenated.

#[derive(Debug, Clone, uniffi::Record)]
pub struct EntrySummary {
    pub id: String,
    pub title: String,
    pub username: String,
    pub url: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct GroupNode {
    pub id: String,
    pub name: String,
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
    /// Sorted by name.
    pub attachments: Vec<AttachmentInfo>,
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
}
