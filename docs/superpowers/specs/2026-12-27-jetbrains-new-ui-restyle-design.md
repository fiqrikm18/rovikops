# Rovik GUI JetBrains New UI restyle

Date: 2026-12-27
Status: approved

## Intent

The current `rovik-gui` window follows the four-column layout and Standard
Slate tokens from `DESIGN.md`, but it still reads as unstyled egui: the
Inter and JetBrains Mono fonts are not loaded, tabs and badges are built
from raw buttons inside frames, icons are text glyphs and emoji, the rail
is not anchored, rows have no proper hover or selected treatment, and the
workspace has no pane toolbar or status bar.

Restyle the GUI after JetBrains New UI (Islands, dark), adapted to Rovik's
four-column workspace and its SSH/SFTP/Kubernetes domain. The result should
feel like a JetBrains product: calm #1E1F22 canvas, #2B2D30 rounded tool
window islands, blue selection and focus, Inter UI text, JetBrains Mono
terminals, line icons, clear tool window headers, underlined or pill tabs,
and a thin status bar. All existing behavior stays intact.

## Goals

- Update `DESIGN.md` and `crates/rovik-gui/src/design.rs` to the JetBrains
  New UI Dark palette, spacing, radii, and component sizes.
- Bundle and load Inter (400, 500, 600) and JetBrains Mono (400, 700) as
  local OFL assets so UI and terminal text do not fall back to egui
  defaults.
- Replace glyph and emoji icons with a small painter-drawn line icon set
  (16 px and 20 px, 1.5 px stroke, currentColor equivalent).
- Compose the window from the New UI chrome: 40 px top toolbar, 56 px tool
  window stripe (rail), navigator island, central workspace with tab pills
  and pane header, inspector island, and 24 px status bar.
- Give every clickable control explicit default, hover, pressed, selected,
  focus, and disabled visuals drawn from tokens.
- Keep the four-column mental model, protocol accents, all SSH behavior,
  prompts, settings persistence, split toggle, and keyboard shortcuts.

## Non-goals

- No new features: no fuzzy quick-open launcher, no project model, no SFTP
  or Kubernetes panes, no snippets, tunnels, or horizontal split. Buttons
  that would have no behavior are not added.
- No new crates or dependencies. Fonts are static assets included with
  `include_bytes!`; icons are painted with egui primitives.
- No custom OS window frame or window controls. The native title bar stays;
  the top toolbar sits inside the client area.
- No redesign of the CLI. Section 6 of `DESIGN.md` stays as is.
- No changes to `rovik-ssh`, `rovik-core`, `rovik-cli`, or the layering.

## Approaches

Chosen: **JetBrains New UI (Islands) dark**, with Rovik's four-column
skeleton, protocol accents, and native window chrome. It matches the
direction the user picked and gives one coherent system for chrome,
typography, icons, and states. `DESIGN.md` is updated because the palette
and some geometry change.

Rejected: **Classic Darcula**. #2B2B2B/#3C3F41 with heavier borders and
toolbar chrome reads as the older IntelliJ look and is denser than needed.

Rejected: **Light restyle on Standard Slate**. Keeping the old palette
would yield a JetBrains-inspired theme rather than the requested
IntelliJ-like UI, and the palette and chrome would keep pulling in
different directions.

## Constraints

- `cargo build --workspace`, `cargo test --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings`, and
  `cargo fmt --all -- --check` must pass.
- `unsafe_code` stays denied; public items keep doc comments.
- UI layout values come from `design.rs`; no new literal pixel values in
  chrome code. Implementation measurements inside terminal painting (cursor
  width, underline offset) remain named constants in `terminal.rs`.
- Layering stays: `rovik-gui` depends only on `rovik-ssh` plus its current
  UI dependencies.
- All behavior in `docs/superpowers/specs/2026-12-25-rovik-gui-ssh-workspace-design.md`
  continues to work.

## Design

### Palette

Replace the Standard Slate palette in `DESIGN.md` section 3.1 and
`design.rs::color` with JetBrains New UI Dark:

