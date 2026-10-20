//! Weakbox core: KDBX open/browse/edit/save, exposed to native UIs via UniFFI.

mod error;
mod model;
mod save;
mod vault;

pub use error::VaultError;
pub use model::{CustomField, EntryDetail, EntryDraft, EntrySummary, GroupNode};
pub use vault::Vault;

uniffi::setup_scaffolding!();
