//! Application services that connect the core domain model to clients.
//!
//! The app layer owns session lifecycle, configuration, and the registry
//! that maps a host or cluster to the provider able to reach it. Clients
//! call this layer and nothing below it, which keeps protocol details out
//! of the command line, TUI, and GUI front ends.
//!
//! Modules planned here:
//!
//! - `config`: loading and validating user configuration
//! - `registry`: provider lookup by target kind
//! - `session`: connect, reconnect, and teardown for a remote target

mod client;
mod config;
mod known_hosts;
mod session;

use crate::config::Config;
use crate::session::Session;
use omnissh_core::Result;

/// Authentication method forced for an SSH connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMethod {
    /// Public key or OpenSSH user certificate.
    PublicKey,
    /// Account password.
    Password,
}

/// Connection parameters for [`connect`].
#[derive(Debug, Clone)]
pub struct ConnectOptions {
    /// Target in `<user>@<host>:<port>` form.
    pub target: String,
    /// Account password for password authentication.
    pub password: Option<String>,
    /// Path to the OpenSSH private key.
    pub key_path: Option<String>,
    /// Path to the OpenSSH user certificate used with `key_path`.
    pub openssh_cert_path: Option<String>,
    /// Authentication method to use; `None` tries public key then password.
    pub authenticate_method: Option<AuthMethod>,
}

/// Connect to an SSH target using the provided options.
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

    Session::connect(omni_conf).await?;

    Ok(())
}

impl From<AuthMethod> for russh::MethodKind {
    fn from(method: AuthMethod) -> Self {
        match method {
            AuthMethod::PublicKey => Self::PublicKey,
            AuthMethod::Password => Self::Password,
        }
    }
}
