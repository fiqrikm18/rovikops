//! Command line entry point for omnissh.
//!
//! Subcommands land here one protocol at a time. The binary stays a thin
//! shell: parse arguments, call the app layer, render output, set exit
//! codes. Behavior lives in the library crates.

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    omnissh_app::connect(String::from("127.0.0.1:22")).await?;

    Ok(())
}
