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

/// connect create new connection for omni ssh client
pub async fn connect(target: String) -> Result<()> {
    let omni_conf = Config::from_target(target);
    Session::connect(omni_conf).await?;

    Ok(())
}
