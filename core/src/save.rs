use std::{fs, io::Write, path::Path};

use sha2::{Digest, Sha256};

use crate::error::VaultError;

pub(crate) fn file_sha256(path: &Path) -> Result<[u8; 32], VaultError> {
    Ok(Sha256::digest(fs::read(path)?).into())
}

/// Replaces `path` with `bytes` so that readers see either the old or the new file, never a
/// partial one: temp file in the same directory, fsync, rename. Keeps the original permissions;
/// a file that does not exist yet is created owner-only (0600).
/// On any error the original file is untouched and the temp file is removed.
pub(crate) fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), VaultError> {
    // resolve symlinks so the rename replaces the real file, not the link
    let (path, perms) = match fs::canonicalize(path) {
        Ok(p) => {
            let perms = fs::metadata(&p)?.permissions();
            (p, Some(perms))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (path.to_path_buf(), None),
        Err(e) => return Err(e.into()),
    };
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };

    // NamedTempFile is created 0600
    let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
    tmp.write_all(bytes)?;
    if let Some(perms) = perms {
        tmp.as_file().set_permissions(perms)?;
    }
    tmp.as_file().sync_all()?;
    // Windows refuses to replace a file another process holds open (virus scanner, sync client);
    // those locks are short, so retry for about a second before giving up.
    let mut tries = 0;
    loop {
        match tmp.persist(&path) {
            Ok(_) => break,
            Err(e)
                if cfg!(windows)
                    && tries < 10
                    && e.error.kind() == std::io::ErrorKind::PermissionDenied =>
            {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(100));
                tmp = e.file;
            }
            Err(e) => return Err(e.error.into()),
        }
    }
    // best effort: make the rename itself durable
    if let Ok(d) = fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}
