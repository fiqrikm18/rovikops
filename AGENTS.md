# Contributing to Rovik

## State of the repository

`rovik-ssh` provides SSH authentication and an interactive remote shell
through `rovik-cli`. Shared errors and provider metadata live in
`rovik-core`. Read `docs/ARCHITECTURE.md` before adding crates,
dependencies, or protocols.

## Commands

| Task | Command |
| --- | --- |
| Build | `cargo build --workspace` |
| Test | `cargo test --workspace` |
| Lint | `cargo clippy --workspace --all-targets -- -D warnings` |
| Format | `cargo fmt --all` |

The `make` targets wrap these. `make help` lists them.

## Rules

- Layering: front ends (`rovik-cli`, `rovik-gui`) → integration crates
  (`rovik-ssh`, future `rovik-sftp`, `rovik-docker`, `rovik-kubernetes`)
  → `rovik-core`. Lower layers never depend on higher ones.
- Each new integration gets its own crate. Shared domain types and
  contracts belong in `rovik-core`.
- `unsafe_code` is denied and `missing_docs` warns on every public item.
- Clippy warnings fail CI. Fix the code instead of silencing the lint,
  unless the lint is genuinely wrong and the reason is written down.
- Add a dependency only when a feature needs it, and say why in the
  commit message.
- No new crate without a recorded reason in `docs/ARCHITECTURE.md`.
- Editor lint settings live in two files that must agree:
  `rust-analyzer.toml` and `.vscode/settings.json`. Change both or
  neither.
- Code comments explain why, not what. Skip comments that restate the
  code. Doc comments on public items state the contract: what the item
  guarantees, what it does not, and what it costs to call it.

## Skills

Project skills live in `.opencode/skills/`:

- `brainstorming`: run before design or feature work. It forces intent
  questions before code.
- `antislop`: applies to prose such as README, docs, and commit
  messages. No filler, no hedging, no template sentences.
