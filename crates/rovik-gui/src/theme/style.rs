//! Applies palette colors, typography, and spacing to the egui context.

use eframe::egui::{self, FontFamily, FontId, TextStyle};

use crate::design::{dim, margin_all, space, text};

use super::fonts::{font_medium, font_semibold};
use super::palette::Palette;

/// Apply palette colors, typography, and spacing to the egui context.
pub(crate) fn apply_style(ctx: &egui::Context, palette: &Palette) {
    let visuals = palette.to_visuals();
    let theme = if visuals.dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style
            .text_styles
            .insert(TextStyle::Heading, font_semibold(text::SECTION_TITLE));
        style.text_styles.insert(
            TextStyle::Body,
            FontId::new(text::BODY, FontFamily::Proportional),
        );
        style
            .text_styles
            .insert(TextStyle::Button, font_medium(text::BODY));
        style.text_styles.insert(
            TextStyle::Small,
            FontId::new(text::META, FontFamily::Proportional),
        );
        style.text_styles.insert(
            TextStyle::Monospace,
            FontId::new(text::TERMINAL, FontFamily::Monospace),
        );
        style.spacing.item_spacing = egui::vec2(space::TWO, space::ONE);
        style.spacing.button_padding = egui::vec2(dim::BUTTON_PADDING_H, space::ONE);
        style.spacing.interact_size.y = dim::BUTTON_HEIGHT;
        style.spacing.window_margin = margin_all(space::FOUR);
        style.spacing.menu_margin = margin_all(space::TWO);
        style.spacing.scroll.floating = true;
        style.spacing.scroll.foreground_color = false;
        style.spacing.scroll.bar_width = dim::SCROLLBAR_WIDTH;
        style.spacing.scroll.floating_width = dim::SCROLLBAR_WIDTH;
        style.spacing.scroll.bar_inner_margin = space::ONE;
        style.spacing.scroll.bar_outer_margin = space::ONE;
    });
}
