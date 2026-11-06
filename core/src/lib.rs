//! Oxkey core: KDBX open/browse/edit/save, exposed to native UIs via UniFFI.

mod audit;
mod autofill;
mod bitwarden;
mod error;
mod generator;
mod import;
mod keepass_xml;
mod keyfile;
mod merge;
mod model;
mod onepux;
mod passkey;
mod psono;
mod save;
mod ssh;
mod totp;
mod vault;
mod zip;

pub use audit::{breach_count, AuditReport, BreachProbe, ReusedGroup};
pub use error::VaultError;
pub use generator::{generate_passphrase, generate_password, GeneratedPassword, PasswordOptions};
pub use import::{
    read_csv, read_import, read_import_data, read_import_file, CsvTable, ImportField, ImportResult,
};
pub use keyfile::generate_keyfile;
pub use model::{
    AttachmentInfo, Cipher, CredentialIdentity, CustomField, EncryptionSettings, EntryDetail, EntryDraft, EntryIcon,
    EntrySummary, GroupNode, HistoryVersion, Kdf, LoginCheck, LoginDraft, LoginSaved, Passkey,
    PasskeyAssertion, PasskeyCreated, PasskeyMatch, VaultBytes,
};
pub use ssh::{SshAgentReply, SshKeyInfo};
pub use totp::{is_totp_field, set_totp, totp, TotpCode};
pub use vault::{measure_iterations, Vault};

/// The agent's answer when it refuses a request, e.g. the user declined a confirmation.
#[uniffi::export]
pub fn ssh_agent_failure() -> Vec<u8> {
    ssh::failure()
}

uniffi::setup_scaffolding!();
