//! Theme tokens, bundled fonts, and terminal colour mapping.
//!
//! The palette follows JetBrains New UI dark: graphite panels over a darker
//! editor canvas, one blue accent, blue-tinted selection, and hairline
//! borders. UI text is IBM Plex Sans; the monospace faces (JetBrains Mono) are
//! reserved for terminal grids, SSH targets, aliases, counts, and shortcut
//! hints - places where monospace carries meaning. Icons come from the bundled
//! Lucide icon font and are mapped through [`super::icons`]. Radius, spacing,
//! shadow, and control styles are tokens every view builds from, so the same
//! detail is never done two ways.

use rio_vt::config::colors::{AnsiColor, ColorRgb, NamedColor};

use iced::border::Radius;
use iced::font::Weight;
use iced::theme::Palette;
use iced::widget::pane_grid;
use iced::widget::scrollable;
use iced::widget::text::LineHeight;
use iced::widget::{Id, button, container, text_input};
use iced::{Background, Border, Color, Font, Pixels, Shadow, Theme, Vector};

// Colours

/// Window base, editor/terminal canvas, tool-window stripe, and input wells.
pub const BACKGROUND: Color = rgb(0x1e, 0x1f, 0x22);
/// Toolbar, sidebar panel, tab strip, bottom tool window, status bar, dialogs.
pub const SURFACE: Color = rgb(0x2b, 0x2d, 0x30);
/// Hovered rows, buttons, and tabs; hairlines and dividers.
pub const SURFACE_HOVER: Color = rgb(0x39, 0x3b, 0x40);
/// Pressed controls, secondary buttons, and strong borders.
pub const SURFACE_RAISED: Color = rgb(0x43, 0x45, 0x4a);
/// Sunken inputs, keycaps, and wells; shares the editor canvas tone.
pub const SURFACE_INPUT: Color = rgb(0x1e, 0x1f, 0x22);
/// Hairline borders and dividers.
pub const BORDER: Color = rgb(0x39, 0x3b, 0x40);
/// Stronger borders: inputs, cards, modal edges, secondary buttons.
pub const BORDER_STRONG: Color = rgb(0x43, 0x45, 0x4a);
/// Primary text.
pub const TEXT: Color = rgb(0xdf, 0xe1, 0xe5);
/// Secondary text: row subtitles, hints, inactive tabs, muted icons.
pub const TEXT_MUTED: Color = rgb(0x9d, 0xa0, 0xa8);
/// Tertiary text: placeholders, disabled labels, empty hints.
pub const TEXT_FAINT: Color = rgb(0x6f, 0x73, 0x7a);
/// Accent: focus borders, active indicators, primary actions.
pub const ACCENT: Color = rgb(0x35, 0x74, 0xf0);
/// Primary button hover.
pub const ACCENT_HOVER: Color = rgb(0x3d, 0x78, 0xf2);
/// Primary button pressed.
pub const ACCENT_PRESSED: Color = rgb(0x2c, 0x5f, 0xd0);
/// Selected rows, tabs, and active segmented controls.
pub const SELECTION: Color = rgb(0x2e, 0x43, 0x6e);
/// Success states.
pub const SUCCESS: Color = rgb(0x57, 0x96, 0x5c);
/// Warning states.
pub const WARNING: Color = rgb(0xe2, 0xa0, 0x3f);
/// Error and destructive states.
pub const DANGER: Color = rgb(0xdb, 0x5c, 0x5c);

// Spacing, radii, and sizes

/// 4 px grid step: tight gap between an icon and its label.
pub const SPACE_1: f32 = 4.0;
/// 8 px grid step: default gap between controls.
pub const SPACE_2: f32 = 8.0;
/// 12 px grid step: inner padding for cards and popovers.
pub const SPACE_3: f32 = 12.0;
/// 16 px grid step: standard container padding.
pub const SPACE_4: f32 = 16.0;
/// 24 px grid step: section separation in dialogs.
pub const SPACE_5: f32 = 24.0;

