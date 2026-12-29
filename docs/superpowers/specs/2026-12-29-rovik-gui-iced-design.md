# Rovik GUI — Iced Rebuild Design

Date: 2026-12-29
Status: approved in conversation ("yes", 2026-12-29)

## Intent

Recreate `rovik-gui` from scratch as a fresh crate implementing
`DESIGN.md`: a DataGrip-style remote operations client. The previous
egui/eframe GUI was deleted because it grew messy; no code is reused
from it. This crate is the presentation layer over `rovik-ssh` and
`rovik-store`; it adds no protocol logic of its own.

## Goals

- Launcher window: list projects, create/open projects, master-password
  and project-password flows, auto-open last project on startup.
- One main window per opened project (iced `daemon` multi-window).
- Resource tree sidebar: saved SSH connections plus literal `Host`
  aliases from `~/.ssh/config`.
- Connection wizard: type picker (SSH live, others placeholder), SSH
  form with target autocomplete, auth mode, key/cert paths, environment
  color tag, Test Connection, Save & Connect.
- Tmux-style workspace: recursive binary split panes with draggable
  dividers, focus ring, zoom, and tmux-inspired shortcuts.
- Live SSH terminal pane: `rio-vt` parsing, custom rendering, key
  input, PTY resize, and modal prompts bridged from `ConnectOptions`
  handlers (password, passphrase, keyboard-interactive, host key).
- Jobs drawer: bottom panel listing connection activity and errors.
- Command palette (`Ctrl+K`), environment color coding, layout
  persistence across restarts.

## Non-goals

- SFTP, Docker, Kubernetes, database, and workflow panes: those
  integrations do not exist as crates yet. The type picker shows them
  as "coming soon" and `PaneContent` stays an extensible enum.
- Drag-to-tear-off tabs across windows. "Move tab to new window" via
  menu covers the multi-monitor use case; cross-window drag is deferred.
- Secret storage: `rovik-store` already owns the encrypted inventory.
  The GUI keeps passwords only in memory for the connection attempt.
- Theming beyond one dark palette and light/dark switch is deferred.

## Anti-goals

- No webview or Node toolchain (recorded project decision, 2026-12-26).
- No new workspace crate beyond `rovik-gui`. DESIGN.md's proposed
  `rovik-state` crate is redundant: `rovik-store` already owns
  projects and connections. Pane layout persistence lives inside
  `rovik-gui` as its own JSON file next to the inventory.
- No changes to `rovik-ssh`, `rovik-store`, or `rovik-core` APIs.

## Constraints

- Workspace rules: `unsafe_code` denied, `missing_docs` warns, clippy
  warnings fail CI, dependencies only when a shipped feature needs them.
- iced 0.14 requires Rust 1.88; the workspace pins `rust-version =
  "1.85"`. Bump the workspace MSRV to 1.88 (local toolchain is 1.100.1).
- Offline-friendly build: fonts ship as local OFL files, no runtime
  downloads.

## Approaches considered

| Option | Verdict |
| --- | --- |
| **iced 0.14** | Chosen. Pure Rust, Elm architecture, native multi-window (`iced::daemon`), `tokio` feature, strong Windows support, active release (0.14.0, Dec 2025). Terminal emulation is DIY (custom widget), which DESIGN.md accepts. |
| GPUI | Rejected. Zed's internal framework; not a practical standalone library dependency. |
| Tauri v2 | Rejected. Requires a Node/webview frontend toolchain, violating the recorded 2026-12-26 decision. |
| Slint | Rejected. Weak fit for recursive split trees and custom terminal canvases (DESIGN.md's own table). |
| egui/eframe | Rejected. This is what the deleted crate used; the user wants a fresh start, and immediate-mode custom painting was part of the mess. |

## Architecture

Crate layout (bin `rovik-gui`):

```
crates/rovik-gui/
├── Cargo.toml
├── assets/fonts/          JetBrains Mono (OFL), bundled at build time
└── src/
    ├── main.rs            tokio runtime + iced daemon bootstrap
    ├── app.rs             Daemon impl: Message routing, window registry
    ├── state.rs           store session, projects, windows, screens
    ├── bridge/            tokio <-> iced: SSH workers, ShellChannel
    │                      event streaming, modal prompt bridge
    ├── workspace/         PaneNode tree ops (pure, unit-tested),
    │                      WorkspaceTab, layout persistence
    └── ui/                launcher, main window, sidebar, tabs, panes,
                           terminal widget, wizard, palette, dialogs,
                           theme tokens
```

Async model: the GUI owns a multi-thread tokio runtime. All SSH work
(`SshSession::connect`, `open_shell_channel`, Test Connection) runs on
it; `rovik-ssh`'s internal `tokio::spawn` driver tasks stay inside that
runtime. Shell events reach iced through a bridge channel; the UI thread
only mutates state and renders. Prompt handlers in `ConnectOptions`
send a request over a channel and block the worker until the modal
dialog answers (same pattern the CLI uses, bridged to UI state).

Dependencies: `iced` 0.14 (features: `tokio`), `rio-vt` 0.6 (already a
workspace dependency, core features only), `serde`/`serde_json`,
`tokio`, `rovik-ssh`, `rovik-store`, `rovik-core`. JetBrains Mono ships
under OFL for terminal text and chrome.

## Decisions made in conversation

- Framework: iced 0.14 (pure Rust; no webview toolchain).
- No `rovik-state` crate; layout persistence inside `rovik-gui`.
- Workspace MSRV bumped 1.85 -> 1.88 for iced.
- Multi-window via iced daemon: launcher window plus one window per
  project; tear-off via menu, not drag.
- Terminal pane is the only live pane kind; `PaneContent` is extensible.

## Left to the builder

- Exact widget composition and theme tokens.
- Terminal rendering strategy within iced's custom-widget API.
- Bridge channel topology (per-pane vs shared event pump).
- Keybinding table details beyond DESIGN.md §4.2.

## Verification

`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets
-- -D warnings`, `cargo test --workspace`, `cargo build --workspace`.
Unit tests for the pane tree (split/close/focus/zoom/resize) and layout
persistence round-trip.
