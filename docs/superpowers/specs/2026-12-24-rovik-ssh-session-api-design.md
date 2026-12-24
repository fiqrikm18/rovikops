# Reusable SSH session API

Date: 2026-12-24
Status: approved

## Intent

Separate opening an authenticated SSH connection from running an interactive
shell so future SFTP and command execution reuse one connection instead of
repeating authentication and host-key verification.

## Goals

- Expose `SshSession::connect(options)`, `open_shell()`, and `close()` in
  `rovik-ssh`.
- Keep `rovik_ssh::connect(options)` as the one-shot connect, shell, close
  convenience used by `rovik-cli`.
- Keep the existing terminal shell behavior unchanged.

## Non-goals

- `execute()` command support. It lands in the next milestone.
- A channel-level shell event API for the GUI.
- Timeouts, keepalives, reconnect, SSH config parsing, new error variants, or
  CLI changes.

## Approaches

Chosen: make `SshSession` the public authenticated connection handle and keep
the terminal loop inside `open_shell()`. It is the smallest change that gives
future integrations a reusable handle and preserves current shell behavior.

Rejected: expose a channel-level `Shell` now. That moves raw mode, crossterm,
and stdin handling into `rovik-cli`, which is a larger refactor with no GUI to
consume it yet. Rejected: let a future `rovik-sftp` connect on its own. That
would duplicate authentication and host-key rules.

## Design

`rovik-ssh` exports `SshSession`, which owns the authenticated russh handle:

- `pub async fn connect(options: ConnectOptions) -> Result<Self>` resolves
  `ConnectOptions` into the internal config and prompts, connects, verifies the
  host key, and authenticates. Consuming `ConnectOptions` lets it move
  credentials instead of cloning them.
- `pub async fn open_shell(&self) -> Result<()>` opens a session channel with a
  PTY and runs the current interactive terminal shell until the remote shell
  closes.
- `pub async fn close(&self) -> Result<()>` disconnects the session.

The methods take `&self` because the russh handle allows shared access, leaving
room for concurrent channels such as SFTP.

`rovik_ssh::connect(options)` lowers to:

1. `SshSession::connect(options)`
2. `open_shell()`
3. `close()`, still attempting disconnect if `open_shell()` fails

Module layout stays the same: `session.rs` replaces the private `Session` with
`SshSession`, and `lib.rs` re-exports it. `Config`, `Prompts`, and prompt
lowering stay private. `ConnectOptions` docs point to both entry points.

## Tests

- Existing SSH, host-key, prompt, and CLI tests keep passing.
- Add a unit test for option lowering that checks target, password, key path,
  certificate path, and auth method reach the internal config.
- Add a test that `ConnectOptions` lowering moves prompt callbacks into the
  session prompts.