/// Radius for keycaps, badges, and small chips.
pub const RADIUS_XS: f32 = 2.0;
/// Radius for rows, buttons, inputs, tabs, and tooltips.
pub const RADIUS_SM: f32 = 4.0;
/// Radius for cards, modals, and icon badges.
pub const RADIUS_MD: f32 = 6.0;
/// Fully rounded pill radius.
pub const RADIUS_FULL: f32 = 999.0;

/// Default sidebar width in logical pixels, including the tool-window stripe.
pub const SIDEBAR_WIDTH: f32 = 280.0;
/// Narrowest the sidebar may be dragged.
pub const SIDEBAR_MIN_WIDTH: f32 = 240.0;
/// Widest the sidebar may be dragged.
pub const SIDEBAR_MAX_WIDTH: f32 = 360.0;
/// Width of the left tool-window icon stripe.
pub const TOOL_WINDOW_STRIPE_WIDTH: f32 = 32.0;
/// Height of a sidebar tool-window header row.
pub const TOOL_WINDOW_HEADER_HEIGHT: f32 = 32.0;
/// Hit area of the sidebar resize handle; the hairline is centred inside it.
pub const SIDEBAR_HANDLE_WIDTH: f32 = 3.0;
/// Main toolbar height.
pub const TOP_BAR_HEIGHT: f32 = 40.0;
/// Tab bar height.
pub const TAB_BAR_HEIGHT: f32 = 36.0;
/// Height of a pane title bar row.
pub const PANE_TITLE_HEIGHT: f32 = 30.0;
/// Square icon-button size in the main toolbar.
pub const TOOLBAR_BUTTON: f32 = 28.0;
/// Square icon-button size in tool windows, pane title bars, and compact rows.
pub const COMPACT_BUTTON: f32 = 24.0;
/// Status bar height.
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
/// Jobs tool-window height when expanded.
pub const DRAWER_HEIGHT: f32 = 180.0;
/// Jobs tool-window header height.
pub const DRAWER_COLLAPSED_HEIGHT: f32 = 28.0;
/// Hairline gutter between panes in the grid.
pub const PANE_SPACING: f32 = 1.0;

// Fonts

/// The bundled UI family name (IBM Plex Sans, OFL, variable weight axis).
pub const UI_FAMILY: &str = "IBM Plex Sans";
/// The bundled monospace family name (JetBrains Mono, OFL).
pub const MONO_FAMILY: &str = "JetBrains Mono";

/// A UI font at the given weight.
pub fn ui_font(weight: Weight) -> Font {
    Font {
        family: iced::font::Family::Name(UI_FAMILY),
        weight,
        stretch: iced::font::Stretch::Normal,
        style: iced::font::Style::Normal,
    }
}

/// The regular UI font.
pub fn ui_regular() -> Font {
    ui_font(Weight::Normal)
}

/// The medium UI font: project names, active tabs, section labels.
pub fn ui_medium() -> Font {
    ui_font(Weight::Medium)
}

/// The semibold UI font: dialog titles and the launcher wordmark.
pub fn ui_semibold() -> Font {
    ui_font(Weight::Semibold)
}

/// Terminal text size in logical pixels.
pub const TERM_SIZE: f32 = 14.0;
/// Terminal line height in logical pixels, shared by every terminal row and
/// the cell-metrics probe.
pub const TERM_LINE_HEIGHT: LineHeight = LineHeight::Absolute(Pixels(19.0));

/// The regular monospace font: terminal grids and meaningful mono data.
pub fn mono_font() -> Font {
    Font {
        family: iced::font::Family::Name(MONO_FAMILY),
        weight: Weight::Normal,
        stretch: iced::font::Stretch::Normal,
        style: iced::font::Style::Normal,
    }
}

/// The bold monospace font.
pub fn mono_bold() -> Font {
    Font {
        weight: Weight::Bold,
        ..mono_font()
    }
}

/// The italic monospace font.
pub fn mono_italic() -> Font {
    Font {
        style: iced::font::Style::Italic,
        ..mono_font()
    }
}