| Token | Hex | Use |
| --- | --- | --- |
| `bg-base` | `#1E1F22` | Window canvas, workspace, tab strip, toolbar, rail, status bar, terminal background |
| `bg-panel` | `#2B2D30` | Navigator and inspector islands, active tab, modals |
| `bg-hover` | `#393B40` | Hovered rows, tabs, and buttons |
| `bg-selected` | `#2E436E` | Selected rows, active tab, selected tool window icon |
| `bg-pressed` | `#43454A` | Pressed button and row state |
| `border-subtle` | `#393B40` | Inputs, buttons, island outlines, pane headers, split divider |
| `border-focus` / `accent-blue` | `#3574F0` | Focus rings, primary buttons, active indicators |
| `text-primary` | `#DFE1E5` | Primary text and active labels |
| `text-secondary` | `#B4B8BF` | Inactive tabs, secondary labels |
| `text-muted` | `#868A91` | Metadata, section labels, placeholders |
| `accent-ssh` | `#22C55E` | SSH/connected status |
| `accent-k8s` | `#38BDF8` | Kubernetes protocol |
| `accent-sftp` | `#A855F7` | SFTP protocol |
| `accent-warn` | `#F59E0B` | Connecting/pending states |
| `accent-alert` | `#EF4444` | Errors, failed states, destructive actions |

`Palette` gains `panel`, `border`, and `hover` fields, defaulting to
`bg-panel`, `border-subtle`, and `bg-hover`. `Palette::rovik_dark()` uses
the exact New UI hexes above: `surface = bg-base`, `panel = bg-panel`,
`hover = border = border-subtle`, `text = text-primary`,
`accent = accent-blue`, `danger = accent-alert`, terminal fg
`text-primary`, terminal bg `bg-base`, cursor `text-primary`, and
selection `bg-selected`. Other presets define their own chrome values
(Graphite dark, Solarized Light light, High Contrast), so the active
palette drives all chrome. `bg-pressed`, secondary text, muted text, and
disabled text are derived from `surface`, `text`, and `hover` with
`mix_rgb`: pressed mixes 5% text into hover, secondary mixes 22% surface
into text, muted mixes 46% surface into text, disabled mixes 60% surface
into text. Protocol accents (`accent-ssh`, `accent-k8s`, `accent-sftp`,
`accent-warn`) stay fixed semantic tokens because they encode protocol
identity; `alert` follows `palette.danger`.

Primary buttons and focus rings use `palette.accent`; destructive actions
use `palette.danger`. With the default palette these are `#3574F0` and
`#EF4444`, matching the token table, while the Accent and Danger color
pickers in Settings stay effective.

ANSI palette values stay as they are. Persisted settings use
`#[serde(default)]` on `Palette` so older stored values load. On startup,
settings whose theme is a built-in preset are refreshed from that
preset's current palette; this migrates stored Standard Slate Rovik Dark
values to New UI Dark automatically and also fills the new fields for
stored Graphite, Solarized Light, and High Contrast palettes. Custom
palettes keep their stored values. A pure helper and unit test cover the
legacy Rovik Dark match and migration.

Egui `Visuals` mapping, all from the active palette:

- `panel_fill = surface`, `window_fill = panel`,
  `window_stroke = 1px border`, `window_corner_radius = 8`, subtle
  window and popup shadows.
- `extreme_bg_color = surface`, `text_edit_bg_color = surface`,
  `faint_bg_color` and `code_bg_color` from `mix_rgb`.
- `selection = selection` with `1px accent` stroke.
- Widgets use `corner_radius = 6`, zero expansion, `1px border` strokes,
  `hover` fill on hover, derived pressed fill on press, `accent` stroke
  on focus, and muted disabled text. Remove the 1 px hover expansion from
  the current theme.
- Scrollbars are 8 px wide, floating, with a `hover`-colored thumb.

### Geometry and tokens

Update `DESIGN.md` section 2 and `design.rs` tokens:

- Spacing scale unchanged: 4/8/12/16/24 px, all derived from `GRID = 4`.
- New component tokens: `TOOLBAR_HEIGHT = 40`, `TAB_BAR_HEIGHT = 40`,
  `TAB_HEIGHT = 32`, `TOOL_WINDOW_HEADER_HEIGHT = 40`,
  `PANE_HEADER_HEIGHT = 36`, `STATUS_BAR_HEIGHT = 24`,
  `ISLAND_RADIUS = 8`, `ISLAND_GUTTER = 4`, `TAB_RADIUS = 8`,
  `ICON_SMALL = 16`, `ICON_MEDIUM = 20`, `ICON_LARGE = 24`,
  `ICON_STROKE = 1.5`, `TOOL_WINDOW_ACTION_SIZE = 28`,
  `TAB_CLOSE_SIZE = 20`, `SCROLLBAR_WIDTH = 8`,
  `TERMINAL_PADDING = 12`, `MODAL_WIDTH = 400`, `MODAL_MIN_WIDTH = 320`,
  `DIALOG_MIN_WIDTH = 380`, `DIALOG_MAX_WIDTH = 520`,
  `WINDOW_DEFAULT_WIDTH = 1200`, `WINDOW_DEFAULT_HEIGHT = 800`,
  `WINDOW_MIN_WIDTH = 720`, `WINDOW_MIN_HEIGHT = 480`.
