# omnissh

omnissh is a cross-platform remote operations client. It takes the
Termius idea, one client for SSH servers, and goes further: servers,
files, Kubernetes clusters, containers, and databases managed from one
system, along with the workflows that tie them together.

**Status: workspace scaffold.** The crate layout, toolchain, lints, and
editor configuration are in place. No product code is implemented yet.

## Requirements

- Rust stable through [rustup](https://rustup.rs). The toolchain in
  `rust-toolchain.toml` installs itself on the first `cargo` command.
- [GNU make](https://www.gnu.org/software/make/) for the `make` targets.
  Optional: every target maps to one plain `cargo` command. On Windows,
  `scoop install make` or `choco install make` if you want them.

## Quickstart

```sh
cargo run -p omnissh-cli   # or: make run
cargo test --workspace     # or: make test
make lint                  # clippy with warnings denied
make help                  # every target
```

## Editor support

The workspace is plain Cargo plus standard toolchain files, so IDEs pick
it up without extra setup:

- **VS Code / VSCodium.** Open the folder and accept the extensions in
  `.vscode/extensions.json`. Build, test, and lint tasks plus a debug
  launch config ship in `.vscode/`.
- **Neovim / LazyVim.** Enable the Rust extra (`LazyExtras` then
  `lang.rust`). rust-analyzer reads `rust-toolchain.toml` and the
  workspace lints from `Cargo.toml` automatically.
- **RustRover / IntelliJ.** Open the folder as a Cargo project. The IDE
  discovers the workspace, toolchain, and run configuration from
  `Cargo.toml`. Nothing needs to be committed under `.idea/`.
- **OpenCode.** Project skills live in `.opencode/skills/`:
  `brainstorming` before design work, `antislop` for prose.

## Layout

```text
crates/
  omnissh-core    domain model and provider contracts
  omnissh-app     config, sessions, and the provider registry
  omnissh-cli     command line front end (binary: omnissh)
docs/
  ARCHITECTURE.md vision, layering rules, decisions
```

Dependency direction is `omnissh-cli → omnissh-app → omnissh-core`.
Read `docs/ARCHITECTURE.md` before adding crates or dependencies.

## Contributing

`make ci` runs the same gates as GitHub Actions: format check, clippy
with warnings denied, tests, and build. `AGENTS.md` lists the
conventions for human and AI contributors.
