//! Command line entry point for Rovik.
//!
//! Subcommands land here one integration at a time. The binary stays a thin
//! shell: parse arguments, call integration crates, render output, set exit
//! codes. Behavior lives in the library crates.

mod cli;
mod prompt;

use crate::cli::Cli;
use crate::prompt::{
    host_key_confirmation_handler, keyboard_interactive_handler, passphrase_prompt, password_prompt,
};
use clap::Parser;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let target = cli.resolve_target()?;

    if cli.debug() {
        eprintln!("connecting to {target}");
    }

    let password = cli.password().map(str::to_owned);
    let options = rovik_ssh::ConnectOptions {
        target,
        password: password.clone(),
        key_path: cli.key_path().map(str::to_owned),
        openssh_cert_path: cli.openssh_cert_path().map(str::to_owned),
        authenticate_method: cli.auth_method().map(Into::into),
        password_prompt: Some(password_prompt()),
        passphrase_prompt: Some(passphrase_prompt()),
        keyboard_interactive_handler: Some(keyboard_interactive_handler(password)),
        host_key_confirmation_handler: Some(host_key_confirmation_handler()),
    };

    rovik_ssh::connect(options).await?;

    Ok(())
}
