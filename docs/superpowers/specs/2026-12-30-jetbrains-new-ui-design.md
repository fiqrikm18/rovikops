# Rovik GUI — JetBrains New UI Redesign

Date: 2026-12-30
Status: proposed

## Intent

Restyle `rovik-gui` from the current dark-slate workspace into a
JetBrains New UI-style desktop IDE. The goal is a compact, cross-platform,
tool-window-driven interface: dark graphite panels, a blue accent, a left
tool-window stripe, editor-like tabs and breadcrumbs, a bottom tool window
for jobs, and a quiet status bar. Functionality and architecture stay the
same; this is a visual and chrome restructure inside `rovik-gui`.

The user picked JetBrains New UI over Xcode dark because it is
platform-neutral (Rovik runs on Windows too), already matches the bundled
JetBrains Mono data font, and maps naturally onto Rovik's existing
sidebar/tabs/panes/jobs/status layout.

## Goals

- Adopt JetBrains New UI dark tokens: `#1E1F22` editor/window canvas,
  `#2B2D30` panels and toolbars, `#393B40` hover/borders, `#43454A`
  pressed/secondary controls, `#3574F0` accent, `#DFE1E5` text.
- Add the defining JetBrains chrome:
  - compact 40 px main toolbar with project context and a dark search-style
    command trigger;
  - 32 px left tool-window stripe (Connections / SSH Config / Workflows)
    that switches the active sidebar tool window;
  - 36 px editor tab strip with a blue active-tab indicator;
  - compact pane title/breadcrumb bars and hairline pane gutters;
  - Jobs styled as a bottom tool window with a count badge and icon-only
    clear/collapse controls;
  - 24 px status bar on the panel surface.
- Restyle all overlays and supporting windows consistently: command palette
  as a Search Everywhere-style popup, dialogs, launcher, and connection
  wizard.
- Keep every existing interaction: drag-resize sidebar (now including the
  stripe width), tooltips and shortcut hints, keyboard shortcuts, terminal
  sizing/probe, pane split/zoom/resize, jobs log, and layout persistence.
- Keep the current bundled fonts (IBM Plex Sans for UI, JetBrains Mono for
  data/terminal) and the Lucide icon font. No new dependencies or font
  assets.

## Non-goals

- No new product features: no project switcher menu, settings window,
  right-hand inspector, terminal emulator changes, SFTP/Docker/etc., or
  light theme.
- No new keyboard shortcuts or tool-window hide/show behavior.
- No new crates, dependencies, or edits outside `rovik-gui` plus docs.
- No changes to SSH, store, terminal emulation, pane-tree, or layout-file
  format semantics (other than the existing `sidebar_width` meaning).

## Anti-goals

- No dead controls (no decorative hamburger, fake run dropdown, or
  non-working chevron just to imitate JetBrains).
- No emoji or raw Unicode symbols as icons; all icons stay Lucide glyphs.
- No more than one accent color; destructive actions stay danger-tinted.
- No duplicate parallel style systems: all views use the shared tokens and
  style functions in `ui::theme` / `ui::widgets`.

## Constraints

- Rust + iced 0.14; Rust 2024 edition; workspace gates: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo build --workspace`.
- `unsafe_code` denied; `missing_docs` warns on public items.
- JetBrains' UI font is Inter; bundling it would add an asset and license.
  IBM Plex Sans is already bundled and close enough, so it stays. JetBrains
  Mono is already bundled.
- iced has no ellipsis wrapping; keep the existing pixel/character-budget
  truncation helpers for single-line chrome.

## Approaches considered

| Option | Verdict |
| --- | --- |
| Full JetBrains New UI chrome (palette + tool-window stripe + compact toolbar/tabs/editor/bottom tool window) | **Chosen.** Delivers the recognizable New UI layout rather than only recoloring. |
| Palette-only reskin on the existing layout | Rejected. Cheap, but the current stacked collapsible sidebar and 44 px toolbar still read as a generic dashboard. |
| Xcode dark | Rejected by the user. macOS-specific translucency/SF Pro cannot be reproduced faithfully cross-platform. |

## Design

### Palette tokens (`ui/theme.rs`)

| Token | Value | Use |
| --- | --- | --- |
| `BACKGROUND` | `#1E1F22` | Editor/terminal canvas, tool-window stripe, input wells |
| `SURFACE` | `#2B2D30` | Toolbar, sidebar panel, tab strip, bottom tool window, status bar, dialogs |
| `SURFACE_HOVER` | `#393B40` | Hovered rows/buttons/tabs, borders |
| `SURFACE_RAISED` | `#43454A` | Pressed controls, secondary buttons, strong borders |
| `SURFACE_INPUT` | `#1E1F22` | Inputs/keycaps; separated by `BORDER_STRONG` |
| `BORDER` | `#393B40` | Hairlines and dividers |
| `BORDER_STRONG` | `#43454A` | Inputs, card/modal edges, secondary buttons |
| `TEXT` | `#DFE1E5` | Primary text |
| `TEXT_MUTED` | `#9DA0A8` | Secondary text, inactive tabs, icons |
| `TEXT_FAINT` | `#6F737A` | Placeholders, disabled text, empty hints |
| `ACCENT` | `#3574F0` | Focus, selection/active indicators, primary button |
| `ACCENT_HOVER` | `#3D78F2` | Primary button hover |
| `ACCENT_PRESSED` | `#2C5FD0` | Primary button pressed |
| `SELECTION` | `#2E436E` | Selected list/row/tab-list highlight |
| `SUCCESS` / `WARNING` / `DANGER` | `#57965C` / `#E2A03F` / `#DB5C5C` | Status, env tags, errors |

