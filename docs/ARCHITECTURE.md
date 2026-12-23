# Architecture

## Product vision

omnissh is a cross-platform remote operations application. It takes the
Termius idea, one client for SSH servers, and refuses to stop there.
The target user manages servers, files, Kubernetes clusters, containers,
and databases, plus the operational workflows that connect them, from a
single system.

In scope:

- Remote servers over SSH, including interactive shells
- File transfer to and from those servers
- Kubernetes clusters: contexts, pods, logs, and exec
- Containers on a local or remote Docker daemon
- Databases reached through the servers or networks that host them
- Saved workflows: repeated operation sequences a user runs often

Out of scope for now:

- A hosted service, sync backend, or team accounts. omnissh is a
  local-first client: inventory and secrets stay on the user's machine.
- A working GUI. The command line is the first front end; `omnissh-gui`
  is a placeholder until the core is proven.
- Platform-specific behavior. Every platform omnissh targets is a
  first-class citizen.

## Workspace layout

| Crate | Kind | Responsibility |
| --- | --- | --- |
| `omnissh-core` | lib | Domain model and provider contracts. No I/O. |
| `omnissh-app` | lib | Config, session lifecycle, provider registry. Calls core. |
| `omnissh-cli` | bin (`omnissh`) | Argument parsing and output. Calls app only. |
| `omnissh-gui` | bin (`omnissh-gui`) | Placeholder for the GUI front end. Calls app only. |

Dependency direction is fixed: front ends (`omnissh-cli`, `omnissh-gui`)
→ `omnissh-app` → `omnissh-core`. A dependency that points the wrong way is a design
smell. Stop and re-record the decision here instead of working around
it. The first edge, `omnissh-app → omnissh-core`, landed with the
shared error type. Each edge lands with the first code that uses it,
so no dependency ever sits idle.

## Planned modules

Modules are listed in the crate docs and land in this order:

- `omnissh-core::error` landed first because every later module returns
  it. Next: `inventory`, then `provider`.
- `omnissh-app::config`, then `registry`, then `session`.
- `omnissh-cli` subcommands follow the first provider that works end
  to end.

## Tooling and quality gates

- `rust-toolchain.toml` pins stable with rustfmt and clippy. Every
  IDE and CI runner picks the same toolchain up from it.
- Workspace lints deny `unsafe_code`, warn on missing docs, and deny
  `clippy::dbg_macro`. CI denies every clippy warning.
- Editor lint invocation is shared too. `rust-analyzer.toml` points
  every rust-analyzer editor at clippy, and `.vscode/settings.json`
  mirrors the same value because VS Code pre-fills defaults that would
  override the shared file.
- `make ci` runs the same gates locally: fmt check, clippy, tests,
  build.
- CI runs on ubuntu, macOS, and Windows because cross-platform in the
  vision is a testable claim, not a slogan.

## Decisions

| Date | Decision | Why |
| --- | --- | --- |
| 2026-12-17 | Three crates instead of one | The vision spans several protocols. Early boundaries keep adapters out of the domain model. Splitting later is cheap, and so is merging, but starting with one crate means the first feature lands with no structure. |
| 2026-12-17 | CLI binary first, no TUI or GUI crate yet | Fastest path to exercising the core, and it avoids committing to a UI framework before the domain is proven. |
| 2026-12-17 | No dependencies, internal or external, until code uses them | Keeps the lockfile reviewable, avoids betting on crates before the problem shape is known, and cargo's `unused_dependencies` lint flags any dep no code uses. |
| 2026-12-17 | Edition 2024, MSRV 1.85 | Edition 2024 is the stable baseline as of early 2025. MSRV matches it. |
| 2026-12-17 | Binary named `omnissh`, package stays `omnissh-cli` | Users type `omnissh`. The package suffix keeps room for a future TUI or GUI package. |
| 2026-12-18 | One transport-agnostic error type in core; protocol errors wrap into `Error::Remote` with context and source | Core must not depend on russh or any protocol. App and cli boundaries return the typed error so callers match on domain categories; anyhow stays out of libraries until a binary needs it. |
| 2026-12-18 | SSH host-key verification fails closed against `~/.ssh/known_hosts` in `omnissh-app::known_hosts` | Plain keys, `@cert-authority` host certificates, and `@revoked` entries are matched by host pattern (wildcards, negation, hashed hostnames). Trust failures are core error variants, so callers can tell unknown, changed, revoked, and bad-certificate keys apart without parsing russh errors. |
| 2026-12-20 | Add the `omnissh-gui` binary crate as a placeholder | Reserves the GUI front-end package alongside `omnissh-cli` so both front ends build on `omnissh-app` without another workspace restructure later. |
| 2026-12-23 | Interactive shell uses russh session channels with crossterm for local terminal raw mode, key events, and resizing | russh already provides channel, PTY, and shell messages; crossterm handles console specifics on Windows and Unix without unsafe code in first-party crates. |

## Open questions

- License. Nothing is published yet, so this is not urgent, but it must
  be settled before the first release. MIT or Apache-2.0 is the Rust
  norm for libraries; this is an application, so the answer may differ.
- First provider to implement. SSH is the obvious start given the name,
  but confirm before building on that assumption.
- Config format and secret storage. TOML is the Rust default. Secrets
  need a decision between OS keyring and an encrypted file.
- Repository host. GitHub Actions is assumed in CI for now.
