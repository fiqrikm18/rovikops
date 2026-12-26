# Rovik GUI SSH terminal workspace

Date: 2026-12-25
Status: approved

## Intent

Replace the `rovik-gui` placeholder with a usable SSH terminal workspace.
The GUI lists hosts from the user's SSH config, opens multiple terminal tabs,
prompts for credentials and unknown host keys, and lets the user customize
its appearance and terminal behavior. Every component runs on Windows,
macOS, and Linux from the same Rust code.

## Goals

- Build the GUI with `eframe`/`egui` and render terminals with `vt100`.
  Both are pure Rust and support the workspace MSRV (Rust 1.85).
- Expose a public event-based shell channel from `rovik-ssh` so a GUI can
  stream output, send input, resize the PTY, and observe close or failure
  without owning a local terminal or raw mode.
- Expose literal host aliases from `SshConfig` so the GUI can show hosts from
  the loaded config.
- Provide a host sidebar with a quick connect field, SSH config aliases, and
  a reload action.
- Support multiple SSH tabs, each with its own session, shell channel,
  terminal state, and scrollback.
- Show modal prompts for passwords, key passphrases, unknown host keys, and
  keyboard-interactive challenges. Cancellation aborts the connection.
- Support terminal input, paste, resizing, scrollback, ANSI colors, cursor
  styles, and server-close or failure states.
- Make appearance and terminal behavior customizable from a settings panel:
  theme presets, editable palette (UI accent, terminal colors, 16 ANSI
  colors), terminal font size, line height, scrollback capacity, and cursor
  style/blink. Persist settings with eframe's platform storage.
- Keep each GUI component independent of app globals: components receive
  explicit settings/theme data and return actions or responses.

## Non-goals

- SFTP, Docker, Kubernetes, database views, or the runbook workbench.
- Split panes, tab drag-reordering, session persistence, automatic reconnect,
  or a saved connection inventory outside SSH config.
- Mouse reporting to remote applications, URL detection, IME candidate
  positioning, or a settings file format beyond eframe's local storage.
- Secrets in settings. Passwords and passphrases live only in memory while a
  connection attempt runs.
- Changing CLI behavior or replacing `SshSession::open_shell`'s terminal loop.

## Approaches

Chosen: an `eframe` app with a `vt100` terminal model, a custom painted
terminal widget, and a public `ShellChannel` event API in `rovik-ssh`. The
GUI translates its own key events into terminal bytes, so it does not depend
on crossterm. The SSH crate stays free of UI dependencies.

Rejected: a webview front end with `xterm.js`. It needs a Node or vendored
JavaScript toolchain, adds IPC surface, and departs from the workspace's
plain-cargo cross-platform CI.

Rejected: a GUI that only runs buffered `SshSession::execute` commands. It
would be quick, but it is not an SSH terminal workspace and would need a
second session API later.

Rejected: keeping the interactive shell loop private and building a separate
GUI shell path in the front end. Two protocol loops would drift. The public
`ShellChannel` wraps the same PTY/shell request and channel message handling.

## Design

### SSH shell event API

`rovik-ssh` exports `ShellChannel` and `ShellEvent` from the crate root.
`SshSession` gains a public method:

```rust
pub async fn open_shell_channel(
    &self,
    term: &str,
    cols: u16,
    rows: u16,
) -> Result<ShellChannel>;
```

It opens a session channel, requests a PTY and shell, and spawns a driver task
that owns the russh channel. The existing private raw-channel helper becomes
`request_shell_channel` and keeps serving `open_shell` and the existing
terminal loop tests.

