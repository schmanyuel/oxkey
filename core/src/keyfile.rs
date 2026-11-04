//! Key file generation: KeePass XML key file v2.0, the format KeePassXC and KeePass 2.x write.

use std::{fs, io::Write};

use sha2::{Digest, Sha256};

use crate::error::VaultError;

/// Writes a new key file with 32 random bytes to `path`, owner-only (0600; Windows ACLs inherit from the folder). Refuses to replace an
/// existing file: overwriting a key file locks every database that uses it.
#[uniffi::export]
pub fn generate_keyfile(path: String) -> Result<(), VaultError> {
    let mut key = [0u8; 32];
    getrandom::fill(&mut key).map_err(|e| VaultError::Io {
        message: e.to_string(),
    })?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(keyfile_xml(&key).as_bytes())?;
    file.sync_all()?;
    Ok(())
}

fn keyfile_xml(key: &[u8; 32]) -> String {
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02X}")).collect::<String>();
    let hash = hex(&Sha256::digest(key)[..4]);
    let line = |part: &[u8]| part.chunks(4).map(hex).collect::<Vec<_>>().join(" ");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<KeyFile>\n    <Meta>\n        <Version>2.0</Version>\n    </Meta>\n    <Key>\n        <Data Hash=\"{hash}\">\n            {}\n            {}\n        </Data>\n    </Key>\n</KeyFile>\n",
        line(&key[..16]),
        line(&key[16..]),
    )
}