/// The bold-italic monospace font.
pub fn mono_bold_italic() -> Font {
    Font {
        weight: Weight::Bold,
        style: iced::font::Style::Italic,
        ..mono_font()
    }
}

/// Id of the invisible cell-metrics probe rendered in the status bar.
pub fn cell_probe_id() -> Id {
    Id::new("rovik-cell-probe")
}

/// Id of a terminal pane's bounds-probe container.
pub fn term_container_id(slot: crate::workspace::PaneId) -> Id {
    Id::from(format!("rovik-term-{slot}"))
}

/// Truncate `value` to at most `max_chars` characters, appending an ASCII
/// ellipsis when characters are dropped.
///
/// iced 0.14 has no ellipsis wrapping mode, so single-line chrome clips to a
/// character budget before rendering instead of overflowing its row. ASCII
/// dots keep the chrome free of raw Unicode glyphs.
pub fn truncate(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_owned();
    }
    if max_chars <= 3 {
        return value.chars().take(max_chars).collect();
    }
    let mut out: String = value.chars().take(max_chars - 3).collect();
    out.push_str("...");
    out
}

/// Truncate `value` using a rough per-character width budget in pixels.
pub fn truncate_for_width(value: &str, width: f32, char_width: f32) -> String {
    let budget = if char_width > 0.0 && width > 0.0 {
        (width / char_width).floor().max(1.0) as usize
    } else {
        1
    };
    truncate(value, budget)
}

/// Clamp a sidebar width to its allowed range; non-finite values fall back to
/// the default width.
pub fn clamp_sidebar_width(width: f32) -> f32 {
    if width.is_finite() {
        width.clamp(SIDEBAR_MIN_WIDTH, SIDEBAR_MAX_WIDTH)
    } else {
        SIDEBAR_WIDTH
    }
}

/// Convert a window-relative pointer x coordinate into a clamped sidebar
/// width. The resize handle sits just right of the sidebar, so the pointer is
/// offset by half the handle width to keep the grabbed point under the cursor.
pub fn sidebar_width_from_pointer(x: f32) -> f32 {
    clamp_sidebar_width(x - SIDEBAR_HANDLE_WIDTH / 2.0)
}

/// The application theme: one dark custom palette.
pub fn theme() -> Theme {
    Theme::custom(
        "Rovik",
        Palette {
            background: BACKGROUND,
            text: TEXT,
            primary: ACCENT,
            success: SUCCESS,
            warning: WARNING,
            danger: DANGER,
        },
    )
}

const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::from_rgb8(r, g, b)
}

/// Blend `from` toward `to` by `amount` in `0.0..=1.0`, for hover tints.
fn mix(from: Color, to: Color, amount: f32) -> Color {
    let t = amount.clamp(0.0, 1.0);
    Color::from_rgb(
        from.r + (to.r - from.r) * t,
        from.g + (to.g - from.g) * t,
        from.b + (to.b - from.b) * t,
    )
}

const fn top_radius(radius: f32) -> Radius {
    Radius {
        top_left: radius,
        top_right: radius,
        bottom_right: 0.0,
        bottom_left: 0.0,
    }
}

// Terminal colours

/// The 16-colour ANSI palette (Dracula-based), indexed 0..=15.
pub const ANSI_16: [Color; 16] = [
    rgb(0x00, 0x00, 0x00),
    rgb(0xff, 0x55, 0x55),
    rgb(0x50, 0xfa, 0x7b),
    rgb(0xf1, 0xfa, 0x8c),
    rgb(0xbd, 0x93, 0xf9),
    rgb(0xff, 0x79, 0xc6),
    rgb(0x8b, 0xe9, 0xfd),
    rgb(0xbb, 0xbb, 0xbb),
    rgb(0x55, 0x55, 0x55),
    rgb(0xff, 0x6e, 0x6e),
    rgb(0x69, 0xff, 0x94),
    rgb(0xff, 0xff, 0xa5),
    rgb(0xd6, 0xac, 0xff),
    rgb(0xff, 0x92, 0xdf),
    rgb(0xa4, 0xff, 0xff),
    rgb(0xff, 0xff, 0xff),
];

