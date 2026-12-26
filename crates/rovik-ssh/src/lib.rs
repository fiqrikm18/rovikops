//! SSH integration for Rovik.
//!
//! Owns SSH connection options, SSH config and target resolution, host-key
//! verification, authentication, ProxyJump chains, interactive shell
//! sessions, and non-interactive command execution. Front ends call this
//! crate through [`connect`], [`execute`], [`SshSession`], or [`SshConfig`].
//! Shared vocabulary lives in `rovik-core`.

mod auth;
mod client;
mod config;
mod error;
mod known_hosts;
mod session;
mod ssh_config;
mod target;

#[cfg(test)]
mod test_server;

pub use error::{Error, Result, TimeoutPhase};
pub use session::{CommandOutput, ShellChannel, ShellEvent, SshSession};
pub use ssh_config::SshConfig;

use rovik_core::{Capability, Provider};
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

/// Provider metadata for the SSH integration.
#[derive(Debug, Clone, Copy, Default)]
pub struct SshProvider;

impl Provider for SshProvider {
    fn id(&self) -> &'static str {
        "ssh"
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::Shell, Capability::Command]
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

/// Asks for an account password.
///
/// Receives the SSH user and host. The prompt runs on a blocking worker
/// thread; returning an error aborts authentication.
pub type PasswordPrompt = Arc<dyn Fn(&str, &str) -> io::Result<String> + Send + Sync>;

/// Asks for the passphrase protecting an encrypted private key.
///
/// Receives the key file path. The prompt runs on a blocking worker thread;
/// returning an error aborts authentication.
pub type PassphrasePrompt = Arc<dyn Fn(&Path) -> io::Result<String> + Send + Sync>;

/// Details of a server key that is not recorded in `known_hosts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownHostKey {
    /// Host name or address the client connected to.
    pub host: String,
    /// TCP port the client connected to.
    pub port: u16,
    /// SSH key algorithm name, such as `ssh-ed25519`.
    pub algorithm: String,
    /// OpenSSH SHA256 fingerprint in `SHA256:<base64>` form.
    pub fingerprint: String,
}

/// Decides whether to trust a server key missing from `known_hosts`.
///
/// Returning `Ok(true)` appends the key to `known_hosts` and continues. Any
/// other result rejects the connection. The handler runs on a blocking worker
/// thread.
pub type HostKeyConfirmationHandler =
    Arc<dyn Fn(&UnknownHostKey) -> io::Result<bool> + Send + Sync>;

#[derive(Clone)]
pub(crate) struct Prompts {
    pub password: Option<PasswordPrompt>,
    pub passphrase: Option<PassphrasePrompt>,
    pub keyboard_interactive: Option<KeyboardInteractiveHandler>,
    pub host_key_confirmation: Option<HostKeyConfirmationHandler>,
}

/// Connection parameters for [`connect`] and [`SshSession::connect`].
#[derive(Clone)]
pub struct ConnectOptions {
    /// Target in `[user@]host[:port]` form. IPv6 literals with a port must be
    /// bracketed. An empty target connects to `root@127.0.0.1:22` without
    /// consulting the SSH config.
    pub target: String,
    /// Account password for password authentication; prompt when absent.
    pub password: Option<String>,
    /// Path to the OpenSSH private key. When set, public-key authentication
    /// tries only this key and ignores ssh-agent and configured
    /// `IdentityFile` entries. When `None`, ssh-agent identities are tried
    /// followed by configured `IdentityFile` entries, or default identities
    /// under `~/.ssh` (`id_ed25519`, `id_ecdsa`, `id_rsa`) when no
    /// `IdentityFile` is configured.
    pub key_path: Option<String>,
    /// Path to the OpenSSH user certificate used with `key_path`.
    pub openssh_cert_path: Option<String>,
    /// Authentication method to use; `None` tries public key, password,
    /// then keyboard-interactive when a handler is configured.
    pub authenticate_method: Option<AuthMethod>,
    /// Maximum time for DNS resolution, TCP connect, and the SSH handshake,
    /// including host-key confirmation. `None` disables the timeout.
    pub connect_timeout: Option<Duration>,
    /// Maximum time for the authentication phase, including credential
    /// prompts and local key loading. `None` disables the timeout.
    pub auth_timeout: Option<Duration>,
    /// How long to wait without server data before sending a keepalive.
    /// `None` disables keepalives.
    pub keepalive_interval: Option<Duration>,
    /// Number of unanswered keepalives before closing the connection. Zero
    /// disables the cutoff.
    pub keepalive_max: usize,
    /// Parsed SSH config snapshot used to resolve the target and jump hosts.
    /// `None` disables config lookup.
    pub ssh_config: Option<SshConfig>,
    /// Prompt for an account password when `password` is not set.
    pub password_prompt: Option<PasswordPrompt>,
    /// Prompt for the passphrase protecting an encrypted private key.
    pub passphrase_prompt: Option<PassphrasePrompt>,
    /// Handler for keyboard-interactive prompts on the final target; required
    /// to use that method there. It is never used for jump hosts.
    pub keyboard_interactive_handler: Option<KeyboardInteractiveHandler>,
    /// Handler for keyboard-interactive prompts on jump hosts; without it,
    /// keyboard-interactive authentication is unavailable on jumps. Jump
    /// hosts never use `keyboard_interactive_handler`.
    pub jump_keyboard_interactive_handler: Option<KeyboardInteractiveHandler>,
    /// Confirmation for a plain host key missing from `known_hosts`. Without
    /// one, unknown hosts stay rejected with [`Error::UnknownHostKey`].
    pub host_key_confirmation_handler: Option<HostKeyConfirmationHandler>,
    /// Path to the `known_hosts` file used for host-key verification and
    /// approved-key appends. `None` uses `~/.ssh/known_hosts`.
    pub known_hosts_path: Option<PathBuf>,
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
            .field("connect_timeout", &self.connect_timeout)
            .field("auth_timeout", &self.auth_timeout)
            .field("keepalive_interval", &self.keepalive_interval)
            .field("keepalive_max", &self.keepalive_max)
            .field("ssh_config", &self.ssh_config.as_ref().map(|_| "<config>"))
            .field(
                "password_prompt",
                &self.password_prompt.as_ref().map(|_| "<handler>"),
            )
            .field(
                "passphrase_prompt",
                &self.passphrase_prompt.as_ref().map(|_| "<handler>"),
            )
            .field(
                "keyboard_interactive_handler",
                &self
                    .keyboard_interactive_handler
                    .as_ref()
                    .map(|_| "<handler>"),
            )
            .field(
                "jump_keyboard_interactive_handler",
                &self
                    .jump_keyboard_interactive_handler
                    .as_ref()
                    .map(|_| "<handler>"),
            )
            .field(
                "host_key_confirmation_handler",
                &self
                    .host_key_confirmation_handler
                    .as_ref()
                    .map(|_| "<handler>"),
            )
            .field("known_hosts_path", &self.known_hosts_path)
            .finish()
    }
}

