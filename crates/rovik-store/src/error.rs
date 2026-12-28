//! Errors produced by inventory operations and local persistence.

/// Errors from project and connection inventory operations.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A local inventory file could not be read or written.
    #[error("inventory I/O failed: {0}")]
    Io(#[from] std::io::Error),
    /// A local inventory file was not valid JSON or did not match the schema.
    #[error("inventory file is invalid: {0}")]
    Parse(#[from] serde_json::Error),
    /// A name, target, or authentication profile failed validation.
    #[error("{0}")]
    Validation(String),
    /// No project with the requested id exists.
    #[error("project not found: {0}")]
    ProjectNotFound(u64),
    /// No saved connection with the requested id exists.
    #[error("connection not found: {0}")]
    ConnectionNotFound(u64),
    /// Authenticated decryption failed: the key is wrong or the file was
    /// tampered with.
    #[error("inventory authentication failed: incorrect key or corrupted data")]
    Authentication,
    /// A cryptographic operation failed: random generation, key derivation,
    /// or envelope encoding.
    #[error("inventory crypto failed: {0}")]
    Crypto(String),
    /// The OS keychain could not be reached or its key entry is missing.
    #[error("keychain unavailable: {0}")]
    Keychain(String),
}

/// Result type for inventory operations.
pub type Result<T> = std::result::Result<T, Error>;
