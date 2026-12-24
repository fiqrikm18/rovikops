# Non-interactive SSH commands and session limits

Date: 2026-12-24
Status: approved

## Intent

Run a command over an authenticated SSH session, capture its output and exit
status, and give callers control over connection timeouts, keepalives, and
reconnection without letting the library silently replay work.

## Goals

- Add `SshSession::execute(&self, command: &str)` returning captured stdout,
  captured stderr, and the remote exit status.
- Add a one-shot `rovik_ssh::execute(options, command)` convenience that
  connects, runs one command, and closes, mirroring `rovik_ssh::connect`.
- Expose connect and authentication timeouts plus keepalive settings on
  `ConnectOptions`.
- Add explicit `SshSession::reconnect(&mut self)`, with no automatic reconnect
  or command retry.
- Add a CLI command mode that writes remote stdout and stderr to the matching
  local streams and exits with the remote status.
- Report command execution through provider capabilities.

## Non-goals

- Sending stdin to a remote command, streaming output while it runs, or
  attaching a PTY to a command.
- Per-command timeouts, command cancellation, or exposing exit signal details.
- Automatic reconnect or retrying a command after a disconnect.
- Typed authentication, key-loading, and timeout error variants. Milestone 5
  adds those and the embedded-server end-to-end tests.
- SSH config parsing and target parsing changes. Those land in milestone 4.
- New dependencies.

## Approaches

Chosen: buffer each stream in `CommandOutput` and return `exit_status` as
`Option<u32>`. This fits non-interactive callers that need the complete
result, and leaves streaming for the GUI or a later streaming API. The exit
status is optional because the SSH protocol lets a server close a channel
without sending one.

Rejected: expose a raw `Channel` or stream callbacks now. That pushes channel
lifecycle, stderr routing, and completion handling onto every caller before
any consumer needs streaming. Rejected: treat a nonzero remote exit status as
a library error. A command exiting nonzero is a normal result, and the CLI
needs the number to set its own exit code.

Chosen: explicit reconnect through `reconnect(&mut self)`, and no retry inside
`execute` or `open_shell`. After an ambiguous disconnect the client cannot know
whether a command ran, so replaying it can duplicate side effects. The session
keeps the lowered connection settings and prompts needed to build a fresh
connection when the caller asks for one.

Rejected: automatic reconnect on the next operation. It can repeat commands,
re-run authentication prompts at surprising times, and hide a dead connection.
Rejected: require callers to rebuild `ConnectOptions` themselves. That works
for one-shot use but loses the session settings the caller already supplied.

Chosen: connect and auth timeouts measure wall-clock time for their whole
phase, including time spent inside confirmation and credential prompts. That
is simple to reason about and to test. Callers with slow interactive prompts
set a larger timeout or disable the timer. Rejected: pause timeout clocks
around callbacks. It makes timeout behavior depend on which callback is
running and adds timer machinery for a case the CLI defaults already cover.

## Design

### Command execution

`rovik-ssh` exports:

```rust
pub struct CommandOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub exit_status: Option<u32>,
}

impl SshSession {
    pub async fn execute(&self, command: &str) -> Result<CommandOutput>;
}
```

`execute` opens a session channel without a PTY, sends an `exec` request with
`want_reply` set, and immediately sends channel EOF because stdin is not
supported. The command string goes to the server verbatim. The client does no
quoting, parsing, or shell selection.

The receive loop collects:

- `ChannelMsg::Data` into `stdout`.
- `ChannelMsg::ExtendedData` with extended-data type 1 into `stderr`. Other
  extended-data types are ignored.
- The last `ChannelMsg::ExitStatus` as `exit_status`.
- `ChannelMsg::Success` as the accepted request reply.
- `ChannelMsg::Close` as normal completion, returning the collected output.
- `ChannelMsg::Failure` as a rejected exec request, returned as an error.

`Eof` keeps the loop running until `Close` so a trailing exit status is not
lost. Reaching the end of the channel without a `Close` message, for example
because the transport dropped, returns an error instead of a truncated result.
An exit signal or a server that closes without sending exit status leaves
`exit_status` as `None`. A nonzero status is returned normally, not as an error.

