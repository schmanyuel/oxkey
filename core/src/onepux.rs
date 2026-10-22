//! 1Password 1PUX export (a zip archive holding `export.data`, JSON).

use crate::{error::VaultError, import::CsvTable};

pub(crate) fn read(archive: &[u8]) -> Result<CsvTable, VaultError> {
    // stub until the parser lands: only checks that the archive is readable
    crate::zip::read_member(archive, "export.data")?;
    Err(VaultError::InvalidOperation {
        message: "The file is not a 1Password export (.1pux).".into(),
    })
}