/// Terminal foreground colour.
pub const TERM_FOREGROUND: Color = TEXT;
/// Terminal grid background; matches the editor canvas.
pub const TERM_BACKGROUND: Color = BACKGROUND;
/// Block-cursor colour.
pub const TERM_CURSOR: Color = TEXT;

/// Map a `rio-vt` colour onto an iced colour.
pub fn ansi_color(color: &AnsiColor) -> Color {
    match color {
        AnsiColor::Named(named) => named_color(*named),
        AnsiColor::Spec(ColorRgb { r, g, b }) => rgb(*r, *g, *b),
        AnsiColor::Indexed(index) => indexed_color(*index),
    }
}

fn named_color(named: NamedColor) -> Color {
    match named {
        NamedColor::Black => ANSI_16[0],
        NamedColor::Red => ANSI_16[1],
        NamedColor::Green => ANSI_16[2],
        NamedColor::Yellow => ANSI_16[3],
        NamedColor::Blue => ANSI_16[4],
        NamedColor::Magenta => ANSI_16[5],
        NamedColor::Cyan => ANSI_16[6],
        NamedColor::White => ANSI_16[7],
        NamedColor::LightBlack => ANSI_16[8],
        NamedColor::LightRed => ANSI_16[9],
        NamedColor::LightGreen => ANSI_16[10],
        NamedColor::LightYellow => ANSI_16[11],
        NamedColor::LightBlue => ANSI_16[12],
        NamedColor::LightMagenta => ANSI_16[13],
        NamedColor::LightCyan => ANSI_16[14],
        NamedColor::LightWhite => ANSI_16[15],
        NamedColor::Foreground | NamedColor::LightForeground => TERM_FOREGROUND,
        NamedColor::Background => TERM_BACKGROUND,
        NamedColor::Cursor => TERM_CURSOR,
        NamedColor::DimBlack => dim(ANSI_16[0]),
        NamedColor::DimRed => dim(ANSI_16[1]),
        NamedColor::DimGreen => dim(ANSI_16[2]),
        NamedColor::DimYellow => dim(ANSI_16[3]),
        NamedColor::DimBlue => dim(ANSI_16[4]),
        NamedColor::DimMagenta => dim(ANSI_16[5]),
        NamedColor::DimCyan => dim(ANSI_16[6]),
        NamedColor::DimWhite => dim(ANSI_16[7]),
        NamedColor::DimForeground => dim(TERM_FOREGROUND),
    }
}

/// Mix a colour 50% toward the terminal background, approximating DIM.
fn dim(color: Color) -> Color {
    mix(color, TERM_BACKGROUND, 0.5)
}

fn indexed_color(index: u8) -> Color {
    match index {
        0..=15 => ANSI_16[usize::from(index)],
        16..=231 => {
            let index = u16::from(index);
            let rest = index - 16;
            let levels = [0_u8, 95, 135, 175, 215, 255];
            let r = levels[(rest / 36) as usize];
            let g = levels[((rest % 36) / 6) as usize];
            let b = levels[(rest % 6) as usize];
            rgb(r, g, b)
        }
        _ => {
            let gray = 8 + 10 * u16::from(index - 232);
            rgb(gray as u8, gray as u8, gray as u8)
        }
    }
}

/// The environment tag's colour.
pub fn env_tag_color(tag: crate::state::EnvTag) -> Color {
    match tag {
        crate::state::EnvTag::Prod => DANGER,
        crate::state::EnvTag::Staging => WARNING,
        crate::state::EnvTag::Dev => SUCCESS,
    }
}

// Container styles

/// A flat, square panel: window chrome surfaces.
pub fn panel(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        ..container::Style::default()
    }
}

