//! SSH integration error type.

use rovik_core::Error as CoreError;
use std::path::{Path, PathBuf};

/// Errors from SSH operations.
///
/// Remote transport and protocol failures wrap [`rovik_core::Error`]. Host-key
/// trust failures stay typed here so SSH callers can tell an unknown host from
/// a changed, revoked, or badly certified key without parsing protocol errors.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A remote operation failed.
    #[error(transparent)]
    Core(#[from] CoreError),

    /// The server presented a key that is not recorded for this host.
    #[error("unknown host key for {host}:{port}")]
    UnknownHostKey {
        /// Host name or address the client connected to.
        host: String,
        /// TCP port the client connected to.
        port: u16,
    },

    /// The user declined to trust a server key missing from `known_hosts`.
    #[error("host key for {host}:{port} was not accepted")]
    HostKeyRejected {
        /// Host name or address the client connected to.
        host: String,
        /// TCP port the client connected to.
        port: u16,
    },

    /// The server presented a different key than the one recorded for this host.
    #[error("host key for {host}:{port} changed since it was recorded (known_hosts line {line})")]
    HostKeyChanged {
        /// Host name or address the client connected to.
        host: String,
        /// TCP port the client connected to.
        port: u16,
        /// One-based line in the known_hosts file holding the recorded key.
        line: usize,
    },

    /// The server presented a key marked as revoked for this host.
    #[error("host key for {host}:{port} is revoked (known_hosts line {line})")]
    HostKeyRevoked {
        /// Host name or address the client connected to.
        host: String,
        /// TCP port the client connected to.
        port: u16,
        /// One-based line in the known_hosts file holding the revocation.
        line: usize,
    },

    /// The server presented a host certificate that failed verification.
    #[error("host certificate for {host}:{port} rejected: {reason}")]
    HostCertificateRejected {
        /// Host name or address the client connected to.
        host: String,
        /// TCP port the client connected to.
        port: u16,
        /// Why the certificate was rejected.
        reason: String,
    },

    /// A target string was not valid SSH destination syntax.
    #[error("invalid target {target:?}: {reason}")]
    InvalidTarget {
        /// The original target string.
        target: String,
        /// Why parsing failed.
        reason: String,
    },

    /// An SSH config file could not be read or parsed.
    #[error("{}", format_invalid_config(.path, .line, .message))]
    InvalidConfig {
        /// Path to the config file.
        path: PathBuf,
        /// One-based line number when the failure is tied to a line.
        line: Option<usize>,
        /// What went wrong.
        message: String,
    },
}

fn format_invalid_config(path: &Path, line: &Option<usize>, message: &str) -> String {
    match line {
        Some(line) => format!("invalid SSH config {}:{line}: {message}", path.display()),
        None => format!("invalid SSH config {}: {message}", path.display()),
    }
}

impl Error {
    /// Wrap a protocol error with the operation that failed.
    pub fn remote<C, S>(context: C, source: S) -> Self
    where
        C: Into<String>,
        S: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        Self::Core(CoreError::remote(context, source))
    }
}

/// The result type for SSH operations.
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