- `ACCENT_DEEP` is replaced by `ACCENT` for primary fills; remove unused
  tokens rather than leave aliases.
- Dialog/palette shadow: soft black offset `(0, 8)`, blur `24 px`,
  alpha `0.45`.
- Terminal: keep the ANSI-16 palette, but align `TERM_BACKGROUND` to
  `#1E1F22`, `TERM_FOREGROUND` to `#DFE1E5`, and cursor to `#DFE1E5`.
- Radii: `RADIUS_XS = 2` (badges/keycaps), `RADIUS_SM = 4`
  (buttons/inputs/tabs/rows/tooltips), `RADIUS_MD = 6` (cards/modals/panels),
  `RADIUS_FULL = 999` (status pill only where useful).
- Spacing stays 4/8/12/16/24.
- Sizes: `TOP_BAR_HEIGHT = 40`, `TOOL_WINDOW_STRIPE_WIDTH = 32`,
  `TAB_BAR_HEIGHT = 36`, `PANE_TITLE_HEIGHT = 30`,
  `STATUS_BAR_HEIGHT = 24`, `DRAWER_HEIGHT = 180`,
  `DRAWER_COLLAPSED_HEIGHT = 28`, `TOOLBAR_BUTTON = 28`,
  `COMPACT_BUTTON = 24`, `PANE_SPACING = 1` (hairline gutter; resize hit
  area remains `spacing + 6`). Sidebar width keeps default `280`, range
  `240..=360`, and now means total left tool-window width including the
  32 px stripe.

### Typography

- UI face: IBM Plex Sans (existing weights). Mono: JetBrains Mono.
- Scale: 14-15 px semibold dialog titles; 13 px primary labels/body;
  12 px controls, tabs, tool-window titles; 11 px status/captions;
  10 px keycaps/mono metadata. Keep terminal at 14 px / 19 px line height.

### Project window (`ui/project.rs`)

```text
+--------------------------------------------------------------+
| [layers] AAA  Workspace        [+] [window] [Q commands Ctrl+K] |  40 px toolbar
+------+-------------------------------------------------------+
| [>]  | Connections                              [+]         |  tool window
| [o]  |  * Kebuli SSH                                       |  stripe (32)
| [~]  |    root@103.163.184.35:22                            |
|      |                                                      |
|      +---------- 1 px resizable divider --------------------+
|      | Terminal 1 x  +                                      |  36 px tabs
|      | [status] root@103.163.184.35:22     [split][zoom][x] |  30 px bar
|      | +---------------------------------------------------+|
|      | | terminal / empty pane body                        ||
|      | +---------------------------------------------------+|
+------+-------------------------------------------------------+
| ^ Jobs  0 live                                     [clear]  |  28 px header
+--------------------------------------------------------------+
| * 0 connected                              Ctrl+K commands   |  24 px status
+--------------------------------------------------------------+
```

- **Toolbar**: `SURFACE` bg, bottom hairline. Left: Layers icon, truncated
  project name (13 px medium), muted "Workspace". Right: icon-only New
  connection and Move tab to window (28 px, hover `SURFACE_HOVER`), 1 px
  divider, command trigger styled as a dark editor input (`BACKGROUND` fill,
  `BORDER_STRONG` hairline, search icon, "Commands", `Ctrl+K` hint, width
  ~200 px). No decorative hamburger or run widget.
