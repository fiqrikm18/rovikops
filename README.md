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
- Windows: Visual Studio Build Tools with the "Desktop development with
  C++" workload. `aws-lc-sys`, pulled in by russh, compiles C code and
  needs NASM on x86-64. The project sets `AWS_LC_SYS_PREBUILT_NASM` in
  `.cargo/config.toml`, so builds fall back to prebuilt NASM objects
  when NASM is absent. Install it with `winget install NASM.NASM` if
  you prefer source-built assembly; it takes precedence when present.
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

### Same lint rules in every editor

Lint rules live in `[workspace.lints]` in `Cargo.toml`, which cargo
applies to every toolchain and editor. On top of that, two settings
keep the invocation identical:

- `rust-analyzer.toml` sets `check.command = "clippy"` for every editor
  that runs rust-analyzer (VS Code, Neovim, Zed, Helix, Emacs), so
  diagnostics on save include clippy lints, not just `cargo check` ones.
- `.vscode/settings.json` repeats the same value because the VS Code
  extension pre-fills defaults that would otherwise override the shared
  file. Keep the two in sync.

`make lint` and CI deny all clippy warnings, so the final gate is the
same no matter which editor produced the code.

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
