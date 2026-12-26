//! Customization panel for themes, terminal colors, typography, and cursor.
//!
//! The panel mutates only the passed [`GuiSettings`] and reports whether
//! anything changed so the app can reapply visuals and persist settings.

use eframe::egui::{self, Color32, RichText, ScrollArea, Slider};

use crate::theme::{CursorStyle, GuiSettings, Rgb, ThemePreset};

type ColorField = fn(&mut GuiSettings) -> &mut Rgb;

const UI_COLOR_LABELS: [(&str, ColorField); 8] = [
    ("Surface", |settings| &mut settings.palette.surface),
    ("Text", |settings| &mut settings.palette.text),
    ("Accent", |settings| &mut settings.palette.accent),
    ("Danger", |settings| &mut settings.palette.danger),
    ("Terminal fg", |settings| &mut settings.palette.terminal_fg),
    ("Terminal bg", |settings| &mut settings.palette.terminal_bg),
    ("Cursor", |settings| &mut settings.palette.cursor),
    ("Selection", |settings| &mut settings.palette.selection),
];

fn section_header(ui: &mut egui::Ui, color: Color32, title: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).strong().color(color));
}

/// Render the settings panel and return true when settings changed.
///
/// Numeric fields are sanitized before returning. The panel is meant to live
/// inside a side panel or scroll area owned by the caller.
pub(crate) fn settings_panel(ui: &mut egui::Ui, settings: &mut GuiSettings) -> bool {
    let mut changed = false;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let text_color = settings.palette.text_color();
            let accent = settings.palette.accent_color();
            ui.heading(RichText::new("Settings").color(text_color));

            section_header(ui, accent, "Theme");
            let mut selected_preset = settings.theme;
            egui::ComboBox::from_id_salt("rovik_theme_preset")
                .selected_text(selected_preset.label())
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for preset in ThemePreset::ALL {
                        ui.selectable_value(&mut selected_preset, preset, preset.label());
                    }
                });
            if selected_preset != settings.theme {
                settings.apply_preset(selected_preset);
                changed = true;
            }

            let palette_before = settings.palette.clone();
            egui::Grid::new("rovik_ui_colors")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    for (label, field) in UI_COLOR_LABELS {
                        ui.label(label);
                        ui.color_edit_button_srgb(field(settings));
                        ui.end_row();
                    }
                });

            ui.add_space(4.0);
            ui.label(
                RichText::new("ANSI colors")
                    .small()
                    .color(text_color.gamma_multiply(0.75)),
            );
            egui::Grid::new("rovik_ansi_colors")
                .num_columns(8)
                .spacing([4.0, 4.0])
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
                changed = true;
            }

            section_header(ui, accent, "Terminal");
            if ui
                .add(
                    Slider::new(
                        &mut settings.font_size,
                        GuiSettings::MIN_FONT_SIZE..=GuiSettings::MAX_FONT_SIZE,
                    )
                    .text("Font size")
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
                    .text("Line height")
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
                    .text("Scrollback lines")
                    .logarithmic(true),
                )
                .changed()
            {
                changed = true;
            }
            ui.label(
                RichText::new("Scrollback capacity applies to newly opened tabs.")
                    .small()
                    .color(text_color.gamma_multiply(0.65)),
            );

            let mut cursor_style = settings.cursor_style;
            ui.horizontal(|ui| {
                ui.label("Cursor");
                egui::ComboBox::from_id_salt("rovik_cursor_style")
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
                .checkbox(&mut settings.cursor_blink, "Blink cursor")
                .changed()
            {
                changed = true;
            }

            ui.add_space(8.0);
            ui.separator();
            if ui.button("Reset to defaults").clicked() {
                *settings = GuiSettings::default();
                changed = true;
            }
        });
    changed |= settings.sanitize();
    changed
}
