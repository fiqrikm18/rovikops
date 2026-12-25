//! SSH integration error type.

use rovik_core::Error as CoreError;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::AuthMethod;

/// Phase of an SSH connection that a configured timeout applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeoutPhase {
    /// DNS resolution, TCP or jump-channel setup, SSH handshake, and
    /// host-key verification.
    Connect,
    /// The authentication phase, including prompts and local key loading.
    Authenticate,
}

impl std::fmt::Display for TimeoutPhase {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TimeoutPhase::Connect => f.write_str("connect"),
            TimeoutPhase::Authenticate => f.write_str("authenticate"),
        }
    }
}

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

    /// The server rejected every authentication method Rovik attempted.
    #[error(
        "{}",
        format_authentication_failed(.user, .host, .port, .tried, .remaining)
    )]
    AuthenticationFailed {
        /// The authenticated SSH user.
        user: String,
        /// Host name or address the client connected to.
        host: String,
        /// TCP port the client connected to.
        port: u16,
        /// Authentication methods Rovik attempted, in order.
        tried: Vec<AuthMethod>,
        /// Server-advertised methods Rovik supports, in server order.
        remaining: Vec<AuthMethod>,
    },

    /// Local options or handlers cannot perform the selected authentication.
    #[error("{reason}")]
    AuthenticationUnavailable {
        /// Why authentication cannot proceed locally.
        reason: String,
    },

    /// A private key or OpenSSH certificate could not be read, decoded, or
    /// validated.
    #[error("key load failed for {path}: {source}")]
    KeyLoadFailed {
        /// Path to the key or certificate file.
        path: PathBuf,
        /// Underlying key read, decode, or validation error.
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    /// A configured connect or authentication timeout expired.
    #[error("{phase} timeout for {host}:{port} after {timeout:?}")]
    Timeout {
        /// Which phase the timeout applies to.
        phase: TimeoutPhase,
        /// Host name or address the client connected to.
        host: String,
        /// TCP port the client connected to.
        port: u16,
        /// The configured limit that expired.
        timeout: Duration,
    },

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

fn format_authentication_failed(
    user: &str,
    host: &str,
    port: &u16,
    tried: &[AuthMethod],
    remaining: &[AuthMethod],
) -> String {
    format!(
        "authentication failed for {user}@{host}:{port}; tried {}; server allows {}",
        format_methods(tried),
        format_methods(remaining)
    )
}

fn format_methods(methods: &[AuthMethod]) -> String {
    if methods.is_empty() {
        return String::from("none");
    }
    methods
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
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

    #[test]
    fn authentication_failed_lists_methods_in_human_readable_form() {
        let error = Error::AuthenticationFailed {
            user: String::from("deploy"),
            host: String::from("10.0.0.5"),
            port: 2222,
            tried: vec![AuthMethod::PublicKey, AuthMethod::Password],
            remaining: vec![AuthMethod::KeyboardInteractive],
        };

        assert_eq!(
            error.to_string(),
            "authentication failed for deploy@10.0.0.5:2222; tried publickey, password; server allows keyboard-interactive"
        );
    }

    #[test]
    fn authentication_failed_uses_none_for_empty_method_sets() {
        let error = Error::AuthenticationFailed {
            user: String::from("alice"),
            host: String::from("example.com"),
            port: 22,
            tried: Vec::new(),
            remaining: Vec::new(),
        };

        assert_eq!(
            error.to_string(),
            "authentication failed for alice@example.com:22; tried none; server allows none"
        );
    }

    #[test]
    fn authentication_unavailable_displays_only_its_reason() {
        let error = Error::AuthenticationUnavailable {
            reason: String::from("password is required for password auth"),
        };

        assert_eq!(error.to_string(), "password is required for password auth");
    }

    #[test]
    fn key_load_failed_display_includes_path_and_source() {
        let error = Error::KeyLoadFailed {
            path: PathBuf::from("keys/id_ed25519"),
            source: Box::new(std::io::Error::new(ErrorKind::NotFound, "key file missing")),
        };

        assert_eq!(
            error.to_string(),
            "key load failed for keys/id_ed25519: key file missing"
        );
        assert!(std::error::Error::source(&error).is_some());
    }

    #[test]
    fn timeout_displays_phase_hop_and_limit_without_source() {
        let error = Error::Timeout {
            phase: TimeoutPhase::Authenticate,
            host: String::from("example.com"),
            port: 2222,
            timeout: Duration::from_millis(150),
        };

        assert_eq!(
            error.to_string(),
            "authenticate timeout for example.com:2222 after 150ms"
        );
        assert!(std::error::Error::source(&error).is_none());
    }

    #[test]
    fn timeout_phase_displays_its_phase_name() {
        assert_eq!(TimeoutPhase::Connect.to_string(), "connect");
        assert_eq!(TimeoutPhase::Authenticate.to_string(), "authenticate");
    }
}