Output is buffered in memory without a size limit. That is acceptable for the
command mode this milestone adds, and callers handling large output need a
future streaming API.

`rovik_ssh::execute(options, command)` connects through `SshSession::connect`,
runs `execute`, and attempts `close` even when execution fails. It returns the
execution error first, matching the existing `connect` wrapper.

### Timeouts and keepalives

`ConnectOptions` gains four fields:

- `connect_timeout: Option<Duration>` bounds DNS resolution, TCP connect, and
  the SSH handshake, including host-key confirmation. `None` disables it.
- `auth_timeout: Option<Duration>` bounds the authentication phase, including
  credential prompts and local key loading. `None` disables it.
- `keepalive_interval: Option<Duration>` sets how long the connection waits
  without server data before sending a keepalive. `None` disables keepalives.
- `keepalive_max: usize` sets how many keepalives may go unanswered before
  russh closes the connection. Zero disables the cutoff.

Expiring a timeout returns an error wrapping an `io::ErrorKind::TimedOut`
source with context `connect` or `authenticate`. No session is returned. The
handle is dropped and its transport closes. A timeout that fires during a
blocking prompt cancels the wait but cannot stop the already-running prompt
thread. Milestone 5 replaces these wrapped errors with typed timeout errors.

Keepalive values are copied into `russh::client::Config` when each connection
is opened. A missed-keepalive disconnect ends the session. The next operation
returns an error and does not reconnect.

### Reconnect and retained state

`SshSession` retains the lowered private config, prompt callbacks, timeout
settings, and keepalive settings after `connect` succeeds. This includes a
configured password for the lifetime of the session, which is the cost of
reconnecting without asking the caller to rebuild options. A password typed
through a prompt is not cached, so reconnect prompts again. Key paths, agent
discovery, and host-key confirmation rules run again with the same settings.

`pub async fn reconnect(&mut self) -> Result<()>` opens and authenticates a new
connection with the retained settings. On success it swaps the handle and
best-effort disconnects the old connection. On failure the old handle stays in
place, though it may already be dead. Taking `&mut self` means active
`execute` or `open_shell` borrows cannot overlap a reconnect.

`execute` and `open_shell` never reconnect or retry automatically. Callers
decide when to call `reconnect` or build a new session.

### CLI and provider

`rovik-cli` adds `-C`/`--command <COMMAND>`. With it, the CLI calls
`rovik_ssh::execute`, writes `stdout` and `stderr` as raw bytes to the matching
local streams, and exits with the low eight bits of the remote status. A
missing exit status is an error with exit code 1. Without `--command`, shell
mode is unchanged.

The CLI also exposes `--connect-timeout <SECONDS>` (default 30),
`--auth-timeout <SECONDS>` (default 120), `--keepalive-interval <SECONDS>`
(default 30), and `--keepalive-max <COUNT>` (default 3). A zero timeout or
keepalive interval disables that timer, and zero `keepalive-max` disables the
cutoff. The library leaves each field as `Option` or `usize` with no hidden
default.

`rovik-core` gains `Capability::Command`, and `SshProvider` reports
`[Capability::Shell, Capability::Command]`.

## Tests

- Option lowering carries both timeouts, keepalive values, and existing config
  fields into the session settings and russh client config.
- A stalled TCP listener trips a short `connect_timeout` and fails promptly,
  while `None` is covered by the existing timeout helper contract.
- Command message handling separates stdout from stderr type 1, records an
  optional exit status, rejects a server failure reply, and rejects an
  unexpected channel end without close.
- Reconnect construction uses the retained settings. Network reconnect
  behavior is covered by the embedded-server tests in milestone 5.
- CLI parsing covers `--command`, timeout defaults and overrides, and zero as
  disabled. Exit-code conversion maps reported statuses and rejects a missing
  status.
- Existing SSH, prompt, host-key, core, and CLI tests keep passing.