/// A raised modal, popup, or launcher card: card radius, hairline, soft shadow.
/// Elevation comes from the shadow; the hairline keeps an edge in reduced
/// contrast and forced-colors situations.
pub fn elevated_panel(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            width: 1.0,
            color: BORDER_STRONG,
            radius: RADIUS_MD.into(),
        },
        shadow: Shadow {
            color: Color {
                a: 0.45,
                ..Color::BLACK
            },
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        },
        ..container::Style::default()
    }
}

/// The tooltip surface: panel fill, strong hairline, tight radius, small shadow.
pub fn tooltip_panel(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        border: Border {
            width: 1.0,
            color: BORDER_STRONG,
            radius: RADIUS_SM.into(),
        },
        shadow: Shadow {
            color: Color {
                a: 0.35,
                ..Color::BLACK
            },
            offset: Vector::new(0.0, 4.0),
            blur_radius: 12.0,
        },
        text_color: Some(TEXT),
        ..container::Style::default()
    }
}

/// A keyboard keycap or inline chip background.
pub fn kbd_panel(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BACKGROUND)),
        border: Border {
            width: 1.0,
            color: BORDER,
            radius: RADIUS_XS.into(),
        },
        ..container::Style::default()
    }
}

/// Pane title bar: flat rail surface sitting above the pane body.
pub fn pane_title_bar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        ..container::Style::default()
    }
}

/// Pane body surface: canvas well with a focus ring when focused and a hairline
/// border otherwise.
///
/// The 1 px border is always present and only changes colour, so focusing a
/// pane never shifts terminal cell metrics. Its top edge doubles as the
/// hairline under the pane title bar.
pub fn pane_body(
    focused: bool,
    background: Color,
) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(Background::Color(background)),
        border: Border {
            width: 1.0,
            color: if focused { ACCENT } else { BORDER },
            radius: 0.0.into(),
        },
        ..container::Style::default()
    }
}

/// Pane-grid interaction styling: accent-tinted drop highlight and split
/// indicators.
pub fn pane_grid_style(_theme: &Theme) -> pane_grid::Style {
    pane_grid::Style {
        hovered_region: pane_grid::Highlight {
            background: Background::Color(Color { a: 0.16, ..ACCENT }),
            border: Border {
                width: 2.0,
                color: ACCENT,
                radius: RADIUS_SM.into(),
            },
        },
        picked_split: pane_grid::Line {
            color: ACCENT,
            width: 2.0,
        },
        hovered_split: pane_grid::Line {
            color: Color { a: 0.8, ..ACCENT },
            width: 2.0,
        },
    }
}

// Scrollbars

/// Thin vertical scrollbar geometry shared by every scrolling panel.
pub fn vertical_scrollbar() -> scrollable::Direction {
    scrollable::Direction::Vertical(
        scrollable::Scrollbar::new()
            .width(8.0)
            .scroller_width(4.0)
            .margin(2.0),
    )
}

/// A horizontal scroll strip with no visible scrollbar, for tab and chip rows.
pub fn hidden_horizontal_scrollbar() -> scrollable::Direction {
    scrollable::Direction::Horizontal(scrollable::Scrollbar::hidden())
}

/// Subtle overlay scrollbar: transparent rail and a short rounded thumb that
/// brightens on hover and drags in the accent colour.
pub fn scrollable_style(_theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let (dragged, hovered) = match status {
        scrollable::Status::Dragged {
            is_horizontal_scrollbar_dragged,
            is_vertical_scrollbar_dragged,
            ..
        } => (
            is_horizontal_scrollbar_dragged || is_vertical_scrollbar_dragged,
            false,
        ),
        scrollable::Status::Hovered {
            is_horizontal_scrollbar_hovered,
            is_vertical_scrollbar_hovered,
            ..
        } => (
            false,
            is_horizontal_scrollbar_hovered || is_vertical_scrollbar_hovered,
        ),
        scrollable::Status::Active { .. } => (false, false),
    };
    let thumb = if dragged {
        ACCENT
    } else if hovered {
        TEXT_FAINT
    } else {
        BORDER_STRONG
    };
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(thumb),
            border: Border {
                radius: RADIUS_FULL.into(),
                ..Border::default()
            },
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(SURFACE_HOVER),
            border: Border {
                width: 1.0,
                color: BORDER_STRONG,
                radius: RADIUS_FULL.into(),
            },
            shadow: Shadow {
                color: Color {
                    a: 0.4,
                    ..Color::BLACK
                },
                offset: Vector::ZERO,
                blur_radius: 6.0,
            },
            icon: TEXT_MUTED,
        },
    }
}

