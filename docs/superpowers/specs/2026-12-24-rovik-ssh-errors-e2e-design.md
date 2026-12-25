# Typed SSH errors and embedded-server tests

Date: 2026-12-24
Status: approved

## Intent

Give callers stable error categories for authentication, key loading, and
configured timeouts, and prove the SSH client against a real SSH server in
automated tests without touching the user's real SSH files or needing a
terminal.

## Goals

- Add typed `rovik_ssh::Error` variants for server authentication rejection,
  local authentication setup failures, key/certificate loading and
  validation, and expired connect/authentication timeouts.
- Keep key-loading root causes reachable through the error source chain.
- Add `ConnectOptions::known_hosts_path` so callers and tests can choose the
  `known_hosts` file instead of always using `~/.ssh/known_hosts`.
- Extract the shell protocol loop from terminal setup so tests can drive the
  real channel handling with in-memory local events and writers.
- Build an embedded `russh` server test harness for authentication, commands,
  interactive shell behavior, reconnects, timeouts, key-load failures,
  host-key approval, and ProxyJump through `direct-tcpip`.
- Add no dependencies. `russh` already includes the server API and `tempfile`
  is already a dev-dependency.

## Non-goals

- Changing auth method order, credential precedence, timeout phase
  boundaries, keepalive behavior, reconnect behavior, or ProxyJump behavior.
- Automatic reconnect, command retries, streaming command output, PTY
  commands, or a public shell-channel event API.
- Typed errors for CLI failures, terminal raw-mode errors, prompt callback
  I/O errors, ssh-agent protocol errors, SSH transport/protocol errors,
  `known_hosts` file I/O, remote command failures, or host-key failures that
  already have typed variants.
- A CLI flag or SSH config directive for `known_hosts`.

## Approaches

Chosen: typed error variants, a public `known_hosts_path` option on
`ConnectOptions`, an internal shell protocol loop, and a shared test-only
embedded-server harness. This keeps tests on the shipping connection path,
lets them isolate all filesystem inputs in temporary directories, and avoids
adding a public shell API before a consumer needs one.

Rejected: test-only `cfg(test)` overrides for `known_hosts` and shell setup.
That leaves tests exercising test-only configuration paths and provides no
useful option to callers. Mutating `HOME` is not viable because tests run in
parallel and environment mutation is unsafe in edition 2024.

Rejected: exposing a public shell-channel or shell-event API now. It would be
useful for a future GUI but expands this milestone's public surface and still
needs the internal loop split for the terminal adapter.

## Design

### Public errors

`rovik-ssh::Error` gains these variants. `TimeoutPhase` is exported from the
crate root alongside `Error` and `Result`.

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeoutPhase {
    /// DNS resolution, TCP or jump-channel setup, SSH handshake, and
    /// host-key verification.
    Connect,
    /// The authentication phase, including prompts and local key loading.
    Authenticate,
}

pub enum Error {
    // Existing variants stay unchanged.

    /// The server rejected every authentication method Rovik attempted.
    AuthenticationFailed {
        user: String,
        host: String,
        port: u16,
        tried: Vec<AuthMethod>,
        remaining: Vec<AuthMethod>,
    },

    /// Local options or handlers cannot perform the selected authentication.
    AuthenticationUnavailable {
        reason: String,
    },

    /// A private key or OpenSSH certificate could not be read, decoded, or
    /// validated.
    KeyLoadFailed {
        path: PathBuf,
        source: Box<dyn std::error::Error + Send + Sync>,
    },

