//! Buttons and icon buttons with New UI states and focus rings.

use eframe::egui::{
    Color32, CornerRadius, CursorIcon, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
    WidgetInfo, WidgetType,
};

use crate::design::{dim, text};
use crate::icons::{Icon, paint_icon};
use crate::theme::{Palette, font_medium, mix_color};

use super::surfaces::paint_focus_ring;

/// Button visual weight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ButtonKind {
    /// Accent-filled primary action.
    Primary,
    /// Neutral outlined secondary action.
    Secondary,
    /// Danger-filled destructive confirmation.
    Danger,
}

/// Size of a styled button with `label`, used to reserve row space.
pub(crate) fn button_size(ui: &Ui, label: &str) -> Vec2 {
    let galley =
        ui.painter()
            .layout_no_wrap(label.to_owned(), font_medium(text::BODY), Color32::WHITE);
    Vec2::new(
        galley.size().x + dim::BUTTON_PADDING_H * 2.0,
        dim::BUTTON_HEIGHT,
    )
}

/// Outlined or filled button with explicit default, hover, pressed, focus,
/// and disabled states.
pub(crate) fn button(
    ui: &mut Ui,
    label: &str,
    kind: ButtonKind,
    palette: &Palette,
    enabled: bool,
) -> Response {
    let size = button_size(ui, label);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));

    let hovered = enabled && response.hovered();
    let pressed = enabled && response.is_pointer_button_down_on();
    let (fill, stroke_color, text_color) = match kind {
        ButtonKind::Primary => {
            if !enabled {
                (
                    palette.panel_color(),
                    palette.border_color(),
                    palette.disabled_text_color(),
                )
            } else if pressed {
                (
                    mix_color(palette.accent_color(), palette.surface_color(), 0.18),
                    palette.accent_color(),
                    palette.accent_contrast_color(),
                )
            } else if hovered {
                (
                    mix_color(palette.accent_color(), palette.text_color(), 0.14),
                    palette.accent_color(),
                    palette.accent_contrast_color(),
                )
            } else {
                (
                    palette.accent_color(),
                    palette.accent_color(),
                    palette.accent_contrast_color(),
                )
            }
        }
        ButtonKind::Secondary => {
            if !enabled {
                (
                    palette.panel_color(),
                    palette.border_color(),
                    palette.disabled_text_color(),
                )
            } else if pressed {
                (
                    palette.pressed_color(),
                    palette.border_color(),
                    palette.text_color(),
                )
            } else if hovered {
                (
                    palette.hover_color(),
                    palette.border_color(),
                    palette.text_color(),
                )
            } else {
                (
                    palette.panel_color(),
                    palette.border_color(),
                    palette.text_color(),
                )
            }
        }
        ButtonKind::Danger => {
            if !enabled {
                (
                    palette.panel_color(),
                    palette.border_color(),
                    palette.disabled_text_color(),
                )
            } else if pressed {
                (
                    mix_color(palette.danger_color(), palette.surface_color(), 0.18),
                    palette.danger_color(),
                    palette.danger_contrast_color(),
                )
            } else if hovered {
                (
                    mix_color(palette.danger_color(), palette.text_color(), 0.14),
                    palette.danger_color(),
                    palette.danger_contrast_color(),
                )
            } else {
                (
                    palette.danger_color(),
                    palette.danger_color(),
                    palette.danger_contrast_color(),
                )
            }
        }
    };

    let radius = CornerRadius::same(dim::BUTTON_RADIUS as u8);
    let painter = ui.painter();
    painter.rect(
        rect,
        radius,
        fill,
        Stroke::new(dim::HAIRLINE, stroke_color),
        StrokeKind::Inside,
    );
    if enabled && response.has_focus() {
        paint_focus_ring(
            painter,
            rect,
            CornerRadius::same(dim::BUTTON_RADIUS as u8),
            palette,
        );
    }
    let galley = painter.layout_no_wrap(label.to_owned(), font_medium(text::BODY), text_color);
    let pos = rect.center() - galley.size() * 0.5;
    painter.galley(pos, galley, text_color);

    if enabled {
        response.on_hover_cursor(CursorIcon::PointingHand)
    } else {
        response
    }
}

/// Builder for square icon buttons used in the rail, headers, and tabs.
pub(crate) struct IconButton<'a> {
    icon: Icon,
    palette: &'a Palette,
    size: f32,
    icon_size: f32,
    radius: f32,
    selected: bool,
    enabled: bool,
    tooltip: Option<&'a str>,
}

impl<'a> IconButton<'a> {
    pub(crate) fn new(icon: Icon, palette: &'a Palette) -> Self {
        Self {
            icon,
            palette,
            size: dim::TOOL_WINDOW_ACTION_SIZE,
            icon_size: dim::ICON_SMALL,
            radius: dim::BUTTON_RADIUS,
            selected: false,
            enabled: true,
            tooltip: None,
        }
    }

    pub(crate) fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub(crate) fn icon_size(mut self, icon_size: f32) -> Self {
        self.icon_size = icon_size;
        self
    }

    pub(crate) fn radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    pub(crate) fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub(crate) fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    pub(crate) fn tooltip(mut self, tooltip: &'a str) -> Self {
        self.tooltip = Some(tooltip);
        self
    }

    pub(crate) fn show(self, ui: &mut Ui) -> Response {
        let size = Vec2::splat(self.size);
        let sense = if self.enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        if let Some(tooltip) = self.tooltip {
            response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, self.enabled, tooltip));
        }

        let hovered = self.enabled && response.hovered();
        let pressed = self.enabled && response.is_pointer_button_down_on();
        let fill = if self.selected {
            self.palette.selected_color()
        } else if pressed {
            self.palette.pressed_color()
        } else if hovered {
            self.palette.hover_color()
        } else {
            Color32::TRANSPARENT
        };
        let radius = CornerRadius::same(self.radius as u8);
        let painter = ui.painter();
        if fill != Color32::TRANSPARENT {
            painter.rect_filled(rect, radius, fill);
        }
        if self.enabled && response.has_focus() {
            paint_focus_ring(painter, rect, radius, self.palette);
        }
        let color = if !self.enabled {
            self.palette.disabled_text_color()
        } else if self.selected || pressed || hovered {
            self.palette.text_color()
        } else {
            self.palette.text_secondary_color()
        };
        let icon_rect = Rect::from_center_size(rect.center(), Vec2::splat(self.icon_size));
        paint_icon(ui, icon_rect, self.icon, color, None);

        let mut response = response;
        if self.enabled {
            if response.clicked() {
                response.request_focus();
            }
            response = response.on_hover_cursor(CursorIcon::PointingHand);
        }
        if let Some(tooltip) = self.tooltip {
            response = response.on_hover_text(tooltip);
        }
        response
    }
}