// Control styles

/// The text-input style: dark well, strong hairline that turns accent on focus.
pub fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border = match status {
        text_input::Status::Focused { .. } => ACCENT,
        text_input::Status::Hovered | text_input::Status::Active => BORDER_STRONG,
        text_input::Status::Disabled => BORDER,
    };
    text_input::Style {
        background: Background::Color(BACKGROUND),
        border: Border {
            width: 1.0,
            color: border,
            radius: RADIUS_SM.into(),
        },
        icon: TEXT_FAINT,
        placeholder: TEXT_FAINT,
        value: TEXT,
        selection: Color { a: 0.35, ..ACCENT },
    }
}

/// Borderless search field embedded in the command palette's search row.
pub fn palette_search_input(_theme: &Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border::default(),
        icon: TEXT_FAINT,
        placeholder: TEXT_FAINT,
        value: TEXT,
        selection: Color { a: 0.35, ..ACCENT },
    }
}

/// Search row at the top of the command palette popup: editor-canvas fill with
/// top corners rounded to sit one pixel inside the modal border.
pub fn palette_search_bar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BACKGROUND)),
        border: Border {
            radius: Radius {
                top_left: RADIUS_MD - 1.0,
                top_right: RADIUS_MD - 1.0,
                bottom_right: 0.0,
                bottom_left: 0.0,
            },
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// Footer hint strip at the bottom of the command palette popup: editor-canvas
/// fill with bottom corners rounded to sit one pixel inside the modal border.
pub fn palette_footer(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BACKGROUND)),
        border: Border {
            radius: Radius {
                top_left: 0.0,
                top_right: 0.0,
                bottom_right: RADIUS_MD - 1.0,
                bottom_left: RADIUS_MD - 1.0,
            },
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// The primary button: solid accent, white text and icons.
pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Active => (ACCENT, Color::WHITE),
        button::Status::Hovered => (ACCENT_HOVER, Color::WHITE),
        button::Status::Pressed => (ACCENT_PRESSED, Color::WHITE),
        button::Status::Disabled => (SURFACE_HOVER, TEXT_FAINT),
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color,
        border: Border {
            radius: RADIUS_SM.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The secondary button: raised surface with a strong hairline border.
pub fn secondary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border_color, text_color) = match status {
        button::Status::Active => (SURFACE_RAISED, BORDER_STRONG, TEXT),
        button::Status::Hovered => (mix(SURFACE_RAISED, TEXT, 0.08), BORDER_STRONG, TEXT),
        button::Status::Pressed => (SURFACE_HOVER, BORDER_STRONG, TEXT),
        button::Status::Disabled => (SURFACE_HOVER, BORDER, TEXT_FAINT),
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color,
        border: Border {
            width: 1.0,
            color: border_color,
            radius: RADIUS_SM.into(),
        },
        ..button::Style::default()
    }
}

