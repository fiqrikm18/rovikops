# `DESIGN.md`: Rovik UI/UX & Design System Specification

**Rovik** is a production-ready, project-centric multi-protocol remote system client (SSH, SFTP, Kubernetes, Tunnels) built in **Rust** as a single native application containing both a **CLI** (`rovik`) and a **GUI** powered by **eframe** (`egui`) and **rio-vt**.

---

## 1. Design Vision & Philosophy

Rovik follows **standard, predictable desktop UI conventions** built for high-density engineering workflows:

* **Project-First Context:** Every resource belongs to a Project (e.g., `E-Commerce Prod`, `Staging Env`). Switching projects isolates credentials, terminals, tunnels, and clusters without tab pollution.
* **Unified Workspace:** Terminal sessions, dual-pane SFTP browsers, and Kubernetes dashboards coexist in standard resizable split panes and tabs.
* **Dual-Head Parity:** The CLI (`rovik`) and GUI share the exact same configuration, project schema, keybindings, and Rust core (`rovik-core`).
* **Consistent Geometry:** All spacing, sizing, and radii adhere strictly to a **4px base grid** and standard desktop control heights.
* **Native Immediate-Mode Rendering:** Powered by `eframe` / `egui` for zero-webview overhead, fast startup, and deterministic frame rendering, paired with `rio-vt` for accurate terminal emulation that reflows wrapped text when the grid resizes.

---

## 2. Spacing, Sizing & Layout Tokens

Rovik uses a strict **4px spatial grid**. Every spacing, height, radius, and
padding value in the GUI chrome comes from `crates/rovik-gui/src/design.rs`;
UI code references those tokens instead of literal pixel values. Terminal
measurement constants such as cursor width and underline offset stay named in
`crates/rovik-gui/src/terminal/`.

### 2.1 Spacing Scale

| Token | Value | `egui` Usage | Usage |
| :--- | :--- | :--- | :--- |
| **`space-1`** | `4px` | `ui.add_space(4.0)`, `item_spacing.y` | Icon-to-label gap, inline badge padding, tight vertical stacking |
| **`space-2`** | `8px` | Default `item_spacing.x`, `Frame::margin(8)` | Gap between controls, body padding of island panels |
| **`space-3`** | `12px` | `Frame::margin(12)` | Toolbar and status bar horizontal padding, pane header padding, inspector body padding |
| **`space-4`** | `16px` | `Frame::margin(16)` | Settings and prompt dialog padding, empty-state stack gap, major section spacing |
| **`space-6`** | `24px` | `ui.add_space(24.0)` | Major section separation |

Global `egui` spacing is derived from the same tokens:

- `item_spacing = (8, 4)`.
- `button_padding = (12, 4)`.
- `interact_size.y = 28`.
- `window_margin = 16`.
- Floating scrollbars are `8px` wide.

### 2.2 Standard Component Geometry

| Component | Height / Size | Border Radius | Padding / Notes |
| :--- | :--- | :--- | :--- |
| **Top toolbar** | `40px` | `0` (flush) | `12px` horizontal padding |
| **Project rail** | `56px` fixed width | Project tile `8px` | `36x36px` project tile, `36x36px` tool button hit areas with `20px` icons |
| **Tab strip** | `40px` | Tab pill `8px` | `8px` strip padding, `32px` pills with `12px` horizontal padding |
| **Tab close button** | `20px` | `4px` | Always visible on the active tab, revealed on hover for inactive tabs |
| **Tool window header** | `40px` | `0` | Action icon buttons `28x28px` |
| **Pane header** | `36px` | `0` | Status dot, target, protocol label, action buttons |
| **Status bar** | `24px` | `0` | `12px` horizontal padding, `11px` muted text |
| **Standard button** | `28px` | `6px` | `12px` horizontal padding |
| **Compact / icon button** | `24px` | `4px` | `4px` padding |
| **Text input** | `28px` | `6px` | `8px` horizontal padding |
| **Host / tree row** | `28px` | `4px` | `8px` horizontal padding |
| **Badge / pill** | `20px` | Fully rounded | `8px` horizontal padding |
| **Settings window** | `400px` default width, `320px` minimum | `8px` | `16px` margin |
| **Prompt dialog** | `380px` minimum, `520px` maximum width | `8px` | `16px` padding |
| **Main window** | `1200x800px` default, `720x480px` minimum | Square outer corners | Borderless custom chrome on Windows/Linux, native decorated frame on macOS |

