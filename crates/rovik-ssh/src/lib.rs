//! SSH integration for Rovik.
//!
//! Owns SSH connection options, host-key verification, authentication, and
//! interactive shell sessions. Front ends call this crate through [`connect`].
//! Shared vocabulary lives in `rovik-core`.

mod client;
mod config;
mod error;
mod known_hosts;
mod session;

pub use error::{Error, Result};

use crate::config::Config;
use crate::session::Session;
use rovik_core::{Capability, Provider};
use std::fmt;
use std::io;
use std::sync::Arc;

/// Provider metadata for the SSH integration.
#[derive(Debug, Clone, Copy, Default)]
pub struct SshProvider;

impl Provider for SshProvider {
    fn id(&self) -> &'static str {
        "ssh"
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::Shell]
    }
}

/// Authentication method forced for an SSH connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    /// Public key or OpenSSH user certificate.
    PublicKey,
    /// Account password.
    Password,
    /// Server-driven keyboard-interactive prompts.
    KeyboardInteractive,
}

/// One prompt sent by an SSH server during keyboard-interactive authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthPrompt {
    /// Prompt text shown to the user.
    pub prompt: String,
    /// Whether the response is echoed back to the terminal.
    pub echo: bool,
}

/// A keyboard-interactive challenge sent by the SSH server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyboardInteractiveChallenge {
    /// Challenge name; empty when the server omits it.
    pub name: String,
    /// Instructions for the challenge; empty when the server omits them.
    pub instructions: String,
    /// Prompts that must be answered in order.
    pub prompts: Vec<AuthPrompt>,
}

/// Answers a keyboard-interactive challenge with one response per prompt.
///
/// The handler runs on a blocking worker thread so it may read from a
/// terminal. Returning a response count that differs from the prompt count
/// fails authentication.
pub type KeyboardInteractiveHandler =
    Arc<dyn Fn(&KeyboardInteractiveChallenge) -> io::Result<Vec<String>> + Send + Sync>;

/// Connection parameters for [`connect`].
#[derive(Clone)]
pub struct ConnectOptions {
    /// Target in `<user>@<host>:<port>` form.
    pub target: String,
    /// Account password for password authentication.
    pub password: Option<String>,
    /// Path to the OpenSSH private key.
    pub key_path: Option<String>,
    /// Path to the OpenSSH user certificate used with `key_path`.
    pub openssh_cert_path: Option<String>,
    /// Authentication method to use; `None` tries public key, password,
    /// then keyboard-interactive when a handler is configured.
    pub authenticate_method: Option<AuthMethod>,
    /// Handler for keyboard-interactive prompts; required to use that method.
    pub keyboard_interactive_handler: Option<KeyboardInteractiveHandler>,
}

impl fmt::Debug for ConnectOptions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConnectOptions")
            .field("target", &self.target)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("key_path", &self.key_path)
            .field("openssh_cert_path", &self.openssh_cert_path)
            .field("authenticate_method", &self.authenticate_method)
            .field(
                "keyboard_interactive_handler",
                &self
                    .keyboard_interactive_handler
                    .as_ref()
                    .map(|_| "<handler>"),
            )
            .finish()
    }
}

/// Connect to an SSH target and run an interactive shell using the provided options.
pub async fn connect(options: ConnectOptions) -> Result<()> {
    let mut omni_conf = Config::from_target(options.target);
    if let Some(password) = options.password {
        omni_conf.set_password(password);
    }
    omni_conf.set_key_path(options.key_path);
    omni_conf.set_openssh_cert_path(options.openssh_cert_path);
    if let Some(method) = options.authenticate_method {
        omni_conf.set_authenticate_method(Some(method.into()));
    }

    let mut session = Session::connect(omni_conf, options.keyboard_interactive_handler).await?;
    let shell_result = session.shell().await;
    let close_result = session.close().await;
    shell_result?;
    close_result?;

    Ok(())
}

impl From<AuthMethod> for russh::MethodKind {
    fn from(method: AuthMethod) -> Self {
        match method {
            AuthMethod::PublicKey => Self::PublicKey,
            AuthMethod::Password => Self::Password,
            AuthMethod::KeyboardInteractive => Self::KeyboardInteractive,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_provider_reports_shell_capability() {
        let provider = SshProvider;

        assert_eq!(provider.id(), "ssh");
        assert_eq!(provider.capabilities(), &[Capability::Shell]);
    }
}
