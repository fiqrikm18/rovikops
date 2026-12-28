//! Palette presets, terminal color mapping, and egui visuals translation.

use eframe::egui::epaint::Shadow;
use eframe::egui::style::{Selection, WidgetVisuals};
use eframe::egui::{self, Color32, CornerRadius, Stroke};
use rio_vt::config::colors::{AnsiColor, ColorRgb, NamedColor};
use serde::{Deserialize, Serialize};

use crate::design::{self, light_color, Rgb, color, dim, mix_rgb, to_color32};

const ANSI_CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

pub(crate) const WINDOW_SHADOW: Shadow = Shadow {
    offset: [0, 4],
    blur: 16,
    spread: 0,
    color: Color32::from_black_alpha(96),
};

pub(crate) const POPUP_SHADOW: Shadow = Shadow {
    offset: [0, 4],
    blur: 12,
    spread: 0,
    color: Color32::from_black_alpha(72),
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Palette {
    pub(crate) surface: Rgb,
    pub(crate) panel: Rgb,
    pub(crate) border: Rgb,
    pub(crate) hover: Rgb,
    pub(crate) text: Rgb,
    pub(crate) accent: Rgb,
    pub(crate) danger: Rgb,
    pub(crate) terminal_fg: Rgb,
    pub(crate) terminal_bg: Rgb,
    pub(crate) cursor: Rgb,
    pub(crate) selection: Rgb,
    pub(crate) ansi: [Rgb; 16],
}

impl Default for Palette {
    fn default() -> Self {
        Self::rovik_dark()
    }
}

impl Palette {
    pub(crate) fn preset(preset: ThemePreset) -> Option<Self> {
        match preset {
            ThemePreset::RovikDark => Some(Self::rovik_dark()),
            ThemePreset::RovikLight => Some(Self::rovik_light()),
            ThemePreset::Graphite => Some(Self::graphite()),
            ThemePreset::SolarizedLight => Some(Self::solarized_light()),
            ThemePreset::HighContrast => Some(Self::high_contrast()),
            ThemePreset::Custom => None,
        }
    }

    pub(crate) fn rovik_dark() -> Self {
        // JetBrains New UI (Islands) dark defaults from DESIGN.md section 3.1.
        Self {
            surface: color::BG_BASE,
            panel: color::BG_PANEL,
            border: color::BORDER_SUBTLE,
            hover: color::BG_HOVER,
            text: color::TEXT_PRIMARY,
            accent: color::ACCENT_BLUE,
            danger: color::ACCENT_ALERT,
            terminal_fg: color::TEXT_PRIMARY,
            terminal_bg: color::BG_BASE,
            cursor: color::TEXT_PRIMARY,
            selection: color::BG_SELECTED,
            ansi: ANSI_16,
        }
    }

    pub(crate) fn rovik_light() -> Self {
        // JetBrains New UI Light palette - light counterpart to Rovik Dark.
        Self {
            surface: light_color::BG_BASE,
            panel: light_color::BG_PANEL,
            border: light_color::BORDER_SUBTLE,
            hover: light_color::BG_HOVER,
            text: light_color::TEXT_PRIMARY,
            accent: color::ACCENT_BLUE,
            danger: color::ACCENT_ALERT,
            terminal_fg: light_color::TEXT_PRIMARY,
            terminal_bg: light_color::BG_BASE,
            cursor: light_color::TEXT_PRIMARY,
            selection: light_color::BG_SELECTED,
            ansi: ANSI_16,
        }
    }

    fn graphite() -> Self {
        Self {
            surface: [32, 33, 36],
            panel: [42, 44, 48],
            border: [58, 61, 66],
            hover: [55, 58, 64],
            text: [232, 234, 237],
            accent: [138, 180, 248],
            danger: [242, 139, 130],
            terminal_fg: [220, 223, 228],
            terminal_bg: [24, 25, 28],
            cursor: [255, 213, 79],
            selection: [64, 69, 78],
            ansi: ANSI_16,
        }
    }

    pub(super) fn solarized_light() -> Self {
        Self {
            surface: [238, 232, 213],
            panel: [245, 240, 224],
            border: [203, 196, 175],
            hover: [223, 216, 195],
            text: [88, 110, 117],
            accent: [38, 139, 210],
            danger: [220, 50, 47],
            terminal_fg: [101, 123, 131],
            terminal_bg: [253, 246, 227],
            cursor: [88, 110, 117],
            selection: [223, 202, 136],
            ansi: [
                [7, 54, 66],
                [220, 50, 47],
                [133, 153, 0],
                [181, 137, 0],
                [38, 139, 210],
                [211, 54, 130],
                [42, 161, 152],
                [238, 232, 213],
                [0, 43, 54],
                [203, 75, 22],
                [88, 110, 117],
                [101, 123, 131],
                [131, 148, 150],
                [108, 113, 196],
                [147, 161, 161],
                [253, 246, 227],
            ],
        }
    }

    fn high_contrast() -> Self {
        Self {
            surface: [0, 0, 0],
            panel: [16, 16, 16],
            border: [128, 128, 128],
            hover: [48, 48, 48],
            text: [255, 255, 255],
            accent: [0, 255, 255],
            danger: [255, 64, 64],
            terminal_fg: [255, 255, 255],
            terminal_bg: [0, 0, 0],
            cursor: [255, 255, 0],
            selection: [0, 96, 160],
            ansi: [
                [0, 0, 0],
                [255, 0, 0],
                [0, 255, 0],
                [255, 255, 0],
                [64, 128, 255],
                [255, 0, 255],
                [0, 255, 255],
                [255, 255, 255],
                [128, 128, 128],
                [255, 128, 128],
                [128, 255, 128],
                [255, 255, 128],
                [128, 192, 255],
                [255, 128, 255],
                [128, 255, 255],
                [255, 255, 255],
            ],
        }
    }

    /// Stored Standard Slate Rovik Dark values before the New UI restyle.
    pub(super) fn legacy_rovik_dark() -> Self {
        Self {
            surface: [0x14, 0x16, 0x1A],
            panel: color::BG_PANEL,
            border: color::BORDER_SUBTLE,
            hover: color::BG_HOVER,
            text: [0xF3, 0xF4, 0xF6],
            accent: color::ACCENT_K8S,
            danger: color::ACCENT_ALERT,
            terminal_fg: [0xF3, 0xF4, 0xF6],
            terminal_bg: [0x14, 0x16, 0x1A],
            cursor: [0xF3, 0xF4, 0xF6],
            selection: [0x2A, 0x2F, 0x3A],
            ansi: ANSI_16,
        }
    }

    pub(crate) fn is_legacy_rovik_dark(&self) -> bool {
        self == &Self::legacy_rovik_dark()
    }

    pub(crate) fn indexed(&self, index: u8) -> Rgb {
        match index {
            0..=15 => self.ansi[usize::from(index)],
            16..=231 => {
                let value = usize::from(index - 16);
                let red = ANSI_CUBE_LEVELS[value / 36];
                let green = ANSI_CUBE_LEVELS[(value % 36) / 6];
                let blue = ANSI_CUBE_LEVELS[value % 6];
                [red, green, blue]
            }
            232..=255 => {
                let level = 8 + (index - 232) * 10;
                [level, level, level]
            }
        }
    }

    /// Map a rio-vt terminal color onto the theme. Named foreground and
    /// background resolve to the theme's terminal colors; the sixteen ANSI
    /// names and indexed colors use the `ansi` table (dim variants reuse
    /// their base color, since dimming is a style flag); `Spec` is truecolor.
    pub(crate) fn terminal_color(&self, color: AnsiColor) -> Rgb {
        match color {
            AnsiColor::Named(NamedColor::Foreground) => self.terminal_fg,
            AnsiColor::Named(NamedColor::Background) => self.terminal_bg,
            AnsiColor::Named(NamedColor::Cursor) => self.cursor,
            AnsiColor::Named(named) => self.indexed(ansi_table_index(named)),
            AnsiColor::Indexed(index) => self.indexed(index),
            AnsiColor::Spec(ColorRgb { r, g, b }) => [r, g, b],
        }
    }

    pub(crate) fn terminal_fg(&self, color: AnsiColor) -> Color32 {
        to_color32(self.terminal_color(color))
    }

    pub(crate) fn terminal_bg(&self, color: AnsiColor) -> Color32 {
        to_color32(self.terminal_color(color))
    }

    pub(crate) fn surface_color(&self) -> Color32 {
        to_color32(self.surface)
    }

    /// Tool window island and modal background.
    pub(crate) fn panel_color(&self) -> Color32 {
        to_color32(self.panel)
    }

    /// 1px input, button, and island outline color.
    pub(crate) fn border_color(&self) -> Color32 {
        to_color32(self.border)
    }

    /// Row, button, and tab hover fill.
    pub(crate) fn hover_color(&self) -> Color32 {
        to_color32(self.hover)
    }

    /// Pressed button and row fill, derived from hover and text.
    pub(crate) fn pressed_color(&self) -> Color32 {
        to_color32(mix_rgb(self.hover, self.text, 0.05))
    }

    /// Selected row, active tab, and selected rail icon fill.
    pub(crate) fn selected_color(&self) -> Color32 {
        to_color32(self.selection)
    }

    pub(crate) fn text_color(&self) -> Color32 {
        to_color32(self.text)
    }

    /// Inactive tab and secondary labels.
    pub(crate) fn text_secondary_color(&self) -> Color32 {
        to_color32(mix_rgb(self.text, self.surface, 0.22))
    }

    /// Metadata, section captions, and placeholders.
    pub(crate) fn text_muted_color(&self) -> Color32 {
        to_color32(mix_rgb(self.text, self.surface, 0.46))
    }

    /// Disabled control labels and icons.
    pub(crate) fn disabled_text_color(&self) -> Color32 {
        to_color32(mix_rgb(self.text, self.surface, 0.60))
    }

    pub(crate) fn accent_color(&self) -> Color32 {
        to_color32(self.accent)
    }

    /// Primary and focus ring color, aligned with the palette accent.
    pub(crate) fn border_focus_color(&self) -> Color32 {
        self.accent_color()
    }

    /// Text color drawn on top of an accent fill.
    pub(crate) fn accent_contrast_color(&self) -> Color32 {
        contrast_color(self.accent)
    }

    pub(crate) fn danger_color(&self) -> Color32 {
        to_color32(self.danger)
    }

    /// Text color drawn on top of a danger fill.
    pub(crate) fn danger_contrast_color(&self) -> Color32 {
        contrast_color(self.danger)
    }

    /// Errors and disconnected states.
    pub(crate) fn alert_color(&self) -> Color32 {
        self.danger_color()
    }

    /// Pending states and warnings.
    pub(crate) fn warn_color(&self) -> Color32 {
        to_color32(color::ACCENT_WARN)
    }

    pub(crate) fn cursor_color(&self) -> Color32 {
        to_color32(self.cursor)
    }

    pub(crate) fn terminal_bg_color(&self) -> Color32 {
        to_color32(self.terminal_bg)
    }

    /// SSH status and online nodes.
    pub(crate) fn ssh_accent_color(&self) -> Color32 {
        to_color32(color::ACCENT_SSH)
    }

    /// Kubernetes context and cluster status.
    pub(crate) fn k8s_accent_color(&self) -> Color32 {
        to_color32(color::ACCENT_K8S)
    }

    /// File transfers and SFTP endpoints.
    pub(crate) fn sftp_accent_color(&self) -> Color32 {
        to_color32(color::ACCENT_SFTP)
    }

    pub(crate) fn is_dark(&self) -> bool {
        design::luminance(self.surface) < 140.0
    }

    /// Translate the palette into the egui style used by standard widgets.
    ///
    /// Islands geometry from DESIGN.md: 8px window and island corners, 6px
    /// widget corners, 1px borders, zero hover expansion, a `border` outline
    /// for inputs, `hover` on hover, `pressed` on press, and `accent` for
    /// selection and focus.
    pub(crate) fn to_visuals(&self) -> egui::Visuals {
        let dark = self.is_dark();
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        let surface = self.surface_color();
        let panel = self.panel_color();
        let border = self.border_color();
        let text = self.text_color();
        let accent = self.accent_color();
        let danger = self.danger_color();
        let selection = self.selected_color();
        let hover = self.hover_color();
        let pressed = self.pressed_color();
        let disabled_text = self.disabled_text_color();

        visuals.dark_mode = dark;
        visuals.override_text_color = Some(text);
        visuals.panel_fill = surface;
        visuals.window_fill = panel;
        visuals.window_stroke = Stroke::new(dim::HAIRLINE, border);
        visuals.window_corner_radius = CornerRadius::same(dim::ISLAND_RADIUS as u8);
        visuals.window_shadow = WINDOW_SHADOW;
        visuals.popup_shadow = POPUP_SHADOW;
        visuals.menu_corner_radius = CornerRadius::same(dim::ISLAND_RADIUS as u8);
        visuals.extreme_bg_color = surface;
        visuals.text_edit_bg_color = Some(surface);
        visuals.faint_bg_color = to_color32(mix_rgb(self.surface, self.text, 0.06));
        visuals.code_bg_color = to_color32(mix_rgb(self.surface, self.text, 0.10));
        visuals.hyperlink_color = accent;
        visuals.error_fg_color = danger;
        visuals.warn_fg_color = self.warn_color();
        visuals.selection = Selection {
            bg_fill: selection,
            stroke: Stroke::new(dim::HAIRLINE, accent),
        };
        visuals.weak_text_color = Some(disabled_text);
        visuals.text_cursor.stroke = Stroke::new(dim::FOCUS_RING_WIDTH * 2.0, self.cursor_color());

        let corner = CornerRadius::same(dim::BUTTON_RADIUS as u8);
        let border_stroke = Stroke::new(dim::HAIRLINE, border);
        visuals.widgets.noninteractive = WidgetVisuals {
            bg_fill: surface,
            weak_bg_fill: surface,
            bg_stroke: border_stroke,
            fg_stroke: Stroke::new(dim::HAIRLINE, text),
            corner_radius: corner,
            expansion: 0.0,
        };
        visuals.widgets.inactive = WidgetVisuals {
            bg_fill: panel,
            weak_bg_fill: panel,
            bg_stroke: border_stroke,
            fg_stroke: Stroke::new(dim::HAIRLINE, text),
            corner_radius: corner,
            expansion: 0.0,
        };
        visuals.widgets.hovered = WidgetVisuals {
            bg_fill: hover,
            weak_bg_fill: hover,
            bg_stroke: border_stroke,
            fg_stroke: Stroke::new(dim::HAIRLINE, text),
            corner_radius: corner,
            expansion: 0.0,
        };
        visuals.widgets.active = WidgetVisuals {
            bg_fill: pressed,
            weak_bg_fill: pressed,
            bg_stroke: Stroke::new(dim::HAIRLINE, accent),
            fg_stroke: Stroke::new(dim::HAIRLINE, text),
            corner_radius: corner,
            expansion: 0.0,
        };
        visuals.widgets.open = WidgetVisuals {
            bg_fill: hover,
            weak_bg_fill: hover,
            bg_stroke: border_stroke,
            fg_stroke: Stroke::new(dim::HAIRLINE, text),
            corner_radius: corner,
            expansion: 0.0,
        };
        visuals
    }
}

fn contrast_color(rgb: Rgb) -> Color32 {
    if design::luminance(rgb) > 140.0 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// Map the sixteen ANSI `NamedColor` variants (plus their dim variants, which
/// reuse the base color) onto the 16-entry `ansi` table. The semantic named
/// colors (foreground, background, cursor, light/dim foreground) are handled
/// by [`Palette::terminal_color`] before this runs; anything unexpected falls
/// back to light white.
fn ansi_table_index(named: NamedColor) -> u8 {
    match named {
        NamedColor::Black => 0,
        NamedColor::Red => 1,
        NamedColor::Green => 2,
        NamedColor::Yellow => 3,
        NamedColor::Blue => 4,
        NamedColor::Magenta => 5,
        NamedColor::Cyan => 6,
        NamedColor::White => 7,
        NamedColor::LightBlack => 8,
        NamedColor::LightRed => 9,
        NamedColor::LightGreen => 10,
        NamedColor::LightYellow => 11,
        NamedColor::LightBlue => 12,
        NamedColor::LightMagenta => 13,
        NamedColor::LightCyan => 14,
        NamedColor::LightWhite => 15,
        NamedColor::DimBlack => 0,
        NamedColor::DimRed => 1,
        NamedColor::DimGreen => 2,
        NamedColor::DimYellow => 3,
        NamedColor::DimBlue => 4,
        NamedColor::DimMagenta => 5,
        NamedColor::DimCyan => 6,
        NamedColor::DimWhite => 7,
        _ => 15,
    }
}

const ANSI_16: [Rgb; 16] = [
    [26, 29, 36],
    [224, 108, 117],
    [152, 195, 121],
    [229, 192, 123],
    [97, 175, 239],
    [198, 120, 221],
    [86, 182, 194],
    [200, 206, 214],
    [90, 99, 112],
    [255, 123, 131],
    [178, 222, 148],
    [247, 214, 143],
    [125, 196, 255],
    [222, 152, 245],
    [112, 208, 220],
    [245, 247, 250],
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ThemePreset {
    #[default]
    RovikDark,
    RovikLight,
    Graphite,
    SolarizedLight,
    HighContrast,
    Custom,
}

impl ThemePreset {
    pub(crate) const ALL: [Self; 6] = [
        Self::RovikDark,
        Self::RovikLight,
        Self::Graphite,
        Self::SolarizedLight,
        Self::HighContrast,
        Self::Custom,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::RovikDark => "Rovik Dark",
            Self::RovikLight => "Rovik Light",
            Self::Graphite => "Graphite",
            Self::SolarizedLight => "Solarized Light",
            Self::HighContrast => "High Contrast",
            Self::Custom => "Custom",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum CursorStyle {
    #[default]
    Block,
    Underline,
    Bar,
}

impl CursorStyle {
    pub(crate) const ALL: [Self; 3] = [Self::Block, Self::Underline, Self::Bar];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Block => "Block",
            Self::Underline => "Underline",
            Self::Bar => "Bar",
        }
    }
}

pub(crate) fn mix_color(from: Color32, to: Color32, amount: f32) -> Color32 {
    let amount = amount.clamp(0.0, 1.0);
    let mix = |start: u8, end: u8| -> u8 {
        (f32::from(start) + (f32::from(end) - f32::from(start)) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color32::from_rgb(
        mix(from.r(), to.r()),
        mix(from.g(), to.g()),
        mix(from.b(), to.b()),
    )
}