Additional line and icon tokens:

- Hairline borders and dividers: `1px`.
- Focus ring: `1px` stroke offset `1px` outside the control.
- Status dot: `8px` diameter.
- Line icons: `16px`, `20px`, and `24px` with a `1px` stroke.
- Terminal viewport padding: `12px`.
- Split divider: `1px` wide with an `8px` invisible drag handle.
- Workspace minimum width: `480px`.

### 2.3 Panel Geometry

| Panel | Default | Min / Max |
| :--- | :--- | :--- |
| **Project rail** | `56px` fixed | `56px / 56px` |
| **Project navigator island** | `240px` | `200px / 360px` |
| **Context inspector island** | `260px` | `220px / 380px` |
| **Central workspace** | Remaining width | `480px` minimum |

Navigator and inspector islands sit on the canvas with a `4px` gutter around
the island. Their `1px` border and rounded corners are drawn inside the
`SidePanel` width.

---

## 3. Visual Identity & Theme Tokens

### 3.1 Color Palette (JetBrains New UI Islands, Dark)

The default Rovik Dark palette is JetBrains New UI Islands dark:

| Token | Hex | Purpose |
| :--- | :--- | :--- |
| **`bg-base`** | `#1E1F22` | Window canvas, workspace, tab strip, toolbar, rail, status bar, terminal background |
| **`bg-panel`** | `#2B2D30` | Navigator and inspector islands, modals, settings window |
| **`bg-hover`** | `#393B40` | Hovered rows, tabs, buttons, and inputs |
| **`bg-selected`** | `#2E436E` | Selected rows, active tab, selected rail tool button |
| **`bg-pressed`** | `#43454A` | Pressed buttons and rows |
| **`border-subtle`** | `#393B40` | Inputs, buttons, island outlines, pane headers, split divider |
| **`border-focus`** / **`accent-blue`** | `#3574F0` | Focus rings, primary buttons, active indicators |
| **`text-primary`** | `#DFE1E5` | Primary text and active labels |
| **`text-secondary`** | `#B4B8BF` | Inactive tabs and secondary labels |
| **`text-muted`** | `#868A91` | Metadata, section captions, placeholders, idle states |
| **`accent-ssh`** | `#22C55E` | SSH and connected status |
| **`accent-k8s`** | `#38BDF8` | Kubernetes protocol |
| **`accent-sftp`** | `#A855F7` | SFTP protocol |
| **`accent-warn`** | `#F59E0B` | Connecting and pending states |
| **`accent-alert`** | `#EF4444` | Errors, failed states, destructive actions |

Some state colors are derived from the active palette with `mix_rgb` rather
than stored as fixed hex values:

- **Pressed:** `5%` text mixed into `hover`.
- **Secondary text:** `22%` surface mixed into `text`.
- **Muted text:** `46%` surface mixed into `text`.
- **Disabled text:** `60%` surface mixed into `text`.

The editable `Palette` stores `surface`, `panel`, `border`, `hover`, `text`,
`accent`, `danger`, `terminal_fg`, `terminal_bg`, `cursor`, `selection`, and
the 16 ANSI colors. New fields use `#[serde(default)]` so older stored settings
load. Built-in presets (Rovik Dark, Graphite, Solarized Light, High Contrast)
define their own chrome values and refresh from their preset on startup.
Custom palettes keep their stored values. The startup refresh migrates an old
Standard Slate Rovik Dark palette to JetBrains New UI Dark.

Protocol accents (`accent-ssh`, `accent-k8s`, `accent-sftp`, `accent-warn`)
remain fixed semantic colors. `alert` follows `palette.danger`. Primary
buttons and focus rings use `palette.accent`; destructive actions use
`palette.danger`. With the default palette these are `#3574F0` and `#EF4444`.
The Accent and Danger pickers in Settings therefore stay effective.

