use super::palette::{CursorStyle, Palette, ThemePreset};
use super::settings::{DEFAULT_FONT_SIZE, DEFAULT_LINE_HEIGHT, GuiSettings};
use crate::design::{color, dim, light_color, mix_rgb, text, to_color32};
use eframe::egui::{Color32, CornerRadius};
use rio_vt::config::colors::{AnsiColor, ColorRgb, NamedColor};

#[test]
fn presets_are_distinct_and_custom_has_no_preset_palette() {
    let mut seen = Vec::new();
    for preset in [
        ThemePreset::RovikDark,
        ThemePreset::RovikLight,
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
fn rovik_dark_uses_new_ui_hex_defaults() {
    let palette = Palette::rovik_dark();
    assert_eq!(palette.surface, color::BG_BASE);
    assert_eq!(palette.panel, color::BG_PANEL);
    assert_eq!(palette.border, color::BORDER_SUBTLE);
    assert_eq!(palette.hover, color::BG_HOVER);
    assert_eq!(palette.text, color::TEXT_PRIMARY);
    assert_eq!(palette.accent, color::ACCENT_BLUE);
    assert_eq!(palette.danger, color::ACCENT_ALERT);
    assert_eq!(palette.terminal_bg, color::BG_BASE);
    assert_eq!(palette.cursor, color::TEXT_PRIMARY);
    assert_eq!(palette.selection, color::BG_SELECTED);
    assert_eq!(palette.accent_color(), Color32::from_rgb(0x35, 0x74, 0xF0));
    assert_eq!(
        palette.text_secondary_color(),
        to_color32(mix_rgb(color::TEXT_PRIMARY, color::BG_BASE, 0.22))
    );
    assert_eq!(
        palette.text_muted_color(),
        to_color32(mix_rgb(color::TEXT_PRIMARY, color::BG_BASE, 0.46))
    );
    assert_eq!(
        palette.disabled_text_color(),
        to_color32(mix_rgb(color::TEXT_PRIMARY, color::BG_BASE, 0.60))
    );
    assert_eq!(
        palette.pressed_color(),
        to_color32(mix_rgb(color::BG_HOVER, color::TEXT_PRIMARY, 0.05))
    );
}

#[test]
fn rovik_light_uses_new_ui_light_defaults() {
    let palette = Palette::rovik_light();
    assert_eq!(palette.surface, light_color::BG_BASE);
    assert_eq!(palette.panel, light_color::BG_PANEL);
    assert_eq!(palette.border, light_color::BORDER_SUBTLE);
    assert_eq!(palette.hover, light_color::BG_HOVER);
    assert_eq!(palette.text, light_color::TEXT_PRIMARY);
    assert_eq!(palette.accent, color::ACCENT_BLUE);
    assert_eq!(palette.danger, color::ACCENT_ALERT);
    assert_eq!(palette.terminal_bg, light_color::BG_BASE);
    assert_eq!(palette.cursor, light_color::TEXT_PRIMARY);
    assert_eq!(palette.selection, light_color::BG_SELECTED);
    assert!(!palette.is_dark());
    assert_eq!(
        palette.text_secondary_color(),
        to_color32(mix_rgb(
            light_color::TEXT_PRIMARY,
            light_color::BG_BASE,
            0.22
        ))
    );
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
fn legacy_rovik_dark_palette_is_migrated_but_custom_palettes_stay() {
    let legacy = Palette::legacy_rovik_dark();
    assert!(legacy.is_legacy_rovik_dark());
    assert!(!Palette::rovik_dark().is_legacy_rovik_dark());

    let mut settings = GuiSettings {
        theme: ThemePreset::RovikDark,
        palette: legacy.clone(),
        ..GuiSettings::default()
    };
    assert!(settings.migrate_legacy_palette());
    assert_eq!(settings.palette, Palette::rovik_dark());
    assert!(!settings.migrate_legacy_palette());

    let mut custom = GuiSettings {
        theme: ThemePreset::Custom,
        palette: legacy,
        ..GuiSettings::default()
    };
    assert!(!custom.migrate_legacy_palette());
    assert!(custom.palette.is_legacy_rovik_dark());

    let mut solarized = GuiSettings {
        theme: ThemePreset::SolarizedLight,
        palette: Palette::legacy_rovik_dark(),
        ..GuiSettings::default()
    };
    assert!(solarized.migrate_legacy_palette());
    assert_eq!(
        solarized.palette,
        Palette::preset(ThemePreset::SolarizedLight).expect("solarized")
    );
}

#[test]
fn settings_defaults_and_clamping_cover_bounds_and_non_finite_values() {
    let defaults = GuiSettings::default();
    assert_eq!(defaults.theme, ThemePreset::RovikDark);
    assert_eq!(defaults.font_size, text::TERMINAL);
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
        palette.terminal_color(AnsiColor::Named(NamedColor::Foreground)),
        palette.terminal_fg
    );
    assert_eq!(
        palette.terminal_color(AnsiColor::Named(NamedColor::Background)),
        palette.terminal_bg
    );
    assert_eq!(
        palette.terminal_color(AnsiColor::Indexed(4)),
        palette.ansi[4]
    );
    assert_eq!(
        palette.terminal_color(AnsiColor::Spec(ColorRgb { r: 1, g: 2, b: 3 })),
        [1, 2, 3]
    );
    // Dim variants reuse the base ANSI color; dimming is a style flag.
    assert_eq!(
        palette.terminal_color(AnsiColor::Named(NamedColor::DimRed)),
        palette.ansi[1]
    );
    assert_eq!(
        palette.terminal_fg(AnsiColor::Named(NamedColor::Foreground)),
        to_color32(palette.terminal_fg)
    );
    assert_eq!(
        palette.terminal_bg(AnsiColor::Named(NamedColor::Background)),
        to_color32(palette.terminal_bg)
    );
}

#[test]
fn visuals_mapping_uses_palette_colors_and_new_ui_geometry() {
    let dark = Palette::rovik_dark();
    let dark_visuals = dark.to_visuals();
    assert!(dark_visuals.dark_mode);
    assert_eq!(dark_visuals.panel_fill, dark.surface_color());
    assert_eq!(dark_visuals.window_fill, dark.panel_color());
    assert_eq!(dark_visuals.override_text_color, Some(dark.text_color()));
    assert_eq!(dark_visuals.hyperlink_color, dark.accent_color());
    assert_eq!(dark_visuals.error_fg_color, dark.danger_color());
    assert_eq!(dark_visuals.window_corner_radius, CornerRadius::same(8));
    assert_eq!(dark_visuals.window_stroke.width, dim::HAIRLINE);
    assert_eq!(dark_visuals.widgets.hovered.expansion, 0.0);
    assert_eq!(
        dark_visuals.widgets.inactive.corner_radius,
        CornerRadius::same(6)
    );
    assert_eq!(dark_visuals.widgets.hovered.bg_fill, dark.hover_color());
    assert_eq!(dark_visuals.widgets.active.bg_fill, dark.pressed_color());
    assert_eq!(dark_visuals.selection.stroke.color, dark.accent_color());

    let light = Palette::solarized_light();
    let light_visuals = light.to_visuals();
    assert!(!light_visuals.dark_mode);
    assert_eq!(light_visuals.panel_fill, light.surface_color());
    assert_eq!(light_visuals.window_fill, light.panel_color());
    assert_eq!(light_visuals.override_text_color, Some(light.text_color()));
}
