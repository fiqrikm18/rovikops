# Architecture

## Product vision

Rovik is a cross-platform remote operations application. It takes the
Termius idea, one client for SSH servers, and goes further. The target
user manages servers, files, Kubernetes clusters, containers, and
databases, plus the operational workflows that connect them, from a
single system.

In scope:

- Remote servers over SSH, including interactive shells
- File transfer to and from those servers
- Kubernetes clusters: contexts, pods, logs, and exec
- Containers on a local or remote Docker daemon
- Databases reached through the servers or networks that host them
- Saved workflows: repeated operation sequences a user runs often

Out of scope for now:

- A hosted service, sync backend, or team accounts. Rovik is a
  local-first client: inventory and secrets stay on the user's machine.
- Platform-specific behavior. Every platform Rovik targets is a
  first-class citizen.

## Workspace layout

| Crate | Kind | Responsibility |
| --- | --- | --- |
| `rovik-core` | lib | Shared errors, provider contract, and capabilities. No I/O. |
| `rovik-ssh` | lib | SSH integration: config, host keys, auth, shell, commands, and terminal I/O. |
| `rovik-store` | lib | Local project and saved-connection inventory: CRUD model, validation, and JSON persistence. |
| `rovik-cli` | bin (`rovik`) | Argument parsing and output. Calls `rovik-ssh`. |
| `rovik-gui` | bin (`rovik-gui`) | iced desktop client: project launcher, multi-window project workspaces, connection wizard, tmux-style split panes, and live SSH terminals. |

Future integrations get one crate each, such as `rovik-sftp`,
`rovik-docker`, and `rovik-kubernetes`. Each integration crate depends on
`rovik-core` and owns its protocol-specific types and errors.

Dependency direction is fixed: front ends (`rovik-cli`, `rovik-gui`) →
integration crates (`rovik-ssh`, future `rovik-sftp`, `rovik-docker`,
`rovik-kubernetes`) → `rovik-core`. A dependency that points the wrong
way is a design smell. Stop and re-record the decision here instead of
working around it. The first edges, `rovik-ssh → rovik-core` and
`rovik-cli → rovik-ssh`, landed with the SSH shell. Each edge lands with
the first code that uses it, so no dependency ever sits idle. `rovik-store`
is a local-state crate owned by the GUI front end rather than a protocol
integration: `rovik-gui → rovik-store`, and `rovik-store` has no dependency
on `rovik-core`, `rovik-ssh`, or the GUI framework. The rebuilt `rovik-gui`
depends on `rovik-ssh` and `rovik-store` only; protocol logic stays out of
the front end.

## Planned modules

Modules are listed in the crate docs and land in this order:

- `rovik-core::error` and `rovik-core::provider` landed with SSH.
  Shared inventory types land when a second integration needs them.
- `rovik-ssh` owns SSH config and target resolution, `known_hosts`,
  authentication, jump chains, interactive shell sessions, and
  non-interactive command execution.
- `rovik-store` owns project and saved-connection CRUD, the active-project
  selection, validation, and the JSON inventory file under the platform
  data directory. The GUI never stores secrets in saved connections.
- `rovik-cli` subcommands grow as integrations land. It starts with
  the SSH shell and `--command` mode.