- **Left tool-window stripe**: 32 px column on the far left, `BACKGROUND`
  fill, right hairline. Three 32x32 icon buttons: Connections (`Server`),
  SSH Config (`Terminal`), Workflows (`Workflow`), each with tooltip.
  Active button: `BACKGROUND` fill with 2 px accent left bar and `TEXT`
  icon; inactive: muted icon, hover `SURFACE_HOVER`; focusable/disabled
  semantics from shared button helper.
- **Sidebar panel**: total width = existing `sidebar_width`; remaining
  width is the active tool window content, `SURFACE` fill, scrollable.
  - Header row (~32 px) with active tool-window title (12 px medium) and
    icon-only `+` for Connections only; bottom hairline.
  - One section visible at a time: Connections rows (two-line, env dot,
    name, mono target, truncated by live width), SSH Config alias rows
    (mono, terminal icon), Workflows placeholder.
  - Row states: hover `SURFACE_HOVER`, selected `SELECTION` with `TEXT`,
    padding 6/8. Selection action strip (edit/delete) appears only in the
    Connections tool window when a connection is selected.
  - Resize handle stays 3 px strip at the panel's right edge; dragging
    changes total `sidebar_width`, clamps 240..=360, persists on release,
    and reflows text budgets. Text budget subtracts stripe + panel padding.
  - Empty sidebar sections are not shown elsewhere; each tool window shows
    its own muted hint.
- **Tabs**: 36 px strip on `SURFACE`. Tabs ~32 px tall, 4 px top radii,
  inactive text muted, hover `SURFACE_HOVER`; active tab uses `BACKGROUND`
  fill, `TEXT` text, and a 2 px accent bottom indicator. Close button
  20x20 icon-only with tooltip; pinned 24 px new-tab button at right.
  Horizontal scroll strip with hidden scrollbar.
- **Pane grid** (`ui/panes.rs`): viewport background `BACKGROUND`; 1 px
  hairline gutter (grid background = `BORDER`); title bar 30 px on
  `SURFACE` with bottom hairline, status icon, name, mono target, and
  icon-only split/zoom/close controls (24 px). Focused pane body gets a
  1 px `ACCENT` border; unfocused uses `BORDER`. Empty/disconnected pane:
  centered 40x40 rounded badge (`SURFACE`, `BORDER_STRONG`), title 14 px
  semibold, mono target, muted hint, single primary Connect button
  (`ACCENT`, hover/pressed states, white medium label, 4 px radius).
- **Terminal pane** (`ui/terminal.rs`): flush clipped grid on
  `BACKGROUND`; same cell probe; current footer becomes a 24 px `SURFACE`
  strip with top hairline, status icon/text, and icon-only Retry/Close
  buttons with tooltips. Connecting state uses the same centered badge
  rhythm as empty panes.
- **Jobs bottom tool window**: 28 px header on `SURFACE` with top hairline,
  chevron toggle, "Jobs" label, compact count badge (`BACKGROUND` fill,
  hairline, 2 px radius, mono count; success tint when live > 0), and
  icon-only Clear (disabled at zero jobs, tooltip). Expanded log uses
  `BACKGROUND` fill, scrollable, compact rows (3/12 px padding, job-kind
  icon + 11.5 px wrapping text). No extra bottom stripe; the single tool
  window uses the header.
- **Status bar**: 24 px `SURFACE` with top hairline; left status dot +
  mono `N connected`, save error icon/message; right subtle `Ctrl+K` +
  "for commands"; invisible mono cell-metrics probe stays in place.

### Overlays and secondary windows

- Shared modal chrome (`ui/mod.rs`): backdrop black alpha 0.60, panel
  `SURFACE` with `RADIUS_MD` (6), 1 px `BORDER_STRONG`, soft shadow.
- Dialogs (`ui/dialogs.rs`): 16-24 px padding, header row with Lucide icon
  and 15 px semibold title, hairline divider, host-key details in sunken
  `BACKGROUND` well with `BORDER`, inputs on `BACKGROUND` with
  `BORDER_STRONG` and `ACCENT` focus border, footer buttons right-aligned
  (primary rightmost). Prompt and picker behavior unchanged.
- Command palette (`ui/palette.rs`): Search Everywhere-style 520-560 px
  popup: search input row on `BACKGROUND` with search icon and no extra
  title bar, hairline divider, scrollable action list with leading icon,
  label, muted inline shortcut text, selected row `SELECTION`; empty state
  centered icon badge + muted label; footer hint strip on `BACKGROUND`
  with Lucide arrow keycaps and Esc/Enter hints.