- Existing tokens keep their roles: rail 56 fixed, navigator 240
  (200–360), inspector 260 (220–380), workspace min 480, button 28/6/12,
  compact button 24/4/4, input 28/6/8, tree row 28/4/8, badge 20/pill/8.
- Global egui spacing: `item_spacing = (8, 4)`, button padding `(12, 4)`,
  interact size minimum height 28, window margin 16, scrollbar tokens as
  above.
- All existing literal chrome values are replaced by tokens:
  settings window width, rail project letter size, empty-state icon size,
  navigator Connect button width, settings panel spacing, prompt dialog
  min/max width, and window launch dimensions.

### Fonts

Vendor static font files under `crates/rovik-gui/assets/fonts/` with
their OFL license text:

- `Inter-Regular.ttf`, `Inter-Medium.ttf`, `Inter-SemiBold.ttf`
- `JetBrainsMono-Regular.ttf`, `JetBrainsMono-Bold.ttf`

Load them once in `RovikApp::new` through a small font setup function in
`theme.rs`:

- `FontFamily::Proportional` = Inter Regular, with egui's bundled emoji
  fonts appended as fallback for symbols outside Latin.
- Custom named families `"Inter Medium"` and `"Inter SemiBold"` for labels
  and headings, with Inter Regular fallback.
- `FontFamily::Monospace` = JetBrains Mono Regular; bold terminal cells
  use JetBrains Mono Bold when available.

Text roles: 13 px semibold section and tool window titles, 12 px body and
button labels (Medium for buttons and active tabs), 11 px meta and section
captions, 13 px JetBrains Mono terminal output. RichText `strong()` alone
does not switch weight in egui; helpers choose the named family.

### Chrome layout

```
┌──────────────────────────────────────────────────────────────────────┐
│  Rovik  ·  Default project                          [⚙]              │ 40 px toolbar
├────┬─────────────────────────┬───────────────────────────────────────┤
│ ▣  │ Project             ↻ × │ web-01 ×  web-02 ×  +                 │ 40 px tab strip
│ ▤  │ ┌─────────────────────┐ │ ssh ● web-01               ⧉  ⧉       │ 36 px pane header
│ ⚙  │ │ Quick connect       │ │ ┌───────────────────────────────────┐ │
│    │ └─────────────────────┘ │ │                                   │ │
│    │ SSH CONFIG              │ │  ubuntu@web-01:~$                 │ │ terminal
│    │  ● web-01  (selected)   │ │                                   │ │
│ 🔒 │    web-02               │ └───────────────────────────────────┘ │
├────┴─────────────────────────┴───────────────────────────────────────┤
│ ● Connected · web-01                              80×24 · SSH         │ 24 px status
└──────────────────────────────────────────────────────────────────────┘
```

The navigator and inspector are rounded `bg-panel` islands inset 4 px
from the `bg-base` canvas, outlined with `1px border-subtle`. The rail,
toolbar, tab strip, workspace, and status bar sit on the canvas. The
central workspace is not an island; it shares `bg-base` with the canvas.

**Top toolbar** (`TopBottomPanel::top`, 40 px, `bg-base`, no border):
left project widget with a 20 px project icon, "Rovik" in 13 px
semibold, a muted separator, and "Default project" in 12 px secondary,
with a chevron icon. Right side: settings icon button (28 px) that opens
the settings window. No fake window controls.

**Rail** (`SidePanel::left`, fixed 56 px, `bg-base`): 36×36 rounded 8 px
project icon at the top filled `bg-panel` with border-subtle; below a 1 px
separator, tool window buttons for navigator and inspector (36×36 hit
areas, 20 px icons) whose selected state is `bg-selected` fill with
`text-primary` icon and unselected `text-secondary` with `bg-hover` on
hover. Bottom-anchored utility buttons: settings (same action as toolbar)
and vault placeholder with disabled styling and tooltip. Add-project is
not shown because no project model exists. Icons are painter-drawn.

