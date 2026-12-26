# Rovik

Rovik is a cross-platform remote operations client. One app manages SSH
servers, files, Kubernetes clusters, containers, and databases, along with
the workflows that tie them together.

Status: SSH authentication and an interactive remote shell work through
`rovik-cli` and the `rovik-gui` terminal workspace. SFTP, Docker,
Kubernetes, and other integrations will land as separate crates.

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
cargo run -p rovik-cli              # or: make run
cargo run -p rovik-gui              # GUI terminal workspace
cargo run -p rovik-gui -- myhost    # GUI opens myhost from SSH config
cargo test --workspace              # or: make test
make lint                           # clippy with warnings denied
make help                           # every target
```

The GUI lists literal hosts from your SSH config, opens multiple terminal
tabs, prompts for passwords, passphrases, unknown host keys, and
keyboard-interactive challenges, and lets you customize themes, terminal
colors, font size, line height, scrollback, and cursor style from a
settings panel. Settings persist between runs.

## Editor support

The workspace is plain Cargo plus standard toolchain files, so IDEs pick
it up without extra setup:

- **VS Code / VSCodium / Trae.** Open the folder and accept the extensions in
  `.vscode/extensions.json`. Build, test, and lint tasks ship in
  `.vscode/tasks.json`. `.vscode/launch.json` holds launch configurations
  for both binaries: `Debug rovik-cli (rovik)` and `Debug rovik-gui`.
  Pick one in the Run and Debug drop-down. CodeLLDB builds that binary
  through Cargo before launching it.
- **Neovim / LazyVim.** Enable the Rust extra (`LazyExtras` then
  `lang.rust`). rust-analyzer reads `rust-toolchain.toml` and the
  workspace lints from `Cargo.toml` automatically. rustaceanvim lists both
  Cargo binaries as runnables (`:RustLsp runnables`); no project run file
  is needed.
- **Zed.** `.zed/debug.json` defines CodeLLDB configurations for both
  binaries, and `.zed/tasks.json` defines `cargo run` tasks. Pick either
  from Zed's debug or task modal.
- **RustRover / IntelliJ.** Open the folder as a Cargo project. The IDE
  discovers the workspace and toolchain from `Cargo.toml`, and shared Cargo
  run configurations for both binaries live in `.idea/runConfigurations/`.
  Select `Run rovik-cli` or `Run rovik-gui` in the run configuration
  list. Other `.idea/` state stays local and ignored.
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
  rovik-core    shared errors, provider contract, and capabilities
  rovik-ssh     SSH integration: config, host keys, auth, and shell
  rovik-cli     command line front end (binary: rovik)
  rovik-gui     GUI terminal workspace (binary: rovik-gui)
docs/
  ARCHITECTURE.md vision, layering rules, decisions
```

Dependency direction is `front ends → integration crates → rovik-core`.
Each integration gets its own crate. Adding SFTP, Docker, or Kubernetes
means adding `rovik-sftp`, `rovik-docker`, or `rovik-kubernetes` next to
`rovik-ssh`. Read `docs/ARCHITECTURE.md` before adding crates or
dependencies.

## Contributing

`make ci` runs the same gates as GitHub Actions: format check, clippy
with warnings denied, tests, and build. `AGENTS.md` lists the
conventions for human and AI contributors.