/// The quiet button: transparent until hovered, for icons and inline actions.
pub fn ghost_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Active => (None, TEXT_MUTED),
        button::Status::Hovered => (Some(Background::Color(SURFACE_HOVER)), TEXT),
        button::Status::Pressed => (Some(Background::Color(SURFACE_RAISED)), TEXT),
        button::Status::Disabled => (None, TEXT_FAINT),
    };
    button::Style {
        background,
        text_color,
        border: Border {
            radius: RADIUS_SM.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// The destructive text and icon button: danger text, danger-tinted hover.
pub fn danger_text_button(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(Background::Color(Color { a: 0.12, ..DANGER })),
        button::Status::Pressed => Some(Background::Color(Color { a: 0.2, ..DANGER })),
        button::Status::Active | button::Status::Disabled => None,
    };
    button::Style {
        background,
        text_color: if matches!(status, button::Status::Disabled) {
            TEXT_FAINT
        } else {
            DANGER
        },
        border: Border {
            radius: RADIUS_SM.into(),
            ..Border::default()
        },
        ..button::Style::default()
    }
}

/// A sidebar or list row button: flat until hovered, blue-tinted when selected.
pub fn row_button(_theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let (background, text_color) = if matches!(status, button::Status::Disabled) {
        (None, TEXT_FAINT)
    } else if selected {
        (Some(Background::Color(SELECTION)), TEXT)
    } else {
        match status {
            button::Status::Hovered => (Some(Background::Color(SURFACE_HOVER)), TEXT),
            button::Status::Pressed => (Some(Background::Color(SURFACE_RAISED)), TEXT),
            button::Status::Active | button::Status::Disabled => (None, TEXT),
        }
    };
    button::Style {
        background,
        text_color,
        border: Border {
            width: 1.0,
            color: Color::TRANSPARENT,
            radius: RADIUS_SM.into(),
        },
        ..button::Style::default()
    }
}

/// A small outlined chip button, for alias chips and filter tokens.
pub fn chip_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border_color, text_color) = match status {
        button::Status::Active => (BACKGROUND, BORDER, TEXT_MUTED),
        button::Status::Hovered => (SURFACE_HOVER, BORDER_STRONG, TEXT),
        button::Status::Pressed => (SURFACE_RAISED, BORDER_STRONG, TEXT),
        button::Status::Disabled => (BACKGROUND, BORDER, TEXT_FAINT),
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color,
        border: Border {
            width: 1.0,
            color: border_color,
            radius: RADIUS_SM.into(),
        },
        ..button::Style::default()
    }
}