    /// A configured connect or authentication timeout expired.
    Timeout {
        phase: TimeoutPhase,
        host: String,
        port: u16,
        timeout: Duration,
    },
}
```

`AuthMethod` (already public in the crate root) gains a `Display` impl
rendering `publickey`, `password`, and `keyboard-interactive` — my call,
needed so `AuthenticationFailed` can list methods in its message.
`TimeoutPhase` displays as `connect` and `authenticate`.

`AuthenticationFailed` names the resolved hop: `config.host()` and
`config.port()`, plus `config.user()`. `tried` records Rovik's attempted
methods. `remaining` contains the server-advertised methods Rovik supports,
in server order; unsupported methods such as `none`, `hostbased`, or GSSAPI
are omitted. Its message lists both sets and uses `none` for an empty set,
for example:

```text
authentication failed for deploy@10.0.0.5:2222; tried publickey, password; server allows keyboard-interactive
```

`AuthenticationUnavailable` displays as just its `reason`. It replaces the
current `auth_config_error` wrapping for local setup failures:

- an auth method has no usable credential or handler;
- password is required but neither configured nor promptable;
- keyboard-interactive is selected without a handler;
- `openssh_cert_path` is set without `key_path`;
- keyboard-interactive returned the wrong number of responses;
- public-key authentication is attempted with no usable credential.

`KeyLoadFailed` displays as `key load failed for {path}: {source}`.

`Timeout` displays as `{phase} timeout for {host}:{port} after {timeout}`.

`KeyLoadFailed` has one boxed source so the variant does not expose russh's
key error type in the public API. Private key read/decrypt/decode errors and
OpenSSH certificate read/decode errors put the path and the underlying key
error there. A certificate that is not a user certificate or does not match
the private key uses the certificate path and an `InvalidData` error source
with the existing validation message. Its display includes the path and
source.

`Timeout` is returned only when a configured `connect_timeout` or
`auth_timeout` expires. It includes the phase, the resolved hop's host and
port, and the configured limit. It has no nested source because Rovik's timer
created the failure. The existing timeout helper takes the phase and hop
identity and returns this variant.

Mapping rules:

- Server rejection that ends authentication uses `AuthenticationFailed`.
  Protocol or transport errors raised by russh remain `Error::Core`.
- Prompt callback I/O errors remain `Error::Core` with their current
  contexts. An ssh-agent protocol error with no successful or rejected key
  attempt remains `Error::Core`.
- Failed local key/certificate reads and validation use
  `KeyLoadFailed`.
- Host-key, target, and config failures keep their existing variants.
- Timeout during a prompt returns `Timeout` while the blocking prompt thread
  may finish later, matching current behavior; no session is returned.

### Known-hosts path

`ConnectOptions` gains:

```rust
pub known_hosts_path: Option<PathBuf>,
```

`None` uses `~/.ssh/known_hosts`. `Some(path)` uses that path as written for
both verification and approved-key appends on every target and jump hop.
Lowering options resolves the default once, before any network I/O, and stores
the path in retained session settings so reconnect uses the same file.
`SSHClient::new` takes the resolved path and no longer resolves the home
directory itself. Missing-default home errors keep the current `Core` remote
context. `Debug` output includes the path, which is not secret.

`rovik-cli` passes `None`; no CLI flag changes. Tests pass a temporary file so
they never read or write the real home directory.

### Timeouts

`run_with_timeout` takes `TimeoutPhase`, host, and port in addition to the
optional duration. A `None` timeout returns the future's result unchanged.
When the timer expires it returns:

```rust
Error::Timeout {
    phase,
    host: host.to_owned(),
    port,
    timeout,
}
```

`connect_hop` passes `TimeoutPhase::Connect` for direct connect or jump
`direct-tcpip` channel setup plus the SSH handshake and host-key check, and
`TimeoutPhase::Authenticate` for the authentication phase. Both use the
current hop's resolved host and port. Inner future errors pass through
unchanged. Existing tests that downcast a timeout to `io::ErrorKind::TimedOut`
switch to matching the typed variant.

### Shell protocol loop

Keep terminal ownership in `open_shell` and split the channel work into two
private helpers in `session.rs`:

```rust
impl SshSession {
    async fn open_shell_channel(
        &self,
        term: &str,
        cols: u16,
        rows: u16,
    ) -> Result<Channel<client::Msg>>;
}

async fn run_shell_loop<O, E>(
    channel: &mut Channel<client::Msg>,
    local_events: &mut mpsc::UnboundedReceiver<LocalEvent>,
    stdout: &mut O,
    stderr: &mut E,
) -> Result<()>
where
    O: AsyncWrite + Unpin,
    E: AsyncWrite + Unpin;
```

`open_shell_channel` opens a session channel, sends the same PTY request
(`want_reply = false`, given term and dimensions, zero pixels and no modes),
and sends the shell request with a reply expected. It keeps the current
contexts (`open shell channel`, `request pty`, `request shell`).

`run_shell_loop` owns the existing select loop and message handling: local
input becomes channel data, resize becomes a window change, channel data is
written and flushed to stdout, extended data is written and flushed to stderr,
failure reports a rejected shell request, close or channel end finishes
successfully, and local input errors or an ended input channel fail. Behavior
is unchanged.

`open_shell` still handles Windows ANSI initialization, raw mode with its
guard, terminal size and `TERM`, opening the channel, and spawning the
terminal input thread. It then calls `run_shell_loop` with stdout and stderr.
Tests call the two private helpers with an in-memory event channel and
recording writers, so no terminal or raw mode is involved.

### Embedded server harness

Add a test-only `test_server` module in `rovik-ssh` (compiled under
`#[cfg(test)]`) shared by the crate's tests. It uses `russh::server` directly.

