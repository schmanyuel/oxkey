use std::{fs, io::Write, path::Path};

use sha2::{Digest, Sha256};

use crate::error::VaultError;

pub(crate) fn file_sha256(path: &Path) -> Result<[u8; 32], VaultError> {
    Ok(Sha256::digest(fs::read(path)?).into())
}

/// Replaces `path` with `bytes` so that readers see either the old or the new file, never a
/// partial one: temp file in the same directory, fsync, rename. Keeps the original permissions.
/// On any error the original file is untouched and the temp file is removed.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    // resolve symlinks so the rename replaces the real file, not the link
    let path = fs::canonicalize(path)?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let perms = fs::metadata(&path)?.permissions();

    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    tmp.as_file().set_permissions(perms)?;
    tmp.as_file().sync_all()?;
    tmp.persist(&path).map_err(|e| e.error)?;
    // best effort: make the rename itself durable
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}
