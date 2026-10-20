//! Weakbox core: KDBX open/browse/edit/save, exposed to native UIs via UniFFI.

mod error;
mod model;
mod vault;

pub use error::VaultError;
pub use model::{CustomField, EntryDetail, EntrySummary, GroupNode};
pub use vault::Vault;

uniffi::setup_scaffolding!();
