//! Theme presets, editable palettes, and persisted GUI settings.
//!
//! Settings are plain data so they can be tested and stored without an egui
//! context. `GuiSettings` owns the active palette, terminal typography, and
//! cursor preferences; `Palette::to_visuals` maps the palette onto egui.

use eframe::egui::style::{Selection, WidgetVisuals};
use eframe::egui::{self, Color32, Stroke};
use serde::{Deserialize, Serialize};
use vt100::Color;

pub(crate) type Rgb = [u8; 3];

const ANSI_CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
const DEFAULT_FONT_SIZE: f32 = 14.0;
const DEFAULT_LINE_HEIGHT: f32 = 1.25;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Palette {
    pub(crate) surface: Rgb,
    pub(crate) text: Rgb,
    pub(crate) accent: Rgb,
    pub(crate) danger: Rgb,
    pub(crate) terminal_fg: Rgb,
    pub(crate) terminal_bg: Rgb,
    pub(crate) cursor: Rgb,
    pub(crate) selection: Rgb,
    pub(crate) ansi: [Rgb; 16],
}

impl Palette {
    pub(crate) fn preset(preset: ThemePreset) -> Option<Self> {
        match preset {
            ThemePreset::RovikDark => Some(Self::rovik_dark()),
            ThemePreset::Graphite => Some(Self::graphite()),
            ThemePreset::SolarizedLight => Some(Self::solarized_light()),
            ThemePreset::HighContrast => Some(Self::high_contrast()),
            ThemePreset::Custom => None,
        }
    }

    fn rovik_dark() -> Self {
        Self {
            surface: [18, 22, 28],
            text: [222, 228, 236],
            accent: [77, 163, 255],
            danger: [255, 92, 92],
            terminal_fg: [214, 222, 235],
            terminal_bg: [12, 15, 20],
            cursor: [245, 197, 66],
            selection: [38, 79, 120],
            ansi: [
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
            ],
        }
    }

    fn graphite() -> Self {
        Self {
            surface: [32, 33, 36],
            text: [232, 234, 237],
            accent: [138, 180, 248],
            danger: [242, 139, 130],
            terminal_fg: [220, 223, 228],
            terminal_bg: [24, 25, 28],
            cursor: [255, 213, 79],
            selection: [64, 69, 78],
            ansi: [
                [40, 42, 46],
                [240, 113, 120],
                [142, 215, 142],
                [244, 200, 105],
                [121, 178, 255],
                [203, 143, 245],
                [103, 210, 215],
                [214, 216, 220],
                [110, 114, 122],
                [255, 143, 148],
                [168, 236, 168],
                [255, 222, 140],
                [150, 198, 255],
                [224, 174, 255],
                [132, 232, 236],
                [250, 251, 252],
            ],
        }
    }