**Navigator island** (`SidePanel::left`, 240 px, resizable 200–360):
header 40 px titled "Project" in 13 px semibold plus action icon buttons
(reload, hide) at the right; header actions use 28×28 hit areas with
`bg-hover` hover and `border-focus` focus ring. Body padding 8 px:
"Quick connect" field 28 px tall, `bg-base` fill, 6 px radius, 1 px
border-subtle, accent focus ring, placeholder `user@host[:port]`, with a
primary accent-blue Connect button that sizes to its label and is
disabled when empty. Then `SSH CONFIG` caption in 11 px muted uppercase,
followed by 28 px host rows with 4 px radius, 8 px horizontal padding:
status dot icon (green connected, amber connecting, muted idle), alias
in 12 px, hover `bg-hover`, active tab target `bg-selected`, tooltip on
hover, config error as alert-colored text. Empty config message uses
muted text. Enter in the field still connects.

**Tab strip** (40 px, inside the workspace): tab pills 32 px tall,
8 px radius, 12 px horizontal padding. Active tab: `bg-selected`,
`text-primary`, 12 px Medium label, status dot icon, always-visible close
icon button (20 px). Inactive tab: transparent, `text-secondary`, hover
`bg-hover`, close icon visible on hover. Each tab shows only the target
name and a status-colored dot; connection state is in the tooltip,
inspector, and status bar. New-tab `+` icon button 28 px after the last
tab. No separator line between tabs. Closing the active tab still follows
`next_active_after_close`.

**Workspace and pane header**: 36 px pane header above the terminal:
status dot, target in 12 px medium, "SSH" in 11 px muted; right-side
action buttons (Split toggle Ctrl+D, Copy screen text) with tooltips.
Copy uses the existing `copy_text()` and `ctx.copy_text()`. Split keeps
the vertical 1 px divider; dragging it highlights the divider
`border-focus`; the secondary pane keeps its centered empty state. The
terminal widget paints within a 12 px padded rect; grid dimension
calculation subtracts that padding so columns and rows match the visible
area. Terminal background is `bg-base`.

**Inspector island** (260 px, resizable 220–380, `bg-panel`): header
40 px "Inspector" plus hide action. Body padding 12 px. Sections:
"ACTIVE TAB" caption then key/value rows with muted 11 px label and 12 px
value: Status as a colored dot plus text (green connected, amber
connecting, muted closed, alert failed), Target, Dimensions
(`cols×rows`). "PROTOCOLS" caption then three non-interactive pill
badges `[SSH]`, `[K8S]`, `[SFTP]` 20 px tall, fully rounded, 8 px
horizontal padding, tinted background from the protocol accent mixed
with `bg-panel` and accent-colored text; SSH is accented when connected
and muted otherwise, K8S and SFTP stay accented as available protocols.
"ACTIVE TUNNELS" caption then a compact muted inline message with icon,
not the full-page empty state. Empty inspector uses the centered empty
state. No badge is a `Button`.

**Status bar** (`TopBottomPanel::bottom`, 24 px, `bg-base`): left shows
the active tab status dot and text (`Connected · target`, or `No active
connection`); right shows terminal dimensions and `SSH` when a tab is
active. Text 11 px muted.

**Empty state** (workspace with no tabs and split secondary pane):
centered stack with 16 px gaps, 24 px line icon, 13 px semibold heading,
12 px secondary helper, and one primary accent-blue button. The
workspace empty-state button opens the navigator if hidden and requests
focus on the quick connect field. The split secondary pane keeps an icon
and muted text only; no extra primary action is added where none exists.

**Settings window**: egui `Window` styled as a JetBrains dialog:
`bg-panel` fill, 1 px border, 8 px radius, 16 px margin, 400 px
default width (min 320). The inner duplicate "Settings" heading is
removed; the window title serves as the title. Section headers use 11 px
muted uppercase captions instead of accent color; controls use tokens
(4/8 px grid), primary/reset buttons use JetBrains button styles. The
color grid exposes Surface, Panel, Border, Hover, Selection, Text, Accent,
Danger, Terminal fg, Terminal bg, and Cursor swatches alongside the ANSI
grid. The reset action is destructive: it opens an inline confirmation
with Cancel left and a red Confirm right before resetting; the existing
settings behavior is otherwise unchanged.

