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
}
