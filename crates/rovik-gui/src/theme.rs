//! Theme presets, editable palettes, fonts, and persisted GUI settings.
//!
//! Settings are plain data so they can be tested and stored without an egui
//! context. `GuiSettings` owns the active palette, terminal typography, and
//! cursor preferences; `Palette::to_visuals` maps the palette onto egui. The
//! UI chrome uses JetBrains New UI (Islands) geometry while every color is
//! derived from the active palette so light and high-contrast presets stay
//! readable. Submodules separate fonts, palette/visuals, style application,
//! and persisted settings.

mod fonts;
mod palette;
mod settings;
mod style;
#[cfg(test)]
mod tests;

pub(crate) use fonts::{
    font_family_medium, font_family_mono_bold, font_medium, font_semibold, install_fonts,
};
pub(crate) use palette::{
    CursorStyle, POPUP_SHADOW, Palette, ThemePreset, WINDOW_SHADOW, mix_color,
};
pub(crate) use settings::GuiSettings;
pub(crate) use style::apply_style;