### 3.2 Typography

Rovik bundles static OFL font files in `crates/rovik-gui/assets/fonts/` and
loads them once at startup. UI text uses Inter; terminal text uses JetBrains
Mono.

- **UI families:** `FontFamily::Proportional` uses Inter Regular. Named
  families `"Inter Medium"` and `"Inter SemiBold"` select weights 500 and 600,
  falling back to Inter Regular. Egui's bundled emoji fonts stay appended as
  fallback for symbols outside Latin.
- **Terminal families:** `FontFamily::Monospace` uses JetBrains Mono Regular.
  Bold terminal cells switch to the `"JetBrains Mono Bold"` family.
- **Font assets:** `Inter-Regular.ttf`, `Inter-Medium.ttf`,
  `Inter-SemiBold.ttf`, `JetBrainsMono-Regular.ttf`, and
  `JetBrainsMono-Bold.ttf`, with `OFL-Inter.txt` and
  `OFL-JetBrainsMono.txt` alongside them.

| Role | Font | Size / Weight |
| :--- | :--- | :--- |
| Tool window and section titles | Inter SemiBold | `13px / 600` |
| Body text, host rows, inspector values | Inter Regular | `12px / 400` |
| Buttons, active tabs, pane targets | Inter Medium | `12px / 500` |
| Captions, badges, metadata, status bar | Inter Regular / Medium | `11px / 400` or `500` |
| Terminal output | JetBrains Mono | `13px / 400`, bold cells `13px / 700` |

`RichText::strong()` alone does not switch font weight in egui. Code chooses
the named family through `theme::font_medium` and `theme::font_semibold`.
The terminal default font size is `13px` with line height `1.25`. Settings
clamp font size to `8..=32`, line height to `1.0..=2.0`, and scrollback to
`100..=100000`.

### 3.3 egui Visuals Mapping

`Palette::to_visuals` derives the standard egui style from the active palette:

- `panel_fill = surface`, `window_fill = panel`,
  `window_stroke = 1px border`, `window_corner_radius = 8`, with subtle window
  and popup shadows.
- `extreme_bg_color = surface`, `text_edit_bg_color = surface`.
- `faint_bg_color` and `code_bg_color` are mixed from `surface` and `text`.
- `selection` uses the palette selection fill with a `1px` accent stroke.
- Widgets use `6px` corner radius, zero hover expansion, `1px` border strokes,
  `hover` fill on hover, derived pressed fill on press, accent stroke on focus,
  and muted disabled text.
- Floating scrollbars are `8px` wide with a hover-colored thumb.

Because light presets use the same mapping, Solarized Light stays readable
without separate chrome styles.

### 3.4 Icons

