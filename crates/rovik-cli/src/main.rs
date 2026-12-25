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
use std::io::{self, Write};
use std::process::ExitCode;

#[tokio::main]
async fn main() -> anyhow::Result<ExitCode> {
    let cli = Cli::parse();
    let target = cli.resolve_target()?;
    let ssh_config = rovik_ssh::SshConfig::load_default()?;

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
        connect_timeout: cli.connect_timeout(),
        auth_timeout: cli.auth_timeout(),
        keepalive_interval: cli.keepalive_interval(),
        keepalive_max: cli.keepalive_max(),
        ssh_config: Some(ssh_config),
        password_prompt: Some(password_prompt()),
        passphrase_prompt: Some(passphrase_prompt()),
        keyboard_interactive_handler: Some(keyboard_interactive_handler(password)),
        jump_keyboard_interactive_handler: Some(keyboard_interactive_handler(None)),
        host_key_confirmation_handler: Some(host_key_confirmation_handler()),
        known_hosts_path: None,
    };

    if let Some(command) = cli.command() {
        let output = rovik_ssh::execute(options, command).await?;
        write_command_output(&output)?;
        return Ok(ExitCode::from(command_exit_code(output.exit_status)?));
    }

    rovik_ssh::connect(options).await?;

    Ok(ExitCode::SUCCESS)
}

fn write_command_output(output: &rovik_ssh::CommandOutput) -> anyhow::Result<()> {
    let mut stdout = io::stdout().lock();
    stdout.write_all(&output.stdout)?;
    stdout.flush()?;
    let mut stderr = io::stderr().lock();
    stderr.write_all(&output.stderr)?;
    stderr.flush()?;
    Ok(())
}

fn command_exit_code(exit_status: Option<u32>) -> anyhow::Result<u8> {
    let status = exit_status
        .ok_or_else(|| anyhow::anyhow!("remote command did not report an exit status"))?;
    Ok((status & 0xff) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_exit_code_maps_low_eight_bits() {
        assert_eq!(command_exit_code(Some(0)).expect("zero status"), 0);
        assert_eq!(command_exit_code(Some(1)).expect("one status"), 1);
        assert_eq!(command_exit_code(Some(255)).expect("255 status"), 255);
        assert_eq!(command_exit_code(Some(256)).expect("wrapped status"), 0);
        assert_eq!(command_exit_code(Some(300)).expect("masked status"), 44);
    }

    #[test]
    fn command_exit_code_rejects_missing_status() {
        let error = command_exit_code(None).expect_err("missing status must fail");

        assert!(error.to_string().contains("did not report an exit status"));
    }
}
