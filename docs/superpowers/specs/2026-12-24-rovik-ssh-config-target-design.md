# SSH config, targets, and ProxyJump

Date: 2026-12-24
Status: approved

## Intent

Let `rovik <alias>` work like OpenSSH for routine host configuration, parse
IPv6 targets unambiguously, reject bad ports instead of connecting somewhere
unexpected, and reach hosts through `ProxyJump` without splitting SSH rules
between the library and its front ends.

## Goals

- Parse SSH target strings with optional user and port, including bracketed
  IPv6 literals and bare IPv6 hosts.
- Reject malformed targets and invalid ports instead of falling back to port
  22.
- Read `~/.ssh/config` for `Host`, `HostName`, `User`, `Port`, `IdentityFile`,
  and `ProxyJump`.
- Resolve targets, identity files, and jump chains inside `rovik-ssh`; expose
  the parsed config to callers through `ConnectOptions`.
- Connect through one or more jump hosts using authenticated SSH connections
  and `direct-tcpip` channels.
- Keep explicit target and CLI values ahead of config values.
- Add no dependencies.

## Non-goals

- `Include`, `Match`, token expansion (`%h`, `%u`, `%d`), `ProxyCommand`,
  system-wide `/etc/ssh/ssh_config`, a `-F` CLI flag, or listing configured
  hosts.
- `IdentitiesOnly`, loading certificates from config, or configurable
  `known_hosts` paths.
- Passwords or other secrets in SSH config.
- Typed authentication, key-loading, and timeout errors. Milestone 5 adds
  those and the embedded-server tests.
- Network-level `ProxyJump` tests. The embedded server that can accept
  `direct-tcpip` channels lands in milestone 5; milestone 4 tests parsing,
  resolution, and retained connection settings.
- Changing shell, command, timeout, or reconnect behavior except that
  connections can now pass through jump hosts.

## Approaches

Chosen: a public `SshConfig` snapshot in `rovik-ssh`, passed through
`ConnectOptions`. The CLI loads `~/.ssh/config` and hands the parsed snapshot
to the library. The library resolves the final target and every jump host.
Tests inject parsed config without changing the process home directory, and a
future GUI gets the same rules by loading the same type.

Rejected: having `rovik-ssh` read `~/.ssh/config` implicitly on every connect.
It hides filesystem input, makes library behavior depend on the machine, and
leaves no clean way to disable config for a call. Rejected: parsing config in
`rovik-cli`. Every front end would repeat SSH rules, and jump aliases could
not be resolved where authentication and host-key checks happen.

Chosen: build a ProxyJump chain from SSH connections and `direct-tcpip`
channels. Connect and authenticate the first jump host normally, open a
`direct-tcpip` channel on it for the next destination, and feed that channel
stream into `russh::client::connect_stream`. Repeat for every hop and the
final target. Each hop gets its own config resolution, host-key verification,
authentication, and timeouts, and comma-separated jump chains work without a
new dependency.

Rejected: spawning the system `ssh -W`. It adds an external binary
dependency, splits prompt and host-key ownership across processes, and is
unreliable on Windows. Rejected: accepting `ProxyJump` in config and failing
at connect time. That does not satisfy the milestone.

## Design

### Public API and errors

`rovik-ssh` exports:

```rust
#[derive(Clone, Debug, Default)]
pub struct SshConfig { /* parsed snapshot */ }

impl SshConfig {
    /// Load `~/.ssh/config`; a missing file is an empty config.
    pub fn load_default() -> Result<Self>;
    /// Load an explicit file; a missing file is an error.
    pub fn from_file(path: &Path) -> Result<Self>;
}
```

`SshConfig` is a snapshot. Changing the file does not affect an existing
session or its reconnect; callers load it again and build new options.

`ConnectOptions` gains `ssh_config: Option<SshConfig>`. `None` disables config
lookup. `rovik-cli` loads the default config once and passes `Some(config)`.
Parsing stays synchronous because it runs before any network I/O.

`ConnectOptions` also gains
`jump_keyboard_interactive_handler: Option<KeyboardInteractiveHandler>`.
Keyboard-interactive challenges have no user or host in their payload, and
front ends such as the CLI bind the target handler to the target password.
Jump hops use this separate callback instead, so a jump host never receives
the target's configured password through the target keyboard-interactive
handler. Without it, keyboard-interactive authentication is unavailable on
jumps.

