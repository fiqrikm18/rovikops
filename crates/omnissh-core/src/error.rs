//! The crate-wide error type and result alias.

/// Errors from omnissh domain operations.
///
/// Variants stay transport-agnostic. Protocol crates map their own error
/// types into [`Error::Remote`] so callers match on domain categories
/// without depending on any single protocol. Host-key trust failures are
/// first-class variants so callers can tell an unknown host from a
/// changed, revoked, or badly certified key without parsing protocol
/// errors.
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

    /// The server presented a key that is not recorded for this host.
    #[error("unknown host key for {host}:{port}")]
    UnknownHostKey {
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

/// The result type for omnissh domain operations.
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
