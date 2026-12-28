//! Customization panel for themes, terminal colors, typography, and cursor.
//!
//! The panel mutates only the passed [`GuiSettings`] and reports whether
//! anything changed so the app can reapply visuals and persist settings.
//!
//! Settings are organized into functional groups similar to IntelliJ IDEA's
//! settings dialog: Appearance, Terminal, Editor, and Startup.

use eframe::egui::{self, Align, Layout, RichText, ScrollArea, Slider, Ui, Vec2};

use crate::design::{Rgb, space, text};
use crate::ids;
use crate::theme::{CursorStyle, GuiSettings, Palette, ThemePreset};
use crate::widgets::{ButtonKind, button};

type ColorField = fn(&mut GuiSettings) -> &mut Rgb;

const UI_COLOR_LABELS: [(&str, ColorField); 11] = [
    ("Surface", |settings| &mut settings.palette.surface),
    ("Panel", |settings| &mut settings.palette.panel),
    ("Border", |settings| &mut settings.palette.border),
    ("Hover", |settings| &mut settings.palette.hover),
    ("Selection", |settings| &mut settings.palette.selection),
    ("Text", |settings| &mut settings.palette.text),
    ("Accent", |settings| &mut settings.palette.accent),
    ("Danger", |settings| &mut settings.palette.danger),
    ("Terminal fg", |settings| &mut settings.palette.terminal_fg),
    ("Terminal bg", |settings| &mut settings.palette.terminal_bg),
    ("Cursor", |settings| &mut settings.palette.cursor),
];

/// Inline two-step confirmation state for the destructive reset action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ResetConfirmation {
    armed: bool,
}

impl ResetConfirmation {
    pub(crate) fn is_armed(self) -> bool {
        self.armed
    }

    pub(crate) fn trigger(&mut self) {
        self.armed = true;
    }

    pub(crate) fn cancel(&mut self) {
        self.armed = false;
    }

    pub(crate) fn reset(&mut self) {
        self.armed = false;
    }

    /// Consume an armed confirmation. Returns false when not armed.
    pub(crate) fn confirm(&mut self) -> bool {
        let armed = self.armed;
        self.armed = false;
        armed
    }
}

fn section_title(ui: &mut Ui, title: &str, palette: &Palette) {
    ui.label(
        RichText::new(title)
            .size(text::SMALL)
            .strong()
            .color(palette.text_muted_color()),
    );
}