Config files are read with `home::home_dir()` captured by `load_default` or
`from_file`. Leading `~` or `~/` in `IdentityFile` expands against that
captured home. Relative identity paths stay as written and are resolved by
the usual file-open rules relative to the working directory.

`rovik-ssh::Error` gains two typed variants for failures that happen before
networking:

```rust
InvalidTarget { target: String, reason: String },
InvalidConfig { path: PathBuf, line: Option<usize>, message: String },
```

Target syntax and config directive errors use these variants. Milestone 5
still owns typed authentication, key-loading, and timeout errors.

### Target parsing

An empty or whitespace-only target keeps the existing default
`root@127.0.0.1:22` and skips config lookup. Any other target is trimmed and
parsed as an optional non-empty `user@` prefix followed by a destination.

Destinations use these forms:

- `host` or `hostname`.
- `host:port` with exactly one colon.
- `[address]` or `[address]:port` for bracketed hosts, including IPv6.
- An unbracketed destination with two or more colons is a bare IPv6 host and
  never carries a port. Specifying an IPv6 port requires bracket syntax.

Hosts inside brackets are returned without the brackets. A host must be
non-empty and contain no whitespace. A missing user defaults later through
config and then `root`; an explicit `@` with an empty user is invalid.

A port is one or more ASCII digits in `1..=65535`. Empty ports (`host:`),
non-digits, zero, and values above 65535 return `InvalidTarget`. Unclosed
brackets, trailing text after `]`, and empty bracket contents are invalid.
There is no fallback to port 22 for a malformed port.

The CLI keeps its current target forms. When building a target from `--host`,
`--user`, and `--port`, it wraps a host containing `:` in brackets unless it
is already bracketed, then appends `:port`. `--port` uses clap's range parser
for `1..=65535`, so zero is rejected at argument parsing as well.

### SSH config parsing

The parser reads OpenSSH-style keyword lines. Keywords are case-insensitive,
separated from the value by whitespace or optional whitespace around `=`.
Values may be double-quoted to preserve spaces. Blank lines and lines whose
first non-whitespace character is `#` are ignored. Unterminated quotes are
config errors.

A `Host` line starts a new block and takes one or more whitespace-separated
patterns. Patterns support `*` and `?` wildcards and leading `!` negation.
Matching is case-insensitive against the destination host before `HostName`
substitution. Directives before the first `Host` line form a global block that
matches every host.

Blocks are evaluated in file order:

- `HostName`, `User`, `Port`, and `ProxyJump` use the first value found in a
  matching block.
- `IdentityFile` accumulates every value from every matching block in order.

Recognized directives are validated while parsing:

- `HostName` takes one host with no port. Bracketed IPv6 is accepted and
  stripped; `host:port` is rejected and the port belongs in `Port`.
- `User` takes one non-empty value without whitespace.
- `Port` is an integer in `1..=65535`.
- `IdentityFile` takes one non-empty path.
- `ProxyJump` takes `none` or a comma-separated list of destinations using the
  target grammar for each entry, including optional user and port. Whitespace
  around comma-separated entries is ignored.

Unknown keywords are ignored, including directives such as
`ServerAliveInterval` that Rovik does not implement. `Include` is ignored.
A `Match` line starts an ignored section that lasts until the next `Host` line
so directives under an unsupported condition cannot leak into the preceding
`Host` block. Errors in recognized directives report the config path and
line. A missing default config file is an empty config; a missing explicit
file or any read failure is `InvalidConfig`.

### Target resolution and precedence

Resolution starts from the parsed target and matches `Host` blocks against its
original host string. `HostName` changes only the address used for TCP and
`known_hosts`; later matching and error text use the resolved destination
where a connection is made.

Precedence for the final target:

- Host: `HostName` when configured, otherwise the target host.
- User: target user, then config `User`, then `root`.
- Port: target port, then config `Port`, then 22.
- Identity files: explicit `ConnectOptions::key_path` tries only that key and
  keeps the explicit certificate behavior. Otherwise matching config
  `IdentityFile` values are used in order when any exist, falling back to the
  existing default identity discovery when none are configured.
- ProxyJump: the first matching config value, or no jumps.

When matching config `IdentityFile` directives exist, they replace default
identity discovery even if some or all referenced files are missing.
Nonexistent files are skipped so a stale entry does not block other configured
keys or ssh-agent, but Rovik does not fall back to `~/.ssh/id_*` when every
configured path is missing. Configured files are tried after ssh-agent
identities, matching the existing default-key order. Explicit `key_path` keeps
its current behavior: a missing or unloadable file is an authentication error
and ssh-agent is not tried.

