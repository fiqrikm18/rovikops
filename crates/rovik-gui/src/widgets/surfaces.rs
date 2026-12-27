//! Frames, separators, headers, badges, focus rings, and empty states.

use eframe::egui::{
    self, Align, Color32, CornerRadius, FontFamily, FontId, Frame, Pos2, Rect, Response, RichText,
    Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::design::{dim, margin_all, space, text};
use crate::icons::{Icon, paint_icon};
use crate::theme::{self, Palette, font_medium, font_semibold, mix_color};

use super::buttons::{ButtonKind, button};

/// Rounded `bg-panel` island frame with a 1px border and no inner margin.
pub(crate) fn island_frame(palette: &Palette) -> Frame {
    Frame::NONE
        .fill(palette.panel_color())
        .stroke(Stroke::new(dim::HAIRLINE, palette.border_color()))
        .corner_radius(dim::ISLAND_RADIUS)
        .inner_margin(margin_all(0.0))
}

/// Dialog or settings window frame with 16px padding and an 8px radius.
pub(crate) fn dialog_frame(palette: &Palette) -> Frame {
    Frame::NONE
        .fill(palette.panel_color())
        .stroke(Stroke::new(dim::HAIRLINE, palette.border_color()))
        .corner_radius(dim::CARD_RADIUS)
        .inner_margin(margin_all(space::FOUR))
        .shadow(theme::WINDOW_SHADOW)
}

/// Modal frame with 16px padding, 8px radius, and a softer popup shadow.
pub(crate) fn modal_frame(palette: &Palette) -> Frame {
    Frame::NONE
        .fill(palette.panel_color())
        .stroke(Stroke::new(dim::HAIRLINE, palette.border_color()))
        .corner_radius(dim::CARD_RADIUS)
        .inner_margin(margin_all(space::FOUR))
        .shadow(theme::POPUP_SHADOW)
}

/// Paint a 1px horizontal hairline across the available width.
pub(crate) fn hairline(ui: &mut Ui, palette: &Palette) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, dim::HAIRLINE), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(dim::HAIRLINE, palette.border_color()),
    );
}

/// Status dot with the standard 8px diameter.
pub(crate) fn paint_dot(painter: &egui::Painter, center: Pos2, color: Color32) {
    painter.circle_filled(center, dim::STATUS_DOT_SIZE * 0.5, color);
}

/// Small muted uppercase section caption.
pub(crate) fn section_caption(ui: &mut Ui, title: &str, palette: &Palette) -> Response {
    ui.label(
        RichText::new(title.to_uppercase())
            .family(theme::font_family_medium())
            .size(text::META)
            .color(palette.text_muted_color()),
    )
}

/// Tool window header: title left, icon actions right, 40px tall.
pub(crate) fn tool_window_header(
    ui: &mut Ui,
    title: &str,
    palette: &Palette,
    actions: impl FnOnce(&mut Ui),
) {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), dim::TOOL_WINDOW_HEADER_HEIGHT),
        egui::Layout::left_to_right(Align::Center),
        |ui| {
            ui.add_space(space::THREE);
            ui.label(
                RichText::new(title)
                    .font(font_semibold(text::SECTION_TITLE))
                    .color(palette.text_color()),
            );
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(space::TWO);
                actions(ui);
            });
        },
    );
}

/// Paint the shared 1px accent focus ring, offset 1px outside `rect`.
pub(crate) fn paint_focus_ring(
    painter: &egui::Painter,
    rect: Rect,
    radius: CornerRadius,
    palette: &Palette,
) {
    let ring = rect.expand(dim::FOCUS_RING_OFFSET);
    painter.rect_stroke(
        ring,
        radius,
        Stroke::new(dim::FOCUS_RING_WIDTH, palette.border_focus_color()),
        StrokeKind::Outside,
    );
}

/// Non-interactive pill badge tinted with a protocol accent.
pub(crate) fn badge(ui: &mut Ui, label: &str, accent: Color32, palette: &Palette) {
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font_medium(text::META), accent);
    let width = galley.size().x + dim::BADGE_PADDING_H * 2.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, dim::BADGE_HEIGHT), Sense::hover());
    let radius = CornerRadius::same(dim::BADGE_RADIUS as u8);
    let fill = mix_color(palette.panel_color(), accent, 0.16);
    let painter = ui.painter();
    painter.rect_filled(rect, radius, fill);
    let pos = rect.center() - galley.size() * 0.5;
    painter.galley(pos, galley, accent);
}

/// Content of a centered empty state.
pub(crate) struct EmptyState<'a> {
    pub(crate) icon: Icon,
    pub(crate) heading: &'a str,
    pub(crate) helper: &'a str,
    pub(crate) action: Option<&'a str>,
}

impl<'a> EmptyState<'a> {
    pub(crate) fn new(icon: Icon, heading: &'a str, helper: &'a str) -> Self {
        Self {
            icon,
            heading,
            helper,
            action: None,
        }
    }

    pub(crate) fn action(mut self, action: &'a str) -> Self {
        self.action = Some(action);
        self
    }
}

/// Centered empty state with a 24px line icon, 13px semibold heading, 12px
/// helper text, and an optional primary action. Returns true when the action
/// button was clicked.
pub(crate) fn empty_state(ui: &mut Ui, palette: &Palette, state: EmptyState<'_>) -> bool {
    let wrap_width = ui.available_width().max(1.0);
    let layout = |text: &str, font: FontId, color: Color32| {
        ui.fonts(|fonts| {
            fonts.layout_job(egui::text::LayoutJob::simple(
                text.to_owned(),
                font,
                color,
                wrap_width,
            ))
        })
    };
    let heading = if state.heading.is_empty() {
        None
    } else {
        Some(layout(
            state.heading,
            font_semibold(text::SECTION_TITLE),
            palette.text_color(),
        ))
    };
    let helper = if state.helper.is_empty() {
        None
    } else {
        Some(layout(
            state.helper,
            FontId::new(text::BODY, FontFamily::Proportional),
            palette.text_secondary_color(),
        ))
    };
    let mut total = dim::ICON_LARGE;
    if let Some(heading) = &heading {
        total += space::FOUR + heading.size().y;
    }
    if let Some(helper) = &helper {
        total += space::FOUR + helper.size().y;
    }
    if state.action.is_some() {
        total += space::FOUR + dim::BUTTON_HEIGHT;
    }
    let top = ((ui.available_height() - total) * 0.5).max(0.0);
    ui.add_space(top);

    let mut action_clicked = false;
    ui.vertical_centered(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(dim::ICON_LARGE), Sense::hover());
        paint_icon(
            ui.painter(),
            icon_rect,
            state.icon,
            palette.text_muted_color(),
        );
        if !state.heading.is_empty() {
            ui.add_space(space::FOUR);
            ui.label(
                RichText::new(state.heading)
                    .font(font_semibold(text::SECTION_TITLE))
                    .color(palette.text_color()),
            );
        }
        if !state.helper.is_empty() {
            ui.add_space(space::FOUR);
            ui.label(
                RichText::new(state.helper)
                    .size(text::BODY)
                    .color(palette.text_secondary_color()),
            );
        }
        if let Some(label) = state.action {
            ui.add_space(space::FOUR);
            action_clicked = button(ui, label, ButtonKind::Primary, palette, true).clicked();
        }
    });
    action_clicked
}
