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
}

/// Result type for inventory operations.
pub type Result<T> = std::result::Result<T, Error>;