### Jump chain resolution and connection

A config `ProxyJump` value resolves to an ordered list from the client toward
the target. `ProxyJump none` produces an empty list. Each entry is parsed as a
destination and resolved through the same config by its own host alias:
`HostName`, `User`, `Port`, and `IdentityFile` from blocks matching the jump
host apply, with the entry's explicit user and port taking precedence over
that jump's config. A jump host's own `ProxyJump` is ignored; a multi-hop
chain comes only from the final target's effective value.

Jump hosts do not inherit the final target's explicit `password`, `key_path`,
`openssh_cert_path`, `authenticate_method`, or `keyboard_interactive_handler`.
They use their resolved `IdentityFile`/default identities and ssh-agent,
`jump_keyboard_interactive_handler` for keyboard-interactive challenges, and
the shared password, passphrase, and host-key callbacks. The configured target
password is not sent to a different host: password prompts are safe to share
because they receive the hop's user and host, while target keyboard-interactive
answers stay on the target handler. Every hop verifies its server key against
`~/.ssh/known_hosts` using its resolved host and port, and uses the shared
host-key confirmation handler.

Opening a chain:

1. Connect to the first jump host directly, verify its host key, and
   authenticate it.
2. Open a `direct-tcpip` channel on the current connection to the next hop's
   resolved host and port, turn the channel into a stream, and pass it to
   `russh::client::connect_stream` for the next hop. Verify and authenticate
   that hop.
3. Repeat until the final target is authenticated through the last jump
   channel.

`SshSession` keeps the target handle and all jump handles alive for the
session. `execute` and `open_shell` continue to use only the target handle.
`close` disconnects the target first and attempts every jump disconnect best
effort in reverse order; a target disconnect error is still returned. If a
chain fails partway through connect, already-open jump connections are
disconnected best effort before returning the error.

`ConnectOptions::connect_timeout` bounds each hop's DNS/direct-tcpip/TCP and
SSH handshake phase, and `auth_timeout` bounds each hop's authentication phase
including prompts. Keepalive settings copy into every hop's russh client
config. Timeouts therefore apply per hop, and a chain can take longer than a
single hop's limit.

`reconnect` opens a fresh chain from the retained settings and swaps in the
new target and jump handles. On success the old target and old jumps are
disconnected best effort. On failure the old handles remain in place, matching
current reconnect behavior. Prompted passwords are still not cached, so jump
or target password auth may prompt again.

### CLI

The CLI needs no new flags. It loads `SshConfig::load_default()`, passes it in
`ConnectOptions`, and lets the library resolve aliases and jump chains.
The target keyboard-interactive handler keeps its single-prompt password
shortcut; the jump handler always prompts the terminal and never receives the
configured target password. Explicit `--user`, `--port`, `--key-path`,
`--password`, and `--auth-method` keep precedence over config. Config/target
errors surface before any connection and use the existing anyhow error path.

## Tests

- Target parsing covers user/host/port, hostname/IPv4, bare IPv6, bracketed
  IPv6 with and without port, and the empty-target default.
- Invalid targets cover non-numeric, zero, empty, and out-of-range ports plus
  broken brackets and empty host or user; invalid ports never become 22.
- Config parsing covers comments, blank lines, case-insensitive keywords,
  `=` separators, quoted values, unknown keywords, skipped `Match` sections,
  and errors carrying path and line.
- `Host` matching covers wildcards, `?`, negation, multiple patterns, global
  directives, case-insensitivity, first-value precedence, and accumulated
  `IdentityFile` order.
- Resolution covers `HostName` substitution, target-over-config precedence for
  user and port, config identities versus explicit `key_path`, missing config
  identities being skipped without falling back to default keys when
  `IdentityFile` is configured, and `~` expansion.
- ProxyJump tests cover `none`, single and chained entries, alias resolution
  with jump host config, jump user/port overrides, ignored nested `ProxyJump`,
  target-only options not leaking into jump settings, and separate target and
  jump keyboard-interactive handlers.
- CLI tests cover bracket formatting for IPv6 hosts and rejection of
  `--port 0`; existing CLI and SSH tests keep passing.
- Actual tunneling and per-hop auth behavior are exercised by the embedded
  server in milestone 5.