Line icons use [Lucide](https://lucide.dev) SVG glyphs baked at compile time
with `stroke="#fff"`. Each icon is rendered through `egui::Image` with a tint
multiply, so the caller's color tint is applied at paint time.
`egui_extras`' SVG loader (powered by `resvg`) rasterizes each glyph
pixel-perfectly at `pixels_per_point`-scaled resolution, so icons stay crisp
on high-DPI displays while filling their container rect. Glyphs are designed
on a 24x24 viewBox with `stroke-width="1.5"` and round caps/joins. No icon
font or external image asset is needed beyond the `egui_extras` `svg` feature.

The icon set covers project/folder, terminal, host/server, chevron right and
down, plus, close, settings, lock, search, split, copy, reload, panel-left,
panel-right, hide (eye-off), minimize, maximize, restore, dot, spinner,
alert, rename, and delete. Status dots are painted directly as `8px` circles.
Protocol badges are painter-drawn pills, not buttons. Tests check that every
icon has non-empty SVG markup and a unique image-loader URI.

---

## 4. Standard UI Layout & Architecture

Rovik keeps its conventional **4-column desktop workspace**, restyled as
JetBrains New UI Islands. The toolbar, rail, tab strip, workspace, and status
bar share the `bg-base` canvas. The navigator and inspector are rounded
`bg-panel` islands inset `4px` from the canvas with a `1px` `border-subtle`
outline. The central workspace is not an island.

```text
┌───────────────────────────────────────────────────────────────────────────────┐
│ [nav] [folder] Rovik · Default project                            [settings] │ 40px toolbar
├─────┬──────────────────────┬─────────────────────────────────┬────────────────┤
│ [P] │ Project       [rl][x] │ [web-01 x] [web-02 x] [+]       │ Inspector  [x] │ 40px tab strip
│     ├──────────────────────┼─────────────────────────────────┼────────────────┤
│ [n] │ Quick connect [Conn] │ web-01  SSH       [split][copy] │ ACTIVE TAB     │ 36px pane header
│ [i] │ SSH CONFIG           │                                 │ Status         │
│     │ • web-01 (selected)  │  ubuntu@web-01:~$               │ Target         │
│     │   web-02             │                                 │ Dimensions     │
│ [s] │                      │                                 │ PROTOCOLS      │
│ [v] │                      │                                 │ [SSH] [K8S]    │
│     │                      │                                 │ ACTIVE TUNNELS │
├─────┴──────────────────────┴─────────────────────────────────┴────────────────┤
│ ● Connected · web-01                                          80×24 · SSH    │ 24px status bar
└───────────────────────────────────────────────────────────────────────────────┘
```

Legend: `[nav]` toolbar sidebar toggle, `[P]` project tile, `[n]` navigator tool
window, `[i]` inspector tool window, `[s]` settings, `[v]` disabled vault
placeholder, `[rl]` reload, `[x]` hide or close.

### 4.1 Chrome Specifications

| Column | `egui` Container | Default Width | Min / Max | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **1. Project rail** | `SidePanel::left("rovik_rail")` | `56px` fixed | `56px` | `bg-base`. Top `36x36px` rounded project tile with `bg-panel` fill and subtle border, tooltipped with the active project name, then a `1px` separator. The inspector button uses a `36x36px` hit area with a `20px` icon. Selected button uses `bg-selected` and `text-primary`; hover uses `bg-hover`. Settings sits at the bottom, followed by a disabled vault placeholder with a tooltip. Project switching and create/rename/delete live in the navigator island. |
| **2. Navigator island** | `SidePanel::left("rovik_navigator")` | `240px` | `200px / 360px` | Resizable. `bg-base` panel frame with `4px` gutter around a rounded `bg-panel` island. Header is `40px` titled "Project" with reload and hide action buttons (`28x28px`). Body padding is `8px`. |
| **3. Central workspace** | `CentralPanel` | Remaining width | `480px` minimum | `bg-base`, flush with the canvas. Contains the `40px` tab strip, the active pane header, and the padded terminal or split workspace. |
| **4. Inspector island** | `SidePanel::right("rovik_inspector")` | `260px` | `220px / 380px` | Resizable. Same island treatment as the navigator. Header is `40px` titled "Inspector" with a hide action. Body padding is `12px`. |

**Top toolbar** (`40px`, `bg-base`, no border): left sidebar toggle (`28px`
icon button, `bg-selected` while the navigator is open) that shows or hides the
navigator (`Ctrl+B`), then the project widget with a `20px` project icon,
"Rovik" in `13px` semibold, a muted separator, the active project's name in
`12px` secondary text with a chevron icon. Right side has a `28px` settings
icon button that opens the settings window.

On Windows and Linux the window is borderless (`with_decorations(false)`) and
the toolbar acts as the native OS title bar: dragging an empty strip moves the
window (`ViewportCommand::StartDrag`), double-clicking it maximizes/restores,
and the right edge carries custom minimize/maximize/restore/close buttons.
macOS keeps its native decorated titlebar, so those controls are hidden there.
The window always starts as a normal resizable `1200x800` window: stale
persisted maximize/fullscreen or non-resizable entries are ignored, and the
borderless window exposes `8px` foreground resize hit areas on all four edges
and corners (skipped while maximized or fullscreen). Each edge is its own
area so the rest of the window remains clickable through to the terminal and
panels.

**Navigator island:** below the header, body padding is `8px`. At the top is
a project selector combo listing all projects; beside it are compact icon
buttons to create, rename, and delete the active project. New project opens a
DataGrip-style modal dialog with Name and optional Password fields; rename
keeps an inline Save/Cancel form; deleting asks for inline confirmation noting
that the project's saved connections are removed too. An inventory error or
lock renders as alert-colored text.

The "Quick connect" label sits above a `28px` text input with `bg-base` fill,
`6px` radius, `1px` border, and an accent focus ring. Its placeholder is
`user@host[:port]`. A primary accent Connect button sizes to its label and is
disabled while the field is empty or authentication settings are invalid. Enter
in the field submits. Below it, the **Authentication** section has a combo in
this order: Auto, Public key, Password, Keyboard-interactive. Auto shows a
note that keys, password, and keyboard-interactive prompts are tried in order.
Public key shows a private key path field (placeholder `agent / config /
default keys`) and an optional OpenSSH certificate path field; a blank key
falls back to ssh-agent, SSH config identities, and default keys. Password
shows a masked input whose blank value falls back to the modal password prompt
and notes that the password stays in memory and clears after connecting.
Keyboard-interactive notes that server prompts open in a dialog while
connecting. Invalid combinations, such as a certificate without a key, render
an alert-colored error.

Below that, the **Connections** section lists saved connections for the active
project. The header has a New connection button that opens a connection-type
picker dialog (SSH, Docker, SFTP); only SSH is implemented, choosing it opens
the centered connection dialog with Name, Host, User, Port, and Authentication
fields. Each row has connect, edit (which opens the same dialog prefilled),
and delete actions, with delete using inline confirmation. New/Edit dialog
validation rejects an empty name or host, an out-of-range port, and a
certificate path without a key path. Password and keyboard-interactive saved
connections never store secrets and prompt on connect. Rows show a status dot
(green connected, amber connecting, muted idle), are `28px` tall with `4px`
radius and `8px` horizontal padding, highlight on hover, and use `bg-selected`
when their target matches the active tab. Empty projects show muted helper text.

Finally, the `SSH CONFIG` caption uses `11px` muted uppercase text. Host rows
are `28px` tall with `4px` radius and `8px` horizontal padding. Each row shows
a status dot (green connected, amber connecting, muted idle), the alias in
`12px` text, a hover tooltip, `bg-hover` on hover, and `bg-selected` when the
row matches the active tab target. Config errors render as alert-colored text.
An empty config list uses muted helper text. Quick connect and SSH config rows
use the authentication settings currently selected above; saved connections
use their own saved non-secret authentication mode.

The inventory file is encrypted at rest per
`docs/superpowers/specs/2026-12-28-encrypted-inventory-store-design.md`: the
inventory document is sealed with AES-256-GCM under a key held in the OS
keychain by default, or derived from a master password with Argon2id when the
keychain is unavailable. When keychain-backed it unlocks transparently;
otherwise the app opens a master-password setup or unlock dialog on first
launch. While locked, project and connection management is disabled with an
"Unlock inventory" action; quick connect, authentication, and SSH config rows
remain usable because they do not touch the inventory. Lost keys are not
recovered in this iteration; a lockout is permanent.

Each project can carry an optional password stored as an Argon2id hash. When a
project has a password, the select-project dialog prompts for it before
opening; wrong passwords are rejected without revealing the project contents.

On startup, if "open last project on startup" is enabled and a last project
exists, the app opens it directly. Otherwise the select-project screen shows
first, listing all projects (locked ones marked with a lock icon) with Open
and New project actions.

**Tab strip** (`40px`): tab pills are `32px` tall with `8px` radius and `12px`
horizontal padding. The active tab uses `bg-selected`, `text-primary`, a `12px`
Medium label, a status dot, and an always-visible `20px` close button. Inactive
tabs are transparent with `text-secondary` text, `bg-hover` on hover, and a
close button revealed on hover. A tab shows only the target name and a
status-colored dot. Connection state lives in the tooltip, inspector, and
status bar. A `28px` plus icon button follows the last tab and focuses quick
connect. There is no separator line between tabs. A tab can be dragged onto any
pane to place it there, and clicking a tab swaps it into the focused pane.

**Workspace and pane header:** the workspace is a tmux-style binary tree of
panes. Every pane has a `36px` header showing a status dot, the target in `12px`
Medium, and "SSH" in `11px` muted text, plus right-side icon buttons to split
the pane, copy the screen text, and (on non-root panes) close the pane. Splitting
a pane (`Ctrl+D` left/right, `Ctrl+Shift+D` top/bottom, or its header button)
turns it into two panes with no limit on depth, so the workspace grows beyond
two panes. A new connection lands in an empty pane or splits the focused pane to
make room. The focused pane is outlined in `border-focus` when more than one pane
is visible. Dragging a tab pill onto a pane swaps it into that pane; the target
pane highlights in `border-focus` while a tab hovers over it. Each `1px` divider
highlights in `border-focus` while dragged and resizes its two panes along its
axis. An empty pane shows a centered icon and "Drop a tab here" / "No tab in this
pane" muted text. The terminal viewport paints inside a `12px` padded rect; grid
size is recalculated from the pane's size every frame, so terminals follow window
and divider resizes. Right-clicking the workspace opens a text-row context menu
with New tab, Split right, Split down, Close split (hidden while only one pane is
visible), and Copy screen text.

**Inspector island:** sections use `11px` muted uppercase captions. `ACTIVE
TAB` shows Status (colored dot plus label), Target, and Dimensions
(`cols x rows`). `PROTOCOLS` shows non-interactive pill badges `[SSH]`,
`[K8S]`, and `[SFTP]` with tinted backgrounds from the protocol accent mixed
with `bg-panel`. SSH is accented only when connected and muted otherwise. K8S
and SFTP stay accented as available protocols. `ACTIVE TUNNELS` shows a
compact muted inline message with an icon. With no active tab the inspector
shows the centered empty state.

**Status bar** (`24px`, `bg-base`): left side shows the active tab status dot
and text (`Connected · target`) or `No active connection`. Right side shows
`cols x rows · SSH` when a tab is active. Text is `11px` muted.

**Empty and loading states:** the workspace empty state is a centered stack
with `16px` gaps: `24px` line icon, `13px` semibold heading, `12px` secondary
helper text, and one primary accent button. The button opens the navigator if
it is hidden and requests focus on the quick connect field. The split secondary
pane keeps an icon and muted text only. While connecting, the workspace shows a
spinner with the target. The current GUI implements only the SSH terminal pane.
SFTP and Kubernetes panes are planned protocol surfaces and are not present.

### 4.2 Settings Window and Prompt Dialog

**Settings window:** an egui `Window` styled as a JetBrains dialog with
`bg-panel` fill, `1px` border, `8px` corner radius, `16px` margin, `400px`
default width, and `320px` minimum width. The window title replaces the old
duplicate inner heading. Section captions are `11px` muted uppercase text.
Controls use token spacing and the shared button styles.

The color grid exposes Surface, Panel, Border, Hover, Selection, Text, Accent,
Danger, Terminal fg, Terminal bg, and Cursor swatches, followed by the 16 ANSI
color grid. Editing any swatch marks the palette as Custom. Terminal settings
cover font size, line height, scrollback lines (applied to newly opened tabs),
cursor style, and cursor blink. Reset is destructive: it opens an inline
confirmation with Cancel on the left and a red Confirm on the right before
reset runs.

**Prompt dialog:** uses `egui::Modal` with `16px` padding, `8px` radius, a
`13px` semibold title, `28px` inputs, accent primary actions (Connect, Unlock,
Continue), and a neutral Cancel button to the left of the primary action.
Host-key confirmation uses a red destructive confirm button. Enter submits
from the focused field, and Escape or a backdrop click cancels. The prompt
queue, worker bridge, and SSH handshake behavior are unchanged.

---

## 5. Standard States & Interaction Patterns

1. **Interactive states:** every clickable control defines default, hover
   (`bg-hover`), pressed (`bg-pressed`), selected (`bg-selected`), disabled
   (muted text, no hover response), and keyboard focus (`1px` accent ring with
   a `1px` offset). Shared helpers in `crates/rovik-gui/src/widgets/` paint
   buttons, icon buttons, tabs, inputs, badges, captions, and empty states from
   the same tokens.
2. **Keyboard shortcuts:** global shortcuts fire only when the terminal does not
   hold focus. `terminal_view` reports focus in `TerminalResponse` and the app
   stores it for the next frame.
   * `Cmd/Ctrl + B`: toggle the project navigator.
   * `Cmd/Ctrl + I`: toggle the context inspector.
   * `Cmd/Ctrl + W`: close the active tab.
   * `Cmd/Ctrl + D`: split the focused pane left/right.
   * `Cmd/Ctrl + Shift + D`: split the focused pane top/bottom.
   * While the terminal is focused, keystrokes (including `Ctrl+W`) go to the
     remote shell. Enter submits quick connect and prompt inputs.
   * A fuzzy quick-open launcher is not implemented.
3. **Empty, loading, and status feedback:** the workspace empty state is a
   centered stack with `16px` gaps, a `24px` line icon, a `13px` semibold
   heading, `12px` secondary helper text, and one primary action. The inspector
   empty state reuses the centered stack without an action. The split secondary
   pane shows an icon and muted text only. Connecting tabs show a spinner and
   target in the workspace, an amber dot in host rows and tabs, and
   `Connecting` in the inspector and status bar. Terminal failures render alert
   text; closed tabs use muted status.
4. **Destructive actions:** settings reset opens an inline confirmation with
   Cancel left and red Confirm right. Prompt confirmations for trusting an
   unknown host key use a red destructive button and a neutral Reject button.
   Deleting a project (including its saved connections) or a saved connection
   in the navigator also uses an inline confirmation with Cancel and a red
   Delete button. Cancelling returns without mutating state.

---

## 6. CLI Design & Design Unification

The CLI (`rovik`) mirrors the GUI's project model, terminology, and protocol color coding:

```bash
rovik --project "E-Commerce Prod" [command]
```

### 6.1 Common Commands

```bash
# Project management
rovik project list
rovik project switch "E-Commerce Prod"

# Resource connections (active project scope)
rovik connect web-01.prod
rovik sftp browse assets-nas
rovik k8s pods --cluster k8s-prod-cluster --namespace default
rovik tunnel up db-tunnel
```

### 6.2 Output Conventions

* **Interactive TUI (`ratatui`):** Running `rovik` with no arguments (or `--interactive`) launches a terminal dashboard mirroring the 4-column mental model.
* **Protocol Badges:**
  * `[SSH]` in Green (`#22C55E`)
  * `[K8S]` in Cyan (`#38BDF8`)
  * `[SFTP]` in Purple (`#A855F7`)

---

## 7. Rust Architecture Overview

```text
┌──────────────────────────────────────────────────────────────────┐
│                            Rovik App                             │
└────────────────────────────────┬─────────────────────────────────┘
                                 │
           ┌─────────────────────┴─────────────────────┐
           ▼                                           ▼
┌─────────────────────────┐                 ┌──────────────────────┐
│  rovik-gui (eframe)     │                 │  rovik-cli (Clap)    │
│  - egui Multi-tab UI    │                 │  - POSIX Commands    │
│  - rio-vt Terminal Grid │                 │  - Ratatui Dashboard │
│  - Drag-and-Drop SFTP   │                 │  - Direct Connect    │
└──────────┬──────────────┘                 └──────────┬───────────┘
           │                                           │
           └─────────────────────┬─────────────────────┘
                                 │
                                 ▼
┌──────────────────────────────────────────────────────────────────┐
│                          rovik-core                              │
│  - SSH / SFTP Engine (russh / sftp-client)                       │
│  - Kubernetes Client (kube-rs)                                   │
│  - Tunnel Daemon (tokio)                                         │
│  - Plaintext keyring stub (no secrets stored yet)                │
└──────────────────────────────────────────────────────────────────┘
```