/// Connect to an SSH target and run an interactive shell using the provided options.
pub async fn connect(options: ConnectOptions) -> Result<()> {
    let session = SshSession::connect(options).await?;
    let shell_result = session.open_shell().await;
    let close_result = session.close().await;
    shell_result?;
    close_result?;

    Ok(())
}

/// Connect to an SSH target, run one command, and close the connection.
///
/// Returns the captured output and remote exit status. A nonzero remote status
/// is returned in [`CommandOutput::exit_status`], not as an error.
pub async fn execute(options: ConnectOptions, command: &str) -> Result<CommandOutput> {
    let session = SshSession::connect(options).await?;
    let command_result = session.execute(command).await;
    let close_result = session.close().await;
    let output = command_result?;
    close_result?;

    Ok(output)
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

impl std::fmt::Display for AuthMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthMethod::PublicKey => f.write_str("publickey"),
            AuthMethod::Password => f.write_str("password"),
            AuthMethod::KeyboardInteractive => f.write_str("keyboard-interactive"),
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
        assert_eq!(
            provider.capabilities(),
            &[Capability::Shell, Capability::Command]
        );
    }

    #[test]
    fn connect_options_debug_redacts_secrets_and_handlers() {
        let options = ConnectOptions {
            target: String::from("alice@example.com:22"),
            password: Some(String::from("secret-password")),
            key_path: Some(String::from("id_ed25519")),
            openssh_cert_path: None,
            authenticate_method: Some(AuthMethod::Password),
            connect_timeout: Some(Duration::from_secs(30)),
            auth_timeout: Some(Duration::from_secs(120)),
            keepalive_interval: Some(Duration::from_secs(30)),
            keepalive_max: 3,
            ssh_config: Some(SshConfig::default()),
            password_prompt: Some(Arc::new(|_, _| Ok(String::from("secret")))),
            passphrase_prompt: Some(Arc::new(|_| Ok(String::from("secret")))),
            keyboard_interactive_handler: Some(Arc::new(|_| Ok(Vec::new()))),
            jump_keyboard_interactive_handler: Some(Arc::new(|_| Ok(Vec::new()))),
            host_key_confirmation_handler: Some(Arc::new(|_| Ok(false))),
            known_hosts_path: Some(PathBuf::from("isolated/known_hosts")),
        };

        let debug = format!("{options:?}");

        assert!(debug.contains("<redacted>"));
        assert!(debug.contains("<handler>"));
        assert!(debug.contains("isolated/known_hosts"));
        assert!(!debug.contains("secret-password"));
    }

    #[test]
    fn auth_method_display_and_method_kind_mapping_are_stable() {
        let cases = [
            (
                AuthMethod::PublicKey,
                "publickey",
                russh::MethodKind::PublicKey,
            ),
            (
                AuthMethod::Password,
                "password",
                russh::MethodKind::Password,
            ),
            (
                AuthMethod::KeyboardInteractive,
                "keyboard-interactive",
                russh::MethodKind::KeyboardInteractive,
            ),
        ];

        for (method, name, kind) in cases {
            assert_eq!(method.to_string(), name);
            assert_eq!(russh::MethodKind::from(method), kind);
        }
    }
}