/// A tab's select button: the active tab sits on its container fill, while an
/// inactive tab lights up as a hovered surface.
pub fn tab_select_button(
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_theme, status| {
        let (background, text_color) = match status {
            button::Status::Active => (None, if active { TEXT } else { TEXT_MUTED }),
            button::Status::Hovered => (
                if active {
                    None
                } else {
                    Some(Background::Color(SURFACE_HOVER))
                },
                TEXT,
            ),
            button::Status::Pressed => (
                if active {
                    None
                } else {
                    Some(Background::Color(SURFACE_RAISED))
                },
                TEXT,
            ),
            button::Status::Disabled => (None, TEXT_FAINT),
        };
        button::Style {
            background,
            text_color,
            border: Border {
                radius: top_radius(RADIUS_SM),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A tab's shell: the active tab uses the editor canvas tone with top-rounded
/// corners and a bottom accent indicator added by the view; inactive tabs stay
/// transparent on the tab strip surface.
pub fn tab_surface(active: bool) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: active.then_some(Background::Color(BACKGROUND)),
        border: Border {
            radius: top_radius(RADIUS_SM),
            ..Border::default()
        },
        ..container::Style::default()
    }
}

/// A segmented-control or toggle-chip option: blue-tinted when selected, quiet
/// otherwise. Used by the wizard's auth-mode and environment pickers.
pub fn toggle_button(active: bool) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_theme, status| {
        let (background, text_color) = if active {
            match status {
                button::Status::Hovered => {
                    (Some(Background::Color(mix(SELECTION, ACCENT, 0.15))), TEXT)
                }
                button::Status::Pressed => (Some(Background::Color(ACCENT_PRESSED)), Color::WHITE),
                button::Status::Active => (Some(Background::Color(SELECTION)), TEXT),
                button::Status::Disabled => (Some(Background::Color(SURFACE_HOVER)), TEXT_FAINT),
            }
        } else {
            match status {
                button::Status::Hovered => (Some(Background::Color(SURFACE_HOVER)), TEXT),
                button::Status::Pressed => (Some(Background::Color(SURFACE_RAISED)), TEXT),
                button::Status::Disabled => (None, TEXT_FAINT),
                button::Status::Active => (None, TEXT_MUTED),
            }
        };
        button::Style {
            background,
            text_color,
            border: Border {
                radius: RADIUS_SM.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// A left tool-window stripe button. Inactive buttons rest transparent on the
/// stripe; the active one inherits the stripe fill and switches its glyph to
/// primary text, with the accent bar drawn beside it by the view.
pub fn tool_window_button(
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style + 'static {
    move |_theme, status| {
        let (background, text_color) = match status {
            button::Status::Active => (None, if selected { TEXT } else { TEXT_MUTED }),
            button::Status::Hovered => (Some(Background::Color(SURFACE_HOVER)), TEXT),
            button::Status::Pressed => (Some(Background::Color(SURFACE_RAISED)), TEXT),
            button::Status::Disabled => (None, TEXT_FAINT),
        };
        button::Style {
            background,
            text_color,
            border: Border {
                radius: RADIUS_SM.into(),
                ..Border::default()
            },
            ..button::Style::default()
        }
    }
}

/// The toolbar command trigger: a dark search-style field with a strong
/// hairline that warms to the accent on hover.
pub fn command_trigger(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border_color) = match status {
        button::Status::Active => (BACKGROUND, BORDER_STRONG),
        button::Status::Hovered => (BACKGROUND, ACCENT),
        button::Status::Pressed => (SURFACE_HOVER, ACCENT),
        button::Status::Disabled => (BACKGROUND, BORDER),
    };
    button::Style {
        background: Some(Background::Color(background)),
        text_color: if matches!(status, button::Status::Disabled) {
            TEXT_FAINT
        } else {
            TEXT_MUTED
        },
        border: Border {
            width: 1.0,
            color: border_color,
            radius: RADIUS_SM.into(),
        },
        ..button::Style::default()
    }
}

/// The sidebar resize strip: transparent at rest and accent-tinted while a
/// drag is in progress. The resize cursor is the resting affordance.
pub fn resize_handle_track(resizing: bool) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: resizing.then_some(Background::Color(Color { a: 0.18, ..ACCENT })),
        ..container::Style::default()
    }
}

/// An inline error banner: danger-tinted fill with a matching hairline.
pub fn error_banner(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color { a: 0.10, ..DANGER })),
        border: Border {
            width: 1.0,
            color: Color { a: 0.35, ..DANGER },
            radius: RADIUS_SM.into(),
        },
        ..container::Style::default()
    }
}

/// A rounded icon badge used by centered empty states.
pub fn icon_badge(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(SURFACE)),
        border: Border {
            width: 1.0,
            color: BORDER_STRONG,
            radius: RADIUS_MD.into(),
        },
        ..container::Style::default()
    }
}

/// A sunken well with a hairline: segmented-control tracks and detail cards.
pub fn sunken_panel(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(BACKGROUND)),
        border: Border {
            width: 1.0,
            color: BORDER,
            radius: RADIUS_SM.into(),
        },
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_appends_ascii_ellipsis() {
        assert_eq!(truncate("abcdef", 6), "abcdef");
        assert_eq!(truncate("abcdefg", 6), "abc...");
        assert_eq!(truncate("abcdef", 2), "ab");
        assert_eq!(truncate("", 0), "");
    }

    #[test]
    fn sidebar_width_is_clamped_to_its_range() {
        assert_eq!(clamp_sidebar_width(100.0), SIDEBAR_MIN_WIDTH);
        assert_eq!(clamp_sidebar_width(300.0), 300.0);
        assert_eq!(clamp_sidebar_width(1000.0), SIDEBAR_MAX_WIDTH);
        assert_eq!(clamp_sidebar_width(f32::NAN), SIDEBAR_WIDTH);
        assert_eq!(sidebar_width_from_pointer(100.0), SIDEBAR_MIN_WIDTH);
        assert_eq!(
            sidebar_width_from_pointer(SIDEBAR_WIDTH + SIDEBAR_HANDLE_WIDTH / 2.0),
            SIDEBAR_WIDTH
        );
    }
}