- `rovik-gui` is an iced daemon binary rebuilt from scratch (see the
  2026-12-29 decisions). `app` owns the message tree, boot, update, and
  subscriptions; `state` holds the launcher and per-window project state;
  `bridge` carries SSH sessions, terminal events, and authentication
  prompts between iced's tokio executor and the UI; `terminal` owns one
  session's `rio-vt` parser, grid, and render cache; `workspace` owns tabs,
  the pane-grid split tree, and layout persistence; `ui` holds the views,
  terminal rendering, keyboard translation, and theme tokens. Tests live
  beside their modules.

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
| 2026-12-17 | Binary named `rovik`, package stays `rovik-cli` | Users type `rovik`. The package suffix keeps room for a future TUI or GUI package. |
| 2026-12-18 | One transport-agnostic error type in core; protocol errors wrap into `Error::Remote` with context and source | Core must not depend on russh or any protocol. Integration and cli boundaries return typed errors so callers match on domain categories; anyhow stays out of libraries until a binary needs it. |
| 2026-12-18 | SSH host-key verification fails closed against `~/.ssh/known_hosts` in `rovik-ssh::known_hosts` | Plain keys, `@cert-authority` host certificates, and `@revoked` entries are matched by host pattern (wildcards, negation, hashed hostnames). Trust failures are typed SSH errors, so callers can tell unknown, changed, revoked, and bad-certificate keys apart without parsing russh errors. |
| 2026-12-20 | Add the `rovik-gui` binary crate as a placeholder | Reserves the GUI front-end package alongside `rovik-cli` so both front ends can share integration crates without another workspace restructure later. |
| 2026-12-23 | Interactive shell uses russh session channels with crossterm for local terminal raw mode, key events, and resizing | russh already provides channel, PTY, and shell messages; crossterm handles console specifics on Windows and Unix without unsafe code in first-party crates. |
| 2026-12-23 | Rename the project to Rovik and give each integration its own crate | SFTP, Docker, Kubernetes, and later providers land as `rovik-sftp`, `rovik-docker`, and `rovik-kubernetes` instead of growing one app crate. `rovik-ssh` replaces `omnissh-app`, and `rovik-core` holds shared errors plus the `Provider` contract and capabilities. |
| 2026-12-23 | Move SSH host-key errors from core into `rovik-ssh` | Host keys and certificates belong to SSH. Keeping them in core would force Docker or Kubernetes integrations to carry SSH vocabulary. |
| 2026-12-23 | First-run credential prompts and unknown-host approval use callbacks on `ConnectOptions` | Keeps `rovik-ssh` free of terminal assumptions. Callers without handlers keep fail-closed host-key rejection and skip prompting. |
| 2026-12-24 | Export `SshSession` with `connect`, `open_shell`, and `close`; keep `connect` as a one-shot convenience | Future SFTP and command execution reuse one authenticated connection. The terminal shell loop stays in `open_shell` until a GUI needs an event API. |
| 2026-12-24 | Buffer non-interactive command output and exit status; reconnect only on explicit request; bound connect and auth phases with caller-configured timeouts and keepalives | Buffered output fits one-shot callers and keeps channel lifecycle inside `rovik-ssh`. Explicit reconnect avoids replaying commands with side effects after a disconnect. Timeouts wrap each whole phase, including prompts, and keepalives map to russh client config. |
| 2026-12-24 | Resolve SSH config and targets inside `rovik-ssh`; tunnel `ProxyJump` hops over `direct-tcpip` channels; pass config from front ends as a snapshot | Every front end shares one target grammar, host matching, identity ordering, and jump chain. Loading `~/.ssh/config` in the library would hide machine-dependent input and leave no per-call disable switch. Authenticated jump hops keep host-key checks and prompts owned by the library without spawning `ssh -W` or adding dependencies. |
| 2026-12-25 | Add typed SSH authentication, key-load, and timeout errors, a per-call `known_hosts_path`, private shell-loop helpers, and a test-only embedded `russh` server harness | Callers can distinguish server rejection, local auth setup, key loading, and configured timeouts while existing error variants stay intact and root causes remain in the source chain. The harness exercises the shipping client path for connect, auth, shell, commands, reconnect, timeouts, and ProxyJump against temporary files instead of `~/.ssh` or mutated environment variables. |
| 2026-12-26 | GUI uses `eframe`/`egui` with a `vt100` parser and a custom painted terminal widget | Pure Rust, one `cargo run -p rovik-gui`, no Node/webview toolchain, MSRV 1.85 compatible. The GUI translates its own key events, so `crossterm` stays CLI-only and `rovik-ssh` stays free of UI dependencies. Design: `docs/superpowers/specs/2026-12-25-rovik-gui-ssh-workspace-design.md`. |
| 2026-12-26 | `rovik-ssh` exposes `ShellChannel`/`ShellEvent` and `SshSession::open_shell_channel`; `SshConfig` exposes `host_aliases` | The GUI needs an event-based shell that streams output, accepts input and resize, and reports close or failure without owning a local terminal or raw mode. The CLI's `open_shell` terminal loop is unchanged. Host aliases let the sidebar list literal `Host` names from the user's SSH config. |
| 2026-12-26 | GUI dependencies: `eframe` 0.32 (persistence), `egui_extras` 0.32 (SVG), `vt100` 0.18, `serde` 1 (derive), `tokio` | eframe provides the native window, widgets, clipboard, and local settings storage; `egui_extras` renders Lucide-style SVG icons as crisp textures via `resvg`; vt100 provides VT parsing and screen state; serde persists `GuiSettings`; tokio runs the async SSH tasks. Each is required by a shipped feature, recorded per the dependency rule. |
| 2026-12-26 | SSH prompt callbacks bridge to the UI through a reply channel; the worker blocks until the modal dialog answers | Keeps connections asynchronous and the window responsive while reusing the existing synchronous `ConnectOptions` prompt handlers. Cancellation returns an I/O error; host-key rejection returns `Ok(false)`. Closing the app cancels pending prompts before shutting down the runtime. |
| 2026-12-27 | Restyle `rovik-gui` as JetBrains New UI Islands with bundled OFL Inter and JetBrains Mono assets, palette-driven chrome tokens, SVG icons, and shared widget helpers | One token catalog in `design.rs`, shared controls in `widgets.rs`, and SVG line icons in `icons.rs` keep the chrome consistent. Icons are baked with `stroke="#fff"` and tinted via `egui::Image::tint`, rendered through `egui_extras`' SVG loader. Fonts ship as local OFL files so the build works offline. Built-in palettes refresh from their presets on startup so saved settings pick up the new chrome, while custom palettes stay untouched. Design: `docs/superpowers/specs/2026-12-27-jetbrains-new-ui-restyle-design.md`. |
| 2026-12-27 | Organize `rovik-gui` as domain module folders with crate-facing re-exports | Keeps module roots navigable while grouping cohesive code: app tabs/connections/panels/workspace, terminal state/input/view, theme fonts/palette/style/settings, widget families, and prompt bridge/dialog. Call sites keep using module-root imports and tests stay beside their domain. |
| 2026-12-28 | Replace the GUI's `vt100` terminal backend with `rio-vt` 0.6 (core features only) | vt100 clears line-wrap flags on every resize and exposes no writable cells, so wrapped text never reflows to a new width. rio-vt is Rio terminal's embeddable core: safe Rust, no rendering or GPU dependencies, reflows wrapped logical lines on primary-screen resize, and gates its platform dependencies per target (`windows-sys`, `libc`, `simdutf`, `web-time`) across the Windows, Linux, and macOS targets the GUI ships to. The default `pty` feature stays off because `rovik-ssh` owns connections. |
| 2026-12-28 | Add the `rovik-store` crate with JSON persistence using `serde_json` | Project and saved-connection CRUD is application state, not SSH protocol code, so it lives in its own crate instead of growing `rovik-ssh` or the GUI's `hosts` module. Records persist only non-secret metadata (`name`, `target`, auth mode, optional key and certificate paths); passwords, passphrases, and key material never touch disk. `serde_json` was added because the inventory is a small structured local document that must round-trip through a readable file and map failures to typed parse errors; `serde`, `home`, and `thiserror` are already workspace dependencies. The default path follows platform data directories (`APPDATA/Rovik` on Windows, `~/Library/Application Support/Rovik` on macOS, `$XDG_DATA_HOME/rovik` or `~/.local/share/rovik` on Linux). |
| 2026-12-28 | GUI authentication choices map directly to `rovik-ssh` `ConnectOptions` fields | Auto, public key, password, and keyboard-interactive map to `authenticate_method`, `key_path`/`openssh_cert_path`, and in-memory `password`, while existing modal prompt handlers still supply blank passwords, passphrases, and keyboard-interactive answers. The SSH integration already owns auth ordering and prompts, so the GUI adds only form state and clears in-memory passwords after a connection attempt. |
| 2026-12-28 | Encrypt the `rovik-store` inventory at rest with AES-256-GCM, keyed from the OS keychain with an Argon2id master-password fallback | The inventory (project names, SSH targets/usernames, auth modes, key/cert paths) must not sit readable on disk and tampering must be detectable, so it is sealed with AES-256-GCM (`aes-gcm`) under a random 256-bit key. The key lives in the OS keychain (`keyring`: Windows Credential Manager, macOS Keychain, Linux Secret Service — the only Linux backend that persists across reboots; keyutils is an in-memory cache and is not used). When the keychain is unavailable, the key is derived from a master password with Argon2id (`argon2`, OWASP parameters) instead. `zeroize` clears key material and `getrandom` supplies keys, nonces, and salts; all but `keyring`/`getrandom` were already in the tree via `russh`. `data-encoding` (already used by `rovik-ssh`) encodes the envelope nonce/salt/ciphertext, so no new base64 crate is added. Passwords, passphrases, and key material are never persisted; every write is atomic and a failed decrypt fails closed. Design: `docs/superpowers/specs/2026-12-28-encrypted-inventory-store-design.md`. |
| 2026-12-28 | Projects can carry an optional password that gates opening them | `Project` gains a `password_hash` field storing an Argon2id hash (`<base64(salt)>.<base64(derived_key)>`), never the plaintext password. `Inventory::verify_project_password` checks a supplied password against the hash. When a project has a password, the select-project dialog prompts for it before opening. Passwords are set/cleared via `Inventory::set_project_password`. |
| 2026-12-28 | Startup can restore the last opened project or show a select-project screen | `Inventory` tracks `open_last_project_on_startup` (default true) and `last_opened_project_id` (updated on `set_active_project`). The GUI reads these after store unlock: when auto-open is on and a last project exists, it opens directly; otherwise it shows a select-project dialog listing all projects with a new-project action. |
| 2026-12-28 | Connection creation uses a type picker dialog (SSH implemented, Docker/SFTP placeholders) | `ConnectionType` enum (SSH, Docker, SFTP) with a modal picker. Only SSH creates a connection; Docker and SFTP show "coming soon". The picker replaces the previous direct SSH-form launch for the "New connection" action. |
| 2026-12-29 | Rebuild `rovik-gui` from scratch on iced 0.14 | The old eframe/egui crate was deleted as unmaintainable; DESIGN.md selects iced for the IDE-style UI: pure Rust (no webview or Node toolchain, per the 2026-12-26 decision), native multi-window via `iced::daemon`, and an Elm architecture that keeps state, update, and view separate. GPUI is not a practical standalone library, Slint fits recursive split trees poorly, and reusing the old egui code would carry the mess forward. The new crate is the GUI front end DESIGN.md defines; it depends on `rovik-ssh`, `rovik-store`, `iced`, and `rio-vt` (already a workspace dependency). Design: `docs/superpowers/specs/2026-12-29-rovik-gui-iced-design.md`. |
| 2026-12-29 | Bump the workspace MSRV from 1.85 to 1.88 | iced 0.14 requires Rust 1.88. The pinned stable toolchain is newer (1.100), so the bump costs nothing locally and keeps `cargo build` honest about the real minimum. |
| 2026-12-29 | Split engine: `pane_grid::State`, not a hand-rolled `PaneNode` renderer | pane_grid provides the binary split tree, draggable dividers, focus, and zoom (`maximize`/`restore`) natively, with native divider dragging instead of DIY mouse handling. The approved design left widget composition to the builder; the tmux-style outcomes (shortcuts, zoom, resize) are unchanged. |
| 2026-12-29 | Workspace layout persistence lives inside `rovik-gui`, not a new `rovik-state` crate | `rovik-store` already owns projects and connections; DESIGN.md's proposed `rovik-state` would overlap it. Tabs, split trees (as a rebuild recipe, since pane-grid ids are opaque and change between runs), and connection environment tags persist to a `workspace.json` next to the encrypted inventory. Terminal panes restore disconnected with their target as a hint; reconnecting stays an explicit action. |
| 2026-12-29 | Terminal rendering: `rio-vt` grid to styled `Rich` text spans; cell metrics from a widget-selector probe | v1 renders the visible grid as one `Rich` widget per line (runs become spans; backgrounds are span highlights; the cursor is an inverse cell) instead of a custom GPU widget. PTY sizing measures real glyph advance and line height through `iced::widget::selector` probes of an invisible monospace glyph and each terminal's bounds, so rows and columns match the pane exactly regardless of font metrics. Scrollback browsing and drag-to-tear-off tabs are deferred. |
| 2026-12-29 | Connection environment tags are GUI metadata in the layout file | The tags (Prod/Staging/Dev dots in the sidebar) are not secrets and not protocol data, so `rovik-store` stays unchanged; the GUI persists a connection-id-to-tag map in `workspace.json`. |
| 2026-12-30 | Modernize the GUI visual design: IBM Plex Sans for chrome, layered slate palette, radius/shadow tokens | The first pass rendered all UI text in monospace with flat near-black panels. IBM Plex Sans (variable weight axis, OFL, bundled) now carries chrome while JetBrains Mono stays for terminal grids, SSH targets, aliases, and shortcut hints — mono where it is data, sans where it is interface. Colors layer from window base through panels to sunken input wells; modals and the launcher card are elevated by shadow with a hairline edge instead of heavy frames; radii are tokens (6/8/12) so nested surfaces stay consistent. Template tells were removed: no all-caps eyebrows, no middle-dot chains, no "WORD — fragment" labels, sentence-case actions. Control styles (primary/secondary/ghost/danger/row) are single theme functions every view builds from. |
| 2026-12-30 | Bundle the Lucide icon font through `iced_fonts` 0.3.0 (`default-features = false`, `lucide` only) | Chrome icons are real font glyphs mapped by semantic role in `ui::icons`, never emoji or raw Unicode symbols. `iced_fonts` generates typed `iced_widget::Text` helpers for every Lucide glyph and carries the TTF bytes, avoiding a hand-maintained glyph table. Only the `lucide` feature is enabled so the other icon sets are not compiled or bundled. The ISC license notice is bundled at `crates/rovik-gui/assets/fonts/LUCIDE-LICENSE.txt`. |
| 2026-12-30 | Desktop-standard workspace chrome and a persisted resizable sidebar | The project window uses one 44 px top bar, a 280 px default sidebar (240-360 px drag range), a 38 px tab strip, a jobs drawer with a live-count pill, and a 24 px status bar. The sidebar drag handle updates width live through raw pointer events while dragging and persists `sidebar_width` in `SavedWindow` on release; older `workspace.json` files restore the default via `serde(default)`. Shared tokens in `ui::theme` define the 4/8 px spacing scale, radii, control styles, and custom scrollbars, and `ui::widgets` builds every icon button, text button, keycap hint, and error banner so hover, pressed, and disabled states stay uniform. |
| 2026-12-30 | Restyle the GUI chrome to JetBrains New UI (dark graphite palette, tool-window stripe, bottom Jobs tool window) | The project window now uses the JetBrains New UI dark tokens (`#1E1F22` canvas/stripe, `#2B2D30` panels/toolbars, `#393B40` hover/borders, `#43454A` pressed/secondary controls, `#3574F0` accent, `#DFE1E5` text) with 2/4/6/999 px radii and the compact 40/32/36/30/28/24 px chrome sizes. A 32 px left tool-window stripe switches the single-section sidebar between Connections, SSH Config, and Workflows in place (`SidebarSection` in `state.rs`; `SelectSection` message); `sidebar_width` keeps its persistence and range but now includes the stripe. Editors use a 1 px pane gutter, accent focus hairline, compact title bars, and a 24 px terminal footer; Jobs is a bottom tool window with a 28 px header and count badge; the palette is a Search Everywhere-style popup. All styling still flows through `ui::theme` / `ui::widgets`; no dependencies, fonts, or layout-file format changed. |

## Open questions

- License. Nothing is published yet, so this is not urgent, but it must
  be settled before the first release. MIT or Apache-2.0 is the Rust
  norm for libraries; this is an application, so the answer may differ.
- Next integration after SSH. SFTP, Docker, and Kubernetes are the
  candidates, and each becomes its own crate.
- Config format and secret storage. TOML is the Rust default. The
  inventory is now encrypted at rest (hybrid OS keychain + master
  password); a credential vault for saved secrets remains an open
  decision.
- Repository host. GitHub Actions is assumed in CI for now.