**Prompt dialog**: keep `egui::Modal`; restyle with tokens: 16 px
padding, 8 px radius, title 13 px semibold, input 28 px, primary
Connect/Unlock/Continue accent blue, Cancel neutral left of the primary
action, danger confirmations with red confirm. Existing prompt behavior
and handshake remain unchanged.

### Icons

New `crates/rovik-gui/src/icons.rs` with an `Icon` enum and a paint
function drawing on a 16×16 reference grid with 1.5 px rounded strokes:
terminal, folder, server/host, chevron-right/down, plus, close, settings,
lock, search, split, copy, reload, panel-left, panel-right, eye-off (hide),
dot (filled), spinner, and alert. Icons are painted by `egui::Painter`
using the provided rect and color, never as text glyphs or emoji. No SVG
loader or icon crate is added. A unit test checks that every icon's path
coordinates stay within the 16×16 reference box.

### Interaction states and focus

- Buttons and rows: default, hover (`bg-hover`), pressed (`bg-pressed`),
  selected (`bg-selected`), disabled (muted text, no hover), focus (1 px
  `border-focus` ring). Focus rings are drawn by the shared widget helpers
  when a response has keyboard focus.
- Helper components in a small `crates/rovik-gui/src/widgets.rs` module
  provide primary button, secondary button, icon button, tab pill,
  section caption, badge, and tool window header, so styling is
  consistent and not repeated as raw `Button`/`Frame` blocks.
- Global shortcuts still fire only when the terminal does not hold
  focus. `terminal_view` reports whether its widget is focused and the
  app stores that on the next frame so `terminal_focused` is actually
  maintained; Ctrl+W while typing in a shell reaches the shell as before.
- Disabled controls use 0.5 opacity/muted colors and no hover response.

### Module impact

- `design.rs`: new palette, added tokens, palette helper tests updated.
- `theme.rs`: fonts setup, New UI `Visuals`, new palette fields and
  preset values, legacy palette migration, updated default palette tests.
- `icons.rs` (new): painter-drawn icons.
- `widgets.rs` (new): styled component helpers.
- `hosts.rs`: navigator island content with headers, field, and rows.
- `app.rs`: toolbar, rail, islands, tab strip, pane header, inspector,
  status bar, empty state, settings window frame, terminal focus flag.
- `terminal.rs`: padded viewport, focus in `TerminalResponse`, named
  paint constants.
- `settings_panel.rs`, `prompt_dialog.rs`: tokens, typography, dialog
  and button styling, reset confirmation.
- `main.rs`: window size tokens; font setup is invoked from app creation.
- `DESIGN.md`: palette, geometry, typography, layout diagram, pane and
  state sections updated to this design.
- `docs/ARCHITECTURE.md`: module list and decision entry for the restyle
  and bundled font assets.
- `crates/rovik-gui/assets/fonts/`: five font files plus OFL license
  text.

## Tests

- Existing `rovik-gui` tests keep passing; theme tests assert the new
  default font size and palette values.
- Token tests assert spacing multiples of 4, new geometry tokens, and
  palette conversion.
- Palette migration test: legacy Standard Slate Rovik Dark settings
  become New UI Dark; custom palettes stay untouched; other presets get
  their preset chrome values.
- Icon path bounds test covers every icon variant.
- Widget/pure logic tests where behavior exists (reset confirmation state
  if extracted, terminal focus flag helper, tab close behavior unchanged).
- Workspace gates: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace`, `cargo build --workspace`.
- Manual smoke check with `cargo run -p rovik-gui`: window renders with
  loaded fonts, rail and island alignment, tab switching/closing, quick
  connect field, empty-state focus action, split toggle and drag, copy
  action, settings window/reset confirmation, prompt dialog when
  connecting.

## Open items for the builder

- Exact icon path geometry and helper function names are builder calls
  within the 16×16 grid and stroke tokens.
- Download source and exact file packaging for the OFL fonts; include the
  license files alongside the fonts. If a static Inter weight cannot be
  fetched, derive the nearest available static OFL file and note it in
  the decision entry.
- egui 0.32 API equivalents for named font families, button corner
  radius, and frame margins; keep the visual contract above.
- Pixel-level fine tuning of island insets and terminal padding while
  keeping all values in tokens.
