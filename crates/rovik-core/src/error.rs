//! Shared error type and result alias.

/// Errors from Rovik domain operations.
///
/// Integration crates map protocol failures into [`Error::Remote`] so callers
/// keep a transport-agnostic error type. Failures that callers must match by
/// category belong in the integration crate's own error type, wrapped around
/// this one.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A remote operation failed.
    #[error("{context}: {source}")]
    Remote {
        /// The operation that failed, for example "connect".
        context: String,
        /// The original protocol error, kept so the full chain survives
        /// into logs and user-facing output.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
}

impl Error {
    /// Wrap a protocol error with the operation that failed.
    pub fn remote<C, S>(context: C, source: S) -> Self
    where
        C: Into<String>,
        S: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        Self::Remote {
            context: context.into(),
            source: source.into(),
        }
    }
}

/// The result type for Rovik domain operations.
pub type Result<T> = std::result::Result<T, Error>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::ErrorKind;

    #[test]
    fn remote_error_keeps_context_and_source() {
        let source = std::io::Error::new(ErrorKind::ConnectionRefused, "connection refused");
        let err = Error::remote("connect", source);

        assert_eq!(err.to_string(), "connect: connection refused");
        assert!(std::error::Error::source(&err).is_some());
    }
}