/// Render the settings panel and return true when settings changed.
///
/// Settings are grouped into functional sections:
/// - Appearance: Theme, UI colors, ANSI colors
/// - Terminal: Font size, Line height, Scrollback, Cursor style
/// - Startup: Open last project on startup
/// - Actions: Reset to defaults
///
/// Numeric fields are sanitized before returning. The panel is meant to live
/// inside a side panel or scroll area owned by the caller.
pub(crate) fn settings_panel(
    ui: &mut Ui,
    settings: &mut GuiSettings,
    reset: &mut ResetConfirmation,
) -> bool {
    let mut changed = false;
    let mut palette = settings.palette.clone();
    ScrollArea::vertical()
        .id_salt(ids::SETTINGS_SCROLL)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::new(0.0, space::TWO);

            // ---- Appearance ----
            section_title(ui, "Appearance", &palette);
            ui.add_space(space::ONE);

            // Theme
            let mut selected_preset = settings.theme;
            egui::ComboBox::from_id_salt(ids::THEME_PRESET_COMBO)
                .selected_text(selected_preset.label())
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for preset in ThemePreset::ALL {
                        ui.selectable_value(&mut selected_preset, preset, preset.label());
                    }
                });
            if selected_preset != settings.theme {
                settings.apply_preset(selected_preset);
                palette = settings.palette.clone();
                changed = true;
            }
            ui.add_space(space::ONE);

            section_title(ui, "UI colors", &palette);
            ui.add_space(space::ONE);
            let palette_before = settings.palette.clone();
            egui::Grid::new(ids::UI_COLORS_GRID)
                .num_columns(2)
                .spacing([space::TWO, space::ONE])
                .show(ui, |ui| {
                    for (label, field) in UI_COLOR_LABELS {
                        ui.label(
                            RichText::new(label)
                                .size(text::SMALL)
                                .color(palette.text_secondary_color()),
                        );
                        ui.color_edit_button_srgb(field(settings));
                        ui.end_row();
                    }
                });
            if settings.palette != palette_before {
                settings.mark_palette_custom();
                palette = settings.palette.clone();
                changed = true;
            }
            ui.add_space(space::ONE);

            section_title(ui, "ANSI colors", &palette);
            ui.add_space(space::ONE);
            egui::Grid::new(ids::ANSI_COLORS_GRID)
                .num_columns(8)
                .spacing([space::ONE, space::ONE])
                .show(ui, |ui| {
                    for (index, color) in settings.palette.ansi.iter_mut().enumerate() {
                        ui.color_edit_button_srgb(color)
                            .on_hover_text(format!("ANSI color {index}"));
                        if (index + 1) % 8 == 0 {
                            ui.end_row();
                        }
                    }
                });
            if settings.palette != palette_before {
                settings.mark_palette_custom();
                palette = settings.palette.clone();
                changed = true;
            }

            ui.add_space(space::THREE);

            // ---- Terminal ----
            section_title(ui, "Terminal", &palette);
            ui.add_space(space::ONE);

            if ui
                .add(
                    Slider::new(
                        &mut settings.font_size,
                        GuiSettings::MIN_FONT_SIZE..=GuiSettings::MAX_FONT_SIZE,
                    )
                    .text(
                        RichText::new("Font size")
                            .size(text::SMALL)
                            .color(palette.text_color()),
                    )
                    .step_by(0.5),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    Slider::new(
                        &mut settings.line_height,
                        GuiSettings::MIN_LINE_HEIGHT..=GuiSettings::MAX_LINE_HEIGHT,
                    )
                    .text(
                        RichText::new("Line height")
                            .size(text::SMALL)
                            .color(palette.text_color()),
                    )
                    .step_by(0.05),
                )
                .changed()
            {
                changed = true;
            }
            if ui
                .add(
                    Slider::new(
                        &mut settings.scrollback,
                        GuiSettings::MIN_SCROLLBACK..=GuiSettings::MAX_SCROLLBACK,
                    )
                    .text(
                        RichText::new("Scrollback lines")
                            .size(text::SMALL)
                            .color(palette.text_color()),
                    )
                    .logarithmic(true),
                )
                .changed()
            {
                changed = true;
            }
            ui.label(
                RichText::new("Scrollback capacity applies to newly opened tabs.")
                    .size(text::META)
                    .color(palette.text_muted_color()),
            );

            ui.add_space(space::ONE);
            let mut cursor_style = settings.cursor_style;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Cursor style")
                        .size(text::SMALL)
                        .color(palette.text_secondary_color()),
                );
                egui::ComboBox::from_id_salt(ids::CURSOR_STYLE_COMBO)
                    .selected_text(cursor_style.label())
                    .show_ui(ui, |ui| {
                        for style in CursorStyle::ALL {
                            ui.selectable_value(&mut cursor_style, style, style.label());
                        }
                    });
            });
            if cursor_style != settings.cursor_style {
                settings.cursor_style = cursor_style;
                changed = true;
            }
            if ui
                .checkbox(
                    &mut settings.cursor_blink,
                    RichText::new("Blink cursor")
                        .size(text::SMALL)
                        .color(palette.text_color()),
                )
                .changed()
            {
                changed = true;
            }

            ui.add_space(space::THREE);

            // ---- Startup ----
            section_title(ui, "Startup", &palette);
            ui.add_space(space::ONE);
            if ui
                .checkbox(
                    &mut settings.open_last_project_on_startup,
                    RichText::new("Open last project on startup")
                        .size(text::SMALL)
                        .color(palette.text_color()),
                )
                .changed()
            {
                changed = true;
            }

            ui.add_space(space::THREE);

            // ---- Actions ----
            section_title(ui, "Actions", &palette);
            ui.add_space(space::ONE);
            if reset.is_armed() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Reset all settings?")
                            .size(text::SMALL)
                            .color(palette.text_secondary_color()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let confirm_clicked =
                            button(ui, "Confirm", ButtonKind::Danger, &palette, true).clicked();
                        let cancel_clicked =
                            button(ui, "Cancel", ButtonKind::Secondary, &palette, true).clicked();
                        if confirm_clicked && reset.confirm() {
                            *settings = GuiSettings::default();
                            palette = settings.palette.clone();
                            changed = true;
                        }
                        if cancel_clicked {
                            reset.cancel();
                        }
                    });
                });
            } else if button(
                ui,
                "Reset to defaults",
                ButtonKind::Secondary,
                &palette,
                true,
            )
            .clicked()
            {
                reset.trigger();
            }
        });
    changed |= settings.sanitize();
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_confirmation_arms_cancels_and_confirms() {
        let mut reset = ResetConfirmation::default();
        assert!(!reset.is_armed());
        assert!(!reset.confirm());

        reset.trigger();
        assert!(reset.is_armed());
        reset.cancel();
        assert!(!reset.is_armed());
        assert!(!reset.confirm());

        reset.trigger();
        assert!(reset.confirm());
        assert!(!reset.is_armed());
        assert!(!reset.confirm());
    }

    #[test]
    fn color_grid_exposes_chrome_terminal_and_cursor_fields() {
        let names: Vec<&str> = UI_COLOR_LABELS.iter().map(|(label, _)| *label).collect();
        assert_eq!(
            names,
            vec![
                "Surface",
                "Panel",
                "Border",
                "Hover",
                "Selection",
                "Text",
                "Accent",
                "Danger",
                "Terminal fg",
                "Terminal bg",
                "Cursor",
            ]
        );
    }
}
