//! Command line entry point for omnissh.
//!
//! Subcommands land here one protocol at a time. The binary stays a thin
//! shell: parse arguments, call the app layer, render output, set exit
//! codes. Behavior lives in the library crates.

mod cli;

use crate::cli::Cli;
use clap::Parser;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let target = cli.resolve_target()?;

    if cli.debug() {
        eprintln!("connecting to {target}");
    }

    omnissh_app::connect(target, cli.password().map(str::to_owned)).await?;

    Ok(())
}