Each harness server:

- binds `127.0.0.1:0`, accepts multiple connections for reconnect tests, and
  generates a fresh Ed25519 host key;
- exposes its port and host key so tests can write the matching known-hosts
  entry;
- runs a per-connection handler with configurable accepted public key,
  password, and keyboard-interactive answer, plus optional delay during auth
  for timeout tests;
- records connection ids and auth attempts (method, user, accepted/rejected)
  and exposes an async wait for expected observations with a timeout, so
  tests do not depend on sleeps except where a delay is the behavior under
  test;
- accepts session channels and records PTY requests (term, columns, rows),
  shell requests, exec commands, window changes, and input data;
- can accept or reject shell requests, echo shell input, and on a configured
  exit input send configured stdout, stderr type 1, EOF, and close;
- accepts exec requests with configured stdout, stderr type 1, exit status,
  EOF, and close (or a failure reply), so command behavior covers normal
  output, nonzero status, missing status, and rejected exec;
- implements `channel_open_direct_tcpip` by opening a TCP connection to the
  requested host and port, accepting the channel, and copying bytes both ways
  until either side closes; connection failure rejects the channel with
  `ConnectFailed`.

The harness state uses short synchronous mutex critical sections with no guard
held across an await, plus notification for observers. Accept loops and test
connection tasks stop with the test runtime; the server handle aborts its
accept loop on drop.

Tests create temporary keys, configs, and `known_hosts` files per test. They
never modify environment variables or touch `~/.ssh`. No new dependency is
needed.

## Tests

- Error unit tests cover `AuthenticationFailed` display and method mapping,
  `AuthenticationUnavailable` mapping for local auth setup failures,
  `KeyLoadFailed` with missing/encrypted/wrong-passphrase keys and certificate
  validation while preserving path and source, and `Timeout` fields and
  display. Existing timeout helper tests use the typed variant.
- Embedded connect test verifies a trusted host key from a temporary
  `known_hosts`, explicit key auth, session connect, and close. A host-key
  confirmation test verifies unknown-host rejection without a handler and
  approval appending only to the configured temporary `known_hosts`.
- Auth order test starts with public key, password, and keyboard-interactive
  available while the server rejects public key and password and accepts the
  keyboard-interactive response. The recorded server attempts are
  `publickey`, `password`, `keyboard-interactive`.
- Explicit auth-method test forces password with a wrong password and checks
  `AuthenticationFailed` fields and that no later method was attempted.
- Key-load test connects with a missing or corrupt explicit key and checks
  `KeyLoadFailed` carries that path and a source.
- Timeout tests cover a stalled TCP listener tripping `connect_timeout` with
  `TimeoutPhase::Connect`, and a server delaying authentication tripping
  `auth_timeout` with `TimeoutPhase::Authenticate`; both return promptly with
  the hop's host, port, and configured limit.
- Command test uses the embedded server through `SshSession::execute` to check
  stdout, stderr type 1, nonzero exit status, and missing status behavior.
- Reconnect test runs a command, calls `reconnect`, runs another, and checks
  the server authenticated two connections.
- Shell test drives `open_shell_channel` and `run_shell_loop` with in-memory
  input events and recording writers. It checks the server saw the PTY
  term/size and shell request, input was forwarded and echoed to stdout,
  extended data reached stderr, a resize reached the server, and server close
  ended the loop successfully. Rejected shell requests surface an error.
- ProxyJump test uses a jump server and a target server with temporary config
  aliases, distinct temporary keys, and both known-hosts entries. Target
  command execution succeeds through the jump, the jump records
  `direct-tcpip` to the target, and both hops authenticate.
- Per-hop auth test requires distinct keyboard-interactive answers on jump
  and target. Separate target and jump handlers succeed, while a missing or
  wrong jump handler returns `AuthenticationFailed` naming the jump host and
  port and leaves the target unauthenticated, proving target credentials and
  handlers do not leak to the jump.
- Existing SSH, config, target, host-key, prompt, core, and CLI tests keep
  passing.

## Open items for the builder

Both items below are explicitly left to the builder and are settled here as
my calls:

- Exact helper signatures and internal test module layout: the shell
  helpers stay private in `session.rs`, the server harness stays under
  `#[cfg(test)]` in a `test_server` module, and tests share isolated
  temporary files plus `tokio::sync::Notify`-based async observations.
- Test organization: each behavior listed in Tests is its own test
  function, so failures isolate cleanly.

`russh::keys::Error` is `Send + Sync` (all variants have `Send + Sync`
fields), so it can be boxed directly in `KeyLoadFailed`'s source without
a wrapper — verified during the builder check.
