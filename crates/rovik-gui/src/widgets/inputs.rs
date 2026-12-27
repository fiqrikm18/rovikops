//! Text and password inputs with framed focus treatment.

use eframe::egui::{
    self, Align, CornerRadius, FontFamily, FontId, Response, RichText, Stroke, StrokeKind,
    TextEdit, Ui, Vec2,
};

use crate::design::{dim, margin_xy, text};
use crate::theme::Palette;

use super::surfaces::paint_focus_ring;

/// Single-line text input with standard 28px height, 6px radius, 8px
/// horizontal padding, and accent focus outline.
pub(crate) fn text_input(
    ui: &mut Ui,
    value: &mut String,
    hint: &str,
    width: f32,
    palette: &Palette,
) -> Response {
    text_input_inner(ui, value, hint, width, palette, false)
}

/// Password variant of [`text_input`].
pub(crate) fn text_input_password(
    ui: &mut Ui,
    value: &mut String,
    hint: &str,
    width: f32,
    palette: &Palette,
) -> Response {
    text_input_inner(ui, value, hint, width, palette, true)
}

fn text_input_inner(
    ui: &mut Ui,
    value: &mut String,
    hint: &str,
    width: f32,
    palette: &Palette,
    password: bool,
) -> Response {
    let finite = width.is_finite();
    let inner_width = if finite {
        (width - dim::TEXT_INPUT_PADDING_H * 2.0).max(0.0)
    } else {
        f32::INFINITY
    };
    let min_width = if finite { width } else { 0.0 };
    // Paint the frame around the borderless TextEdit so the focused state
    // can use the shared focus-ring treatment with the text input radius.
    let background = ui.painter().add(egui::Shape::Noop);
    let response = ui.add(
        TextEdit::singleline(value)
            .hint_text(
                RichText::new(hint)
                    .size(text::BODY)
                    .color(palette.text_muted_color()),
            )
            .desired_width(inner_width)
            .min_size(Vec2::new(min_width, dim::TEXT_INPUT_HEIGHT))
            .margin(margin_xy(dim::TEXT_INPUT_PADDING_H, 0.0))
            .vertical_align(Align::Center)
            .font(FontId::new(text::BODY, FontFamily::Proportional))
            .text_color(palette.text_color())
            .password(password)
            .frame(false),
    );
    let corner = CornerRadius::same(dim::TEXT_INPUT_RADIUS as u8);
    ui.painter().set(
        background,
        egui::Shape::Rect(egui::epaint::RectShape::new(
            response.rect,
            corner,
            palette.surface_color(),
            Stroke::new(dim::HAIRLINE, palette.border_color()),
            StrokeKind::Inside,
        )),
    );
    if response.has_focus() {
        paint_focus_ring(ui.painter(), response.rect, corner, palette);
    }
    response
}
