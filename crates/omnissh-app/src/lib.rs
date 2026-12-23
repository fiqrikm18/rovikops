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

/// Connect to an SSH target.
///
/// `target` is in `<user>@<host>:<port>` form. `password` is optional so
/// callers can authenticate with a key or certificate instead.
pub async fn connect(target: String, password: Option<String>) -> Result<()> {
    let mut omni_conf = Config::from_target(target);
    if let Some(password) = password {
        omni_conf.set_password(password);
    }

    Session::connect(omni_conf).await?;

    Ok(())
}
