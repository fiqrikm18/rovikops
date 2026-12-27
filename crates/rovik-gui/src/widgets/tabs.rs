//! Workspace tab pills.

use eframe::egui::{
    Color32, CornerRadius, FontFamily, FontId, Key, Pos2, Rect, Response, Sense, Ui, Vec2,
    WidgetInfo, WidgetType,
};

use crate::design::{dim, space, text};
use crate::icons::{Icon, paint_icon};
use crate::ids;
use crate::theme::{Palette, font_medium};

use super::surfaces::{paint_dot, paint_focus_ring};

/// Click and close outcome from a tab pill.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TabPillResponse {
    pub(crate) clicked: bool,
    pub(crate) close_clicked: bool,
}

/// Tab pill for the workspace tab strip.
///
/// Active tabs use the selected fill and medium label; inactive tabs reveal
/// their close button on hover. The close glyph is a painter-drawn icon, not
/// a text character.
///
/// Returns the tab pill response and the main interaction response, which can
/// be used for right-click context menus.
pub(crate) fn tab_pill(
    ui: &mut Ui,
    title: &str,
    active: bool,
    status_color: Color32,
    tooltip: &str,
    palette: &Palette,
) -> (Response, TabPillResponse) {
    let font = if active {
        font_medium(text::BODY)
    } else {
        FontId::new(text::BODY, FontFamily::Proportional)
    };
    let text_color = if active {
        palette.text_color()
    } else {
        palette.text_secondary_color()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(title.to_owned(), font, text_color);
    let width = dim::TAB_PADDING_H
        + dim::STATUS_DOT_SIZE
        + space::TWO
        + galley.size().x
        + space::ONE
        + dim::TAB_CLOSE_SIZE
        + dim::TAB_PADDING_H;
    // Click selects the tab; dragging it carries the tab as a drop payload so
    // it can be placed into any workspace pane.
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, dim::TAB_HEIGHT), Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, title));
    let close_rect = Rect::from_center_size(
        Pos2::new(
            rect.right() - dim::TAB_PADDING_H - dim::TAB_CLOSE_SIZE * 0.5,
            rect.center().y,
        ),
        Vec2::splat(dim::TAB_CLOSE_SIZE),
    );
    let close_response = ui.interact(
        close_rect,
        response.id.with(ids::TAB_CLOSE_SUFFIX),
        Sense::click(),
    );
    close_response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, "Close tab"));

    let close_hovered = close_response.hovered();
    let tab_hovered = response.hovered() || close_hovered;
    let close_visible = active || tab_hovered || close_response.has_focus();
    let fill = if active {
        palette.selected_color()
    } else if response.is_pointer_button_down_on() {
        palette.pressed_color()
    } else if tab_hovered {
        palette.hover_color()
    } else {
        Color32::TRANSPARENT
    };
    let radius = CornerRadius::same(dim::TAB_RADIUS as u8);
    let painter = ui.painter_at(rect);
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, radius, fill);
    }
    if response.has_focus() {
        paint_focus_ring(ui.painter(), rect, radius, palette);
    }

    let dot_center = Pos2::new(
        rect.left() + dim::TAB_PADDING_H + dim::STATUS_DOT_SIZE * 0.5,
        rect.center().y,
    );
    paint_dot(&painter, dot_center, status_color);
    let text_x = rect.left() + dim::TAB_PADDING_H + dim::STATUS_DOT_SIZE + space::TWO;
    painter.galley(
        Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        text_color,
    );

    if close_visible {
        let close_fill = if close_response.is_pointer_button_down_on() {
            palette.pressed_color()
        } else if close_hovered {
            palette.hover_color()
        } else {
            Color32::TRANSPARENT
        };
        if close_fill != Color32::TRANSPARENT {
            painter.rect_filled(
                close_rect,
                CornerRadius::same(dim::COMPACT_BUTTON_RADIUS as u8),
                close_fill,
            );
        }
        if close_response.has_focus() {
            paint_focus_ring(
                &painter,
                close_rect,
                CornerRadius::same(dim::COMPACT_BUTTON_RADIUS as u8),
                palette,
            );
        }
        let close_color = if close_hovered {
            palette.text_color()
        } else {
            palette.text_secondary_color()
        };
        let icon_rect = Rect::from_center_size(close_rect.center(), Vec2::splat(dim::ICON_SMALL));
        paint_icon(ui, icon_rect, Icon::Close, close_color, None);
    }

    let close_clicked = close_response.clicked();
    let mut clicked = response.clicked() && !close_clicked;
    if close_clicked {
        close_response.request_focus();
    } else if clicked {
        response.request_focus();
    }
    let response = response.on_hover_text(tooltip);
    if response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
        clicked = true;
    }
    (
        response,
        TabPillResponse {
            clicked,
            close_clicked,
        },
    )
}