```rust
pub enum ShellEvent {
    /// Standard output bytes from the remote shell.
    Output(Vec<u8>),
    /// Extended-data bytes (normally stderr) from the remote shell.
    ErrorOutput(Vec<u8>),
    /// The shell channel ended normally or after a local close request.
    Closed,
    /// A shell channel operation failed.
    Failed(Error),
}

pub struct ShellChannel { /* command sender, event receiver */ }

impl ShellChannel {
    pub fn write(&self, data: &[u8]) -> Result<()>;
    pub fn resize(&self, cols: u16, rows: u16) -> Result<()>;
    pub fn close(&self) -> Result<()>;
    pub fn try_next_event(&mut self) -> Option<ShellEvent>;
    pub async fn next_event(&mut self) -> Option<ShellEvent>;
}
```

`write`, `resize`, and `close` enqueue commands and return once queued; channel
I/O failures arrive as `ShellEvent::Failed`. Calling them after the driver has
stopped returns a `Core` remote error with `BrokenPipe`. A `Close` command sends
EOF/close and yields `ShellEvent::Closed`. Server close or end-of-channel yields
`Closed`; a rejected shell yields `Failed` with the existing
`request shell`/`server rejected shell request` error. Dropping the handle
stops the driver task and closes the channel.

### Host aliases

`SshConfig` gains:

```rust
pub fn host_aliases(&self) -> Vec<String>;
```

It returns literal aliases from `Host` lines in file order, skipping negative
patterns and patterns containing `*` or `?`, and removing duplicates. The GUI
uses the returned names as targets against the same `SshConfig` snapshot, so
aliases, wildcard matches, `HostName`, `User`, `Port`, `IdentityFile`, and
`ProxyJump` still resolve inside `rovik-ssh`.

### GUI dependencies and modules

`rovik-gui` adds:

- `eframe` with `persistence` for the cross-platform native window, widgets,
  clipboard, and local settings storage.
- `serde` with `derive` for persisted settings.
- `vt100` for VT parsing and screen state.
- `tokio` for the async SSH runtime.

The GUI modules separate reusable components from app orchestration:

- `theme.rs`: `ThemePreset`, `Palette`, `CursorStyle`, `GuiSettings`, preset
  application, egui `Visuals` mapping, and terminal color mapping. Settings
  are serializable and independent of egui rendering.
- `terminal.rs`: `TerminalState` around `vt100::Parser`, pure terminal input
  encoding, and the `terminal_view` widget. The widget takes a `TerminalView`
  configuration derived from settings and returns input/scroll/close actions.
- `hosts.rs`: the hosts panel, showing quick connect, config aliases, reload,
  and pending/active indicators.
- `settings_panel.rs`: the customization panel operating on `GuiSettings`.
- `prompt_dialog.rs`: modal rendering for password, passphrase, host-key, and
  keyboard-interactive prompts, returning a response or cancellation.
- `app.rs`: `RovikApp`, connection orchestration, prompt bridge, event queue,
  tab lifecycle, and eframe `App` implementation.
- `main.rs`: minimal optional target argument and eframe bootstrap.

`rovik-gui` continues to depend only on `rovik-ssh` (and its own UI crates),
preserving the front end to integration crate layering.

### Connection and prompt flow

The app owns a Tokio multi-thread runtime. Connecting clones the current
`SshConfig` snapshot and spawns one async task that calls `SshSession::connect`
followed by `open_shell_channel` with `xterm-256color`. The task reports
success, failure, or an opened shell back to the UI through a standard channel
polled each frame.

`rovik-ssh` prompt callbacks are synchronous and run on blocking worker
threads. A per-connection prompt bridge sends a prompt job (with a reply
channel) to the UI and blocks that worker until the dialog replies. The bridge
supplies password, passphrase, keyboard-interactive, and host-key confirmation
callbacks; jump hosts get their own keyboard-interactive callback. The dialog
runs on the UI thread, so connections stay asynchronous and the window stays
responsive. Cancel returns an I/O error; host-key rejection returns
`Ok(false)`. Connection failures close any queued prompts for that connection
and display the error. Closing the app cancels pending prompts before shutting
down the runtime without waiting on blocked workers.