    fn solarized_light() -> Self {
        Self {
            surface: [238, 232, 213],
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

    pub(crate) fn terminal_color(&self, color: Color, default: Rgb) -> Rgb {
        match color {
            Color::Default => default,
            Color::Idx(index) => self.indexed(index),
            Color::Rgb(red, green, blue) => [red, green, blue],
        }
    }

    pub(crate) fn terminal_fg(&self, color: Color) -> Color32 {
        to_color32(self.terminal_color(color, self.terminal_fg))
    }

    pub(crate) fn terminal_bg(&self, color: Color) -> Color32 {
        to_color32(self.terminal_color(color, self.terminal_bg))
    }

    pub(crate) fn surface_color(&self) -> Color32 {
        to_color32(self.surface)
    }

    pub(crate) fn text_color(&self) -> Color32 {
        to_color32(self.text)
    }

    pub(crate) fn accent_color(&self) -> Color32 {
        to_color32(self.accent)
    }

    pub(crate) fn danger_color(&self) -> Color32 {
        to_color32(self.danger)
    }

    pub(crate) fn cursor_color(&self) -> Color32 {
        to_color32(self.cursor)
    }

    pub(crate) fn terminal_bg_color(&self) -> Color32 {
        to_color32(self.terminal_bg)
    }

    pub(crate) fn warn_color(&self) -> Color32 {
        to_color32(mix_rgb(self.accent, self.danger, 0.5))
    }

    pub(crate) fn is_dark(&self) -> bool {
        luminance(self.surface) < 140.0
    }

    /// Translate the palette into the full egui style used by widgets.
    pub(crate) fn to_visuals(&self) -> egui::Visuals {
        let dark = self.is_dark();
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        let surface = self.surface_color();
        let text = self.text_color();
        let accent = self.accent_color();
        let danger = self.danger_color();
        let selection = to_color32(self.selection);
        let border = to_color32(mix_rgb(self.surface, self.text, 0.24));
        let disabled_text = mix_color(text, surface, 0.45);

        visuals.dark_mode = dark;
        visuals.override_text_color = Some(text);
        visuals.panel_fill = surface;
        visuals.window_fill = to_color32(mix_rgb(self.surface, self.text, 0.04));
        visuals.window_stroke = Stroke::new(1.0_f32, border);
        visuals.extreme_bg_color = self.terminal_bg_color();
        visuals.text_edit_bg_color =
            Some(to_color32(mix_rgb(self.surface, self.terminal_bg, 0.65)));
        visuals.faint_bg_color = to_color32(mix_rgb(self.surface, self.text, 0.06));
        visuals.code_bg_color = to_color32(mix_rgb(self.surface, self.text, 0.10));
        visuals.hyperlink_color = accent;
        visuals.error_fg_color = danger;
        visuals.warn_fg_color = self.warn_color();
        visuals.selection = Selection {
            bg_fill: selection,
            stroke: Stroke::new(
                1.0_f32,
                to_color32(mix_rgb(self.selection, self.text, 0.35)),
            ),
        };
        visuals.window_corner_radius = egui::CornerRadius::same(6);

        let corner = egui::CornerRadius::same(4);
        visuals.widgets.noninteractive = WidgetVisuals {
            bg_fill: surface,
            weak_bg_fill: surface,
            bg_stroke: Stroke::new(1.0_f32, border),
            fg_stroke: Stroke::new(1.0_f32, text),
            corner_radius: corner,
            expansion: 0.0,
        };
        let inactive_fill = to_color32(mix_rgb(self.surface, self.text, 0.10));
        visuals.widgets.inactive = WidgetVisuals {
            bg_fill: inactive_fill,
            weak_bg_fill: inactive_fill,
            bg_stroke: Stroke::new(1.0_f32, border),
            fg_stroke: Stroke::new(1.0_f32, text),
            corner_radius: corner,
            expansion: 0.0,
        };
        let hovered_fill = to_color32(mix_rgb(self.surface, self.accent, 0.32));
        visuals.widgets.hovered = WidgetVisuals {
            bg_fill: hovered_fill,
            weak_bg_fill: hovered_fill,
            bg_stroke: Stroke::new(1.0_f32, accent),
            fg_stroke: Stroke::new(1.5_f32, text),
            corner_radius: corner,
            expansion: 1.0,
        };
        let active_text = if luminance(self.accent) > 140.0 {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        visuals.widgets.active = WidgetVisuals {
            bg_fill: accent,
            weak_bg_fill: accent,
            bg_stroke: Stroke::new(1.0_f32, accent),
            fg_stroke: Stroke::new(1.5_f32, active_text),
            corner_radius: corner,
            expansion: 1.0,
        };
        visuals.widgets.open = visuals.widgets.inactive;
        visuals.text_cursor.stroke = Stroke::new(2.0_f32, self.cursor_color());
        visuals.weak_text_color = Some(disabled_text);
        visuals
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum ThemePreset {
    #[default]
    RovikDark,
    Graphite,
    SolarizedLight,
    HighContrast,
    Custom,
}

impl ThemePreset {
    pub(crate) const ALL: [Self; 5] = [
        Self::RovikDark,
        Self::Graphite,
        Self::SolarizedLight,
        Self::HighContrast,
        Self::Custom,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::RovikDark => "Rovik Dark",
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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct GuiSettings {
    pub(crate) theme: ThemePreset,
    pub(crate) palette: Palette,
    pub(crate) font_size: f32,
    pub(crate) line_height: f32,
    pub(crate) scrollback: usize,
    pub(crate) cursor_style: CursorStyle,
    pub(crate) cursor_blink: bool,
}

impl GuiSettings {
    pub(crate) const SETTINGS_KEY: &'static str = "rovik.gui.settings";
    pub(crate) const MIN_FONT_SIZE: f32 = 8.0;
    pub(crate) const MAX_FONT_SIZE: f32 = 32.0;
    pub(crate) const MIN_LINE_HEIGHT: f32 = 1.0;
    pub(crate) const MAX_LINE_HEIGHT: f32 = 2.0;
    pub(crate) const MIN_SCROLLBACK: usize = 100;
    pub(crate) const MAX_SCROLLBACK: usize = 100_000;

    pub(crate) fn apply_preset(&mut self, preset: ThemePreset) {
        if let Some(palette) = Palette::preset(preset) {
            self.palette = palette;
        }
        self.theme = preset;
    }

    /// Mark the palette as custom after a color edit.
    pub(crate) fn mark_palette_custom(&mut self) {
        self.theme = ThemePreset::Custom;
    }

    /// Clamp numeric fields into supported ranges and replace non-finite values.
    ///
    /// Returns true when any field changed.
    pub(crate) fn sanitize(&mut self) -> bool {
        let before = self.clone();
        if !self.font_size.is_finite() {
            self.font_size = DEFAULT_FONT_SIZE;
        }
        self.font_size = self
            .font_size
            .clamp(Self::MIN_FONT_SIZE, Self::MAX_FONT_SIZE);
        if !self.line_height.is_finite() {
            self.line_height = DEFAULT_LINE_HEIGHT;
        }
        self.line_height = self
            .line_height
            .clamp(Self::MIN_LINE_HEIGHT, Self::MAX_LINE_HEIGHT);
        self.scrollback = self
            .scrollback
            .clamp(Self::MIN_SCROLLBACK, Self::MAX_SCROLLBACK);
        *self != before
    }
}

impl Default for GuiSettings {
    fn default() -> Self {
        Self {
            theme: ThemePreset::RovikDark,
            palette: Palette::rovik_dark(),
            font_size: DEFAULT_FONT_SIZE,
            line_height: DEFAULT_LINE_HEIGHT,
            scrollback: 5000,
            cursor_style: CursorStyle::Block,
            cursor_blink: true,
        }
    }
}

pub(crate) fn to_color32(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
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

pub(crate) fn mix_rgb(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    let amount = amount.clamp(0.0, 1.0);
    let mix = |start: u8, end: u8| -> u8 {
        (f32::from(start) + (f32::from(end) - f32::from(start)) * amount)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        mix(from[0], to[0]),
        mix(from[1], to[1]),
        mix(from[2], to[2]),
    ]
}

fn luminance(rgb: Rgb) -> f32 {
    0.299 * f32::from(rgb[0]) + 0.587 * f32::from(rgb[1]) + 0.114 * f32::from(rgb[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_distinct_and_custom_has_no_preset_palette() {
        let mut seen = Vec::new();
        for preset in [
            ThemePreset::RovikDark,
            ThemePreset::Graphite,
            ThemePreset::SolarizedLight,
            ThemePreset::HighContrast,
        ] {
            let palette = Palette::preset(preset).expect("preset palette");
            assert!(!seen.contains(&palette), "duplicate palette for {preset:?}");
            assert_eq!(palette.ansi.len(), 16);
            seen.push(palette);
        }
        assert!(Palette::preset(ThemePreset::Custom).is_none());
        assert_eq!(ThemePreset::default(), ThemePreset::RovikDark);
    }

    #[test]
    fn applying_presets_and_editing_palette_switches_to_custom() {
        let mut settings = GuiSettings::default();
        assert_eq!(settings.theme, ThemePreset::RovikDark);

        settings.apply_preset(ThemePreset::SolarizedLight);
        assert_eq!(settings.theme, ThemePreset::SolarizedLight);
        assert_eq!(
            settings.palette,
            Palette::preset(ThemePreset::SolarizedLight).expect("solarized")
        );

        settings.palette.accent = [1, 2, 3];
        settings.mark_palette_custom();
        assert_eq!(settings.theme, ThemePreset::Custom);
        assert_eq!(settings.palette.accent, [1, 2, 3]);

        settings.apply_preset(ThemePreset::Custom);
        assert_eq!(settings.theme, ThemePreset::Custom);
        assert_eq!(settings.palette.accent, [1, 2, 3]);
    }

    #[test]
    fn settings_defaults_and_clamping_cover_bounds_and_non_finite_values() {
        let defaults = GuiSettings::default();
        assert_eq!(defaults.theme, ThemePreset::RovikDark);
        assert_eq!(defaults.font_size, 14.0);
        assert_eq!(defaults.line_height, 1.25);
        assert_eq!(defaults.scrollback, 5000);
        assert_eq!(defaults.cursor_style, CursorStyle::Block);
        assert!(defaults.cursor_blink);
        let mut unchanged = defaults.clone();
        assert!(!unchanged.sanitize());

        let mut settings = GuiSettings {
            font_size: 100.0,
            line_height: 0.1,
            scrollback: 1,
            ..GuiSettings::default()
        };
        assert!(settings.sanitize());
        assert_eq!(settings.font_size, GuiSettings::MAX_FONT_SIZE);
        assert_eq!(settings.line_height, GuiSettings::MIN_LINE_HEIGHT);
        assert_eq!(settings.scrollback, GuiSettings::MIN_SCROLLBACK);

        let mut settings = GuiSettings {
            font_size: -5.0,
            line_height: 99.0,
            scrollback: usize::MAX,
            ..GuiSettings::default()
        };
        assert!(settings.sanitize());
        assert_eq!(settings.font_size, GuiSettings::MIN_FONT_SIZE);
        assert_eq!(settings.line_height, GuiSettings::MAX_LINE_HEIGHT);
        assert_eq!(settings.scrollback, GuiSettings::MAX_SCROLLBACK);

        let mut settings = GuiSettings {
            font_size: f32::NAN,
            line_height: f32::INFINITY,
            ..GuiSettings::default()
        };
        assert!(settings.sanitize());
        assert_eq!(settings.font_size, DEFAULT_FONT_SIZE);
        assert_eq!(settings.line_height, DEFAULT_LINE_HEIGHT);
    }

    #[test]
    fn terminal_color_mapping_handles_ansi_cube_grayscale_rgb_and_default() {
        let palette = Palette::rovik_dark();

        assert_eq!(palette.indexed(1), palette.ansi[1]);
        assert_eq!(palette.indexed(15), palette.ansi[15]);
        assert_eq!(palette.indexed(16), [0, 0, 0]);
        assert_eq!(palette.indexed(196), [255, 0, 0]);
        assert_eq!(palette.indexed(231), [255, 255, 255]);
        assert_eq!(palette.indexed(232), [8, 8, 8]);
        assert_eq!(palette.indexed(255), [238, 238, 238]);

        assert_eq!(
            palette.terminal_color(Color::Default, palette.terminal_fg),
            palette.terminal_fg
        );
        assert_eq!(
            palette.terminal_color(Color::Idx(4), palette.terminal_fg),
            palette.ansi[4]
        );
        assert_eq!(
            palette.terminal_color(Color::Rgb(1, 2, 3), palette.terminal_fg),
            [1, 2, 3]
        );
        assert_eq!(
            palette.terminal_fg(Color::Default),
            to_color32(palette.terminal_fg)
        );
        assert_eq!(
            palette.terminal_bg(Color::Default),
            to_color32(palette.terminal_bg)
        );
    }

    #[test]
    fn visuals_mapping_uses_palette_colors_and_lightness() {
        let dark = Palette::rovik_dark();
        let dark_visuals = dark.to_visuals();
        assert!(dark_visuals.dark_mode);
        assert_eq!(dark_visuals.panel_fill, dark.surface_color());
        assert_eq!(dark_visuals.override_text_color, Some(dark.text_color()));
        assert_eq!(dark_visuals.hyperlink_color, dark.accent_color());
        assert_eq!(dark_visuals.error_fg_color, dark.danger_color());

        let light = Palette::solarized_light();
        let light_visuals = light.to_visuals();
        assert!(!light_visuals.dark_mode);
        assert_eq!(light_visuals.panel_fill, light.surface_color());
    }
}
