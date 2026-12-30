//! Theme tokens, bundled fonts, and terminal colour mapping.
//!
//! One dark palette drives the whole chrome, layered from the window base up
//! to raised surfaces and sunken input wells. UI text is IBM Plex Sans; the
//! monospace faces (JetBrains Mono) are reserved for terminal grids, SSH
//! targets, aliases, and shortcut hints — places where monospace carries
//! meaning. Radius, shadow, and control styles are tokens every view builds
//! from, so the same detail is never done two ways.

use rio_vt::config::colors::{AnsiColor, ColorRgb, NamedColor};

use iced::font::Weight;
use iced::theme::Palette;
use iced::widget::text::LineHeight;
use iced::widget::{Id, button, container, text_input};
use iced::{Color, Font, Pixels, Shadow, Theme, Vector};

// ───────────────────────────── Colours ─────────────────────────────

/// Window base — the deepest layer; content wells sit on it.
pub const BACKGROUND: Color = rgb(0x16, 0x18, 0x1d);
/// Panels: sidebar, top bar, tab bar, status bar, drawer.
pub const SURFACE: Color = rgb(0x1d, 0x20, 0x26);
/// Hovered rows and active tabs.
pub const SURFACE_HOVER: Color = rgb(0x26, 0x2a, 0x32);
/// Selected rows and secondary-button hover.
pub const SURFACE_RAISED: Color = rgb(0x2e, 0x33, 0x3c);
/// Sunken wells: text inputs and the terminal grid.
pub const SURFACE_INPUT: Color = rgb(0x12, 0x14, 0x19);
/// Hairline borders and dividers.
pub const BORDER: Color = rgb(0x2a, 0x2e, 0x37);
/// Stronger borders: hovered controls, card edges.
pub const BORDER_STRONG: Color = rgb(0x3a, 0x40, 0x4b);
/// Primary text.
pub const TEXT: Color = rgb(0xe4, 0xe7, 0xee);
/// Secondary text: row subtitles, hints, section labels.
pub const TEXT_MUTED: Color = rgb(0x99, 0xa0, 0xac);
/// Tertiary text: placeholders and faint metadata.
pub const TEXT_FAINT: Color = rgb(0x65, 0x6c, 0x78);
/// Accent: focus rings, active states, links.
pub const ACCENT: Color = rgb(0x5f, 0x9d, 0xff);
/// Primary button base; white text clears contrast on it.
pub const ACCENT_DEEP: Color = rgb(0x3a, 0x6f, 0xe6);
/// Primary button hover.
pub const ACCENT_HOVER: Color = rgb(0x4f, 0x80, 0xf0);
/// Primary button pressed.
pub const ACCENT_PRESSED: Color = rgb(0x31, 0x5c, 0xc4);
/// Success states.
pub const SUCCESS: Color = rgb(0x3f, 0xb9, 0x50);
/// Warning states.
pub const WARNING: Color = rgb(0xd2, 0x99, 0x22);
/// Error and destructive states.
pub const DANGER: Color = rgb(0xf8, 0x51, 0x49);

// ─────────────────────────── Radii and sizes ───────────────────────────

/// Radius for rows, buttons, inputs, and tabs.
pub const RADIUS_SM: f32 = 6.0;
/// Radius for cards, panes, and the terminal grid.
pub const RADIUS_MD: f32 = 8.0;
/// Radius for modals and the launcher card.
pub const RADIUS_LG: f32 = 12.0;

/// Fixed-width sidebar.
pub const SIDEBAR_WIDTH: f32 = 300.0;
/// Top bar height.
pub const TOP_BAR_HEIGHT: f32 = 44.0;
/// Tab bar height.
pub const TAB_BAR_HEIGHT: f32 = 38.0;
/// Status bar height.
pub const STATUS_BAR_HEIGHT: f32 = 24.0;
/// Jobs drawer height when expanded.
pub const DRAWER_HEIGHT: f32 = 180.0;
/// Jobs drawer header height when collapsed.
pub const DRAWER_COLLAPSED_HEIGHT: f32 = 26.0;
/// Gap between panes in the grid.
pub const PANE_SPACING: f32 = 6.0;

// ─────────────────────────────── Fonts ───────────────────────────────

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

// ────────────────────────── Terminal colours ──────────────────────────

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
pub const TERM_FOREGROUND: Color = rgb(0xf8, 0xf8, 0xf2);
/// Terminal grid background.
pub const TERM_BACKGROUND: Color = rgb(0x17, 0x1a, 0x20);
/// Block-cursor colour.
pub const TERM_CURSOR: Color = rgb(0xc0, 0xc6, 0xd0);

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
    Color::from_rgb(
        (color.r * 0.5 + TERM_BACKGROUND.r * 0.5).clamp(0.0, 1.0),
        (color.g * 0.5 + TERM_BACKGROUND.g * 0.5).clamp(0.0, 1.0),
        (color.b * 0.5 + TERM_BACKGROUND.b * 0.5).clamp(0.0, 1.0),
    )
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

