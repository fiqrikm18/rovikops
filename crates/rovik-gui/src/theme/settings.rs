//! Persisted GUI settings, theme presets, and cursor style selection.

use serde::{Deserialize, Serialize};

use crate::design::text;

use super::palette::{CursorStyle, Palette, ThemePreset};

pub(super) const DEFAULT_FONT_SIZE: f32 = text::TERMINAL;
pub(super) const DEFAULT_LINE_HEIGHT: f32 = 1.25;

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
    /// Open the last project on startup when true; show select-project dialog when false.
    pub(crate) open_last_project_on_startup: bool,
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

    /// Refresh built-in presets from their current definitions.
    ///
    /// This migrates stored Standard Slate Rovik Dark palettes to New UI Dark
    /// and fills the chrome fields for older Graphite, Solarized Light, and
    /// High Contrast settings. Custom palettes keep their stored values.
    /// Returns true when the palette changed.
    pub(crate) fn migrate_legacy_palette(&mut self) -> bool {
        if self.theme == ThemePreset::Custom {
            return false;
        }
        let stored_legacy = self.palette.is_legacy_rovik_dark();
        let Some(current) = Palette::preset(self.theme) else {
            return false;
        };
        if !stored_legacy && self.palette == current {
            return false;
        }
        self.palette = current;
        true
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
            open_last_project_on_startup: true,
        }
    }
}
