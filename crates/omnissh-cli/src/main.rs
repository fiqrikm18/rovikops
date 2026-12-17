//! Command line entry point for omnissh.
//!
//! Subcommands land here one protocol at a time. The binary stays a thin
//! shell: parse arguments, call the app layer, render output, set exit
//! codes. Behavior lives in the library crates.

fn main() {
    println!(
        "omnissh {} scaffold; no commands implemented yet",
        env!("CARGO_PKG_VERSION")
    );
}