// ──────────────────────────── Container styles ────────────────────────────

/// A flat, square panel: window chrome surfaces.
pub fn panel(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(iced::Background::Color(color)),
        ..container::Style::default()
    }
}

/// A small rounded dot, for environment tags and status glyphs.
pub fn dot(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(iced::Background::Color(color)),
        border: iced::Border {
            radius: 999.0.into(),
            ..iced::Border::default()
        },
        ..container::Style::default()
    }
}

/// A raised modal or launcher card: large radius, hairline, soft shadow.
/// Elevation comes from the shadow; the hairline keeps an edge in reduced
/// contrast and forced-colors situations.
pub fn elevated_panel(color: Color) -> impl Fn(&Theme) -> container::Style + 'static {
    move |_| container::Style {
        background: Some(iced::Background::Color(color)),
        border: iced::Border {
            width: 1.0,
            color: BORDER,
            radius: RADIUS_LG.into(),
        },
        shadow: Shadow {
            color: Color {
                a: 0.45,
                ..Color::BLACK
            },
            offset: Vector::new(0.0, 12.0),
            blur_radius: 40.0,
        },
        ..container::Style::default()
    }
}

// ──────────────────────────── Control styles ────────────────────────────

/// The text-input style: sunken well, hairline border that turns accent on
/// focus.
pub fn input_style(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let border = match status {
        text_input::Status::Focused { .. } => ACCENT,
        text_input::Status::Hovered | text_input::Status::Active => BORDER,
        text_input::Status::Disabled => BORDER,
    };
    text_input::Style {
        background: iced::Background::Color(SURFACE_INPUT),
        border: iced::Border {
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

/// The primary button: solid accent, white text.
pub fn primary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, text_color) = match status {
        button::Status::Active => (ACCENT_DEEP, Color::WHITE),
        button::Status::Hovered => (ACCENT_HOVER, Color::WHITE),
        button::Status::Pressed => (ACCENT_PRESSED, Color::WHITE),
        button::Status::Disabled => (SURFACE_HOVER, TEXT_FAINT),
    };
    button::Style {
        background: Some(iced::Background::Color(background)),
        text_color,
        border: iced::Border {
            radius: RADIUS_SM.into(),
            ..iced::Border::default()
        },
        ..button::Style::default()
    }
}

/// The secondary button: raised surface with a hairline border.
pub fn secondary_button(_theme: &Theme, status: button::Status) -> button::Style {
    let (background, border_color) = match status {
        button::Status::Active => (SURFACE_HOVER, BORDER),
        button::Status::Hovered => (SURFACE_RAISED, BORDER_STRONG),
        button::Status::Pressed => (BORDER, BORDER_STRONG),
        button::Status::Disabled => (SURFACE_INPUT, BORDER),
    };
    button::Style {
        background: Some(iced::Background::Color(background)),
        text_color: if matches!(status, button::Status::Disabled) {
            TEXT_FAINT
        } else {
            TEXT
        },
        border: iced::Border {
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
        button::Status::Hovered => (Some(iced::Background::Color(SURFACE_HOVER)), TEXT),
        button::Status::Pressed => (Some(iced::Background::Color(BORDER)), TEXT),
        button::Status::Disabled => (None, TEXT_FAINT),
    };
    button::Style {
        background,
        text_color,
        border: iced::Border {
            radius: RADIUS_SM.into(),
            ..iced::Border::default()
        },
        ..button::Style::default()
    }
}

/// The destructive text button: danger text, danger-tinted hover.
pub fn danger_text_button(_theme: &Theme, status: button::Status) -> button::Style {
    let background = match status {
        button::Status::Hovered => Some(iced::Background::Color(Color { a: 0.12, ..DANGER })),
        button::Status::Pressed => Some(iced::Background::Color(Color { a: 0.2, ..DANGER })),
        button::Status::Active | button::Status::Disabled => None,
    };
    button::Style {
        background,
        text_color: if matches!(status, button::Status::Disabled) {
            TEXT_FAINT
        } else {
            DANGER
        },
        border: iced::Border {
            radius: RADIUS_SM.into(),
            ..iced::Border::default()
        },
        ..button::Style::default()
    }
}

/// A sidebar or list row button: flat until hovered, raised when selected.
pub fn row_button(_theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let background = if selected {
        Some(iced::Background::Color(SURFACE_RAISED))
    } else {
        match status {
            button::Status::Hovered => Some(iced::Background::Color(SURFACE_HOVER)),
            button::Status::Pressed => Some(iced::Background::Color(BORDER)),
            _ => None,
        }
    };
    button::Style {
        background,
        text_color: TEXT,
        border: iced::Border {
            radius: RADIUS_SM.into(),
            ..iced::Border::default()
        },
        ..button::Style::default()
    }
}
