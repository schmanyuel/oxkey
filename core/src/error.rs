/// Errors crossing the FFI boundary. Messages never contain secrets.
#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum VaultError {
    #[error("wrong password or key file")]
    WrongCredentials,
    #[error("not a valid KDBX file: {message}")]
    InvalidFile { message: String },
    #[error("I/O error: {message}")]
    Io { message: String },
    #[error("no such entry or group: {id}")]
    NotFound { id: String },
    #[error("the file changed on disk since it was opened")]
    ChangedOnDisk,
    #[error("invalid operation: {message}")]
    InvalidOperation { message: String },
}

impl From<std::io::Error> for VaultError {
    fn from(e: std::io::Error) -> Self {
        VaultError::Io {
            message: e.to_string(),
        }
    }
}