Connection options use the same defaults as the CLI for timeouts and
keepalives, rely on ssh-agent, SSH config identities, or default keys for
public-key authentication, and prompt for password or keyboard-interactive
when the server offers them. Generated keys and temporary files are not used
by the GUI itself.

### Terminal behavior

`TerminalState` owns a `vt100::Parser` sized to the visible grid and the
configured scrollback capacity. Feeding `Output` and `ErrorOutput` processes
bytes through the same parser. Rendering walks the visible rows and groups
adjacent cells with equal attributes into runs, drawing run backgrounds and
text once per run. It maps indexed (16-color and 256-color cube/grayscale) and
RGB colors through the active palette, applies bold/dim/inverse/underline
where representable, hides continuation cells of wide characters, and draws
the cursor with the configured style and optional blink.

The terminal widget measures the monospace font to compute cell size and grid
dimensions, resizes the parser and sends `resize` to the shell when the grid
changes, and paints only within its allocated area. Scrolling with the mouse
wheel adjusts scrollback when not on the alternate screen and clamps to
available history. Typing input resets scrollback to the bottom.

Input covers text events, control combinations, Alt-prefixed bytes, Enter,
Tab/BackTab, Backspace, Escape, arrows (application cursor mode aware),
Home/End, Insert/Delete, PageUp/PageDown, and F1-F12. Paste supports bracketed
paste when the remote requested it. Copy uses the terminal's current screen
text through the app shortcut and toolbar; no mouse text selection is
required for the first version.

Each tab shows a title with the target, a close control, and connection state.
Closing a tab requests shell close and spawns session disconnect; a closed or
failed remote shell leaves the last screen visible with a status message.

### Customization and persistence

`Palette` stores RGB triples for UI surface, text, accent, danger, terminal
default foreground/background, cursor, selection, and 16 ANSI colors. Presets
are Rovik Dark, Graphite, Solarized Light, and High Contrast. Editing any
color switches the preset selection to Custom while keeping the edited
values. `GuiSettings` adds font size, line height, scrollback capacity, cursor
style, and cursor blink. The settings panel exposes all of these and a reset
button. Applying a changed scrollback capacity takes effect on newly opened
tabs; existing terminals keep their parser capacity.

The selected palette drives egui `Visuals` each frame and the terminal
widget's colors; the terminal font size and line height drive cell metrics.
Settings are loaded from and saved to eframe storage under one key. No
connection secrets are stored. Tests cover pure settings and palette logic;
window creation is not tested in CI.

## Tests

- `rovik-ssh` unit test for `SshConfig::host_aliases`: literal aliases only,
  file order, wildcard/negated patterns skipped, duplicates removed.
- Embedded-server shell-channel tests: public `open_shell_channel` delivers
  output and extended output events, forwards input and resize, emits
  `Closed` on configured shell exit, emits `Failed` for a rejected shell, and
  rejects writes after the channel driver stops.
- Existing shell helper tests continue to cover the terminal loop with the
  renamed private helper.
- GUI unit tests for terminal parsing output/colored text, resizing, scrollback,
  alternate screen, key encoding (text-independent keys, control/alt, arrows
  in normal/application cursor modes, function keys), bracketed paste, and
  scrolling clamp/reset behavior.
- GUI unit tests for theme presets, palette editing/custom selection,
  settings defaults and clamping, and terminal color index mapping.
- GUI unit tests for tab activation/closing index behavior and prompt queue
  ownership/cancellation helpers where state is pure.
- Workspace gates: fmt check, clippy with warnings denied, all tests, and
  build on the current platform.

## Open items for the builder

- Exact egui layout details, spacing, and widget styling are builder calls as
  long as settings and components stay explicit and reusable.
- If an eframe API in the MSRV-compatible release differs from the names
  above, use the equivalent API and keep the same behavior.
- Keep the first version focused on SSH terminal use; avoid adding provider or
  runbook abstractions before those consumers exist.