- Launcher (`ui/launcher.rs`): window canvas `BACKGROUND`, centered
  ~520 px card on `SURFACE` with 8 px? — use `RADIUS_MD` (6) and
  `BORDER_STRONG`; project rows as flat list rows with hover/selected
  surface, lock icon tooltip; form fields and buttons use shared tokens.
- Wizard (`ui/wizard.rs`): existing flow unchanged; card sections on
  `SURFACE`, type cards as 4 px radius tiles with hover border and accent
  border when selected, segmented toggles use active blue-tinted fill or
  accent underline, env dots use new semantic colors, error banner danger
  tinted.
- Shared widgets (`ui/widgets.rs`): icon targets stay fixed-size and
  optically centered; text buttons: primary blue, secondary
  `SURFACE_RAISED` + border, ghost transparent → hover `SURFACE_HOVER`;
  disabled uses faint text and muted fill. Tooltips: `SURFACE_RAISED`?
  use `#2B2D30` panel with `BORDER_STRONG`, 11 px label, 6 px padding,
  4 px radius. Keycaps: subtle `BACKGROUND` fill, `BORDER`, mono 10 px.
  Add selected-tool-window button helper; keep shortcut hints in tooltips.

### State and message changes

- Move/define `SidebarSection` in `state.rs` (or keep in `app.rs` but
  expose for state; prefer `state.rs` since `ProjectState` stores it):
  `Connections` (default), `SshConfig`, `Workflows`.
- Replace `ProjectState.sections: SidebarSections` with
  `active_section: SidebarSection`.
- Replace `ProjectMessage::ToggleSection(SidebarSection)` with
  `SelectSection(SidebarSection)`; `update_project` sets `active_section`.
  Remove `SidebarSections` and its `Default` impl.
- No persistence change: active section is per-window UI state and defaults
  to Connections; `SavedWindow::sidebar_width` keeps its meaning (total
  width including stripe) and existing serde default.
- Selection action strip visibility checks both selection and active
  section.
- All existing palette actions/shortcuts, keyboard routing, and bridge
  messages unchanged.

### Files touched

- `crates/rovik-gui/src/ui/theme.rs`: tokens, radii/sizes, styles, terminal
  colors, new tool-window styles.
- `crates/rovik-gui/src/ui/widgets.rs`: button metrics, tooltip/keycap
  styles, selected stripe button helper.
- `crates/rovik-gui/src/ui/project.rs`: toolbar, tool-window stripe +
  switchable panel, tabs, pane shading, bottom Jobs tool window, status bar.
- `crates/rovik-gui/src/ui/panes.rs`, `ui/terminal.rs`: compact editor-like
  pane chrome, 1 px gutters, restyled empty/connecting/footer states.
- `crates/rovik-gui/src/ui/mod.rs`, `ui/dialogs.rs`, `ui/palette.rs`,
  `ui/launcher.rs`, `ui/wizard.rs`: shared modal/popup/forms styling.
- `crates/rovik-gui/src/state.rs`, `app.rs`: active sidebar section state
  and message.
- `crates/rovik-gui/src/ui/icons.rs`: only if a needed Lucide glyph is
  missing; existing Server/Terminal/Workflow/Plus/etc. cover the redesign.
- `docs/ARCHITECTURE.md`: add a decision row recording the JetBrains New
  UI restyle, token palette, tool-window stripe, and no new dependencies.

## Left to the builder

- Exact widget decomposition within each view and any extra shared helper
  needed inside `ui::widgets` (e.g. tool-window header row builder).
- Fine-tuning optical padding/line heights during screenshot review while
  keeping the stated size constants and token palette.
- Whether `icons.rs` needs extra variants beyond the existing glyph set.
- Updating doc comments that describe the old 44 px toolbar / collapsible
  sidebar / 8 px pane spacing.

## Verification

- `cargo fmt --all -- --check`
- `cargo clippy --workspace --all-targets --message-format short -- -D warnings`
- `cargo test --workspace` (existing 201 tests plus any small tests added
  for sidebar section defaults/helpers)
- `cargo build --workspace`
- Launch `target\debug\rovik-gui.exe`, capture a live screenshot, and check:
  icons render as Lucide glyphs (no tofu), fonts load, tool-window stripe
  switches sections, sidebar drag/resize still works and persists,
  tabs/panes/jobs/status use the new surfaces, and stderr stays clean.
