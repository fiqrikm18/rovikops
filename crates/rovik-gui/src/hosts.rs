//! Project navigator: quick connect, SSH config aliases, and header actions.
//!
//! The panel receives all state explicitly and returns an action instead of
//! reaching into the app, so it can be rendered and tested in isolation.
//! All spacing and sizing follow the design tokens in [`crate::design`].

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Key, Pos2, RichText,
    ScrollArea, Sense, Vec2, WidgetInfo, WidgetType,
};

use crate::design::{dim, margin_all, space, text};
use crate::icons::Icon;
use crate::ids;
use crate::theme::Palette;
use crate::widgets::{
    ButtonKind, IconButton, button, button_size, paint_dot, paint_focus_ring, section_caption,
    text_input, tool_window_header,
};

pub(crate) enum HostsAction {
    Connect(String),
    Reload,
    Hide,
}

pub(crate) struct HostsPanel<'a> {
    pub(crate) quick_connect: &'a mut String,
    pub(crate) aliases: &'a [String],
    pub(crate) config_error: Option<&'a str>,
    pub(crate) pending_targets: &'a [String],
    pub(crate) active_targets: &'a [String],
    pub(crate) selected_target: Option<&'a str>,
    pub(crate) focus_quick_connect: bool,
    pub(crate) palette: &'a Palette,
}

impl HostsPanel<'_> {
    pub(crate) fn show(self, ui: &mut egui::Ui) -> Option<HostsAction> {
        let mut action = None;
        let mut reload_clicked = false;
        let mut hide_clicked = false;
        tool_window_header(ui, "Project", self.palette, |ui| {
            if IconButton::new(Icon::Hide, self.palette)
                .tooltip("Hide navigator (Ctrl+B)")
                .show(ui)
                .clicked()
            {
                hide_clicked = true;
            }
            if IconButton::new(Icon::Reload, self.palette)
                .tooltip("Reload SSH config")
                .show(ui)
                .clicked()
            {
                reload_clicked = true;
            }
        });
        if hide_clicked {
            action = Some(HostsAction::Hide);
        } else if reload_clicked {
            action = Some(HostsAction::Reload);
        }

        Frame::NONE
            .inner_margin(margin_all(space::TWO))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.label(
                    RichText::new("Quick connect")
                        .size(text::BODY)
                        .color(self.palette.text_secondary_color()),
                );
                ui.add_space(space::ONE);
                let connect_size = button_size(ui, "Connect");
                let input_width = (ui.available_width() - connect_size.x - space::TWO)
                    .max(dim::BUTTON_HEIGHT * 2.0);
                let mut submit = false;
                ui.horizontal(|ui| {
                    let response = text_input(
                        ui,
                        self.quick_connect,
                        "user@host[:port]",
                        input_width,
                        self.palette,
                    );
                    if self.focus_quick_connect {
                        response.request_focus();
                    }
                    if response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                        submit = true;
                    }
                    let target = self.quick_connect.trim().to_owned();
                    if button(
                        ui,
                        "Connect",
                        ButtonKind::Primary,
                        self.palette,
                        !target.is_empty(),
                    )
                    .clicked()
                    {
                        submit = true;
                    }
                });
                if submit {
                    let target = self.quick_connect.trim().to_owned();
                    if !target.is_empty() {
                        self.quick_connect.clear();
                        action = Some(HostsAction::Connect(target));
                    }
                }

                ui.add_space(space::THREE);
                section_caption(ui, "SSH config", self.palette);
                ui.add_space(space::ONE);
                if let Some(error) = self.config_error {
                    ui.label(
                        RichText::new(format!("SSH config error: {error}"))
                            .size(text::BODY)
                            .color(self.palette.alert_color()),
                    );
                    ui.add_space(space::ONE);
                }

                ScrollArea::vertical()
                    .id_salt(ids::NAVIGATOR_SCROLL)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = space::ONE;
                        if self.aliases.is_empty() {
                            ui.label(
                                RichText::new(
                                    "No literal hosts found in SSH config. Use quick connect.",
                                )
                                .size(text::BODY)
                                .color(self.palette.text_muted_color()),
                            );
                            return;
                        }
                        for alias in self.aliases {
                            let active = self.active_targets.iter().any(|target| target == alias);
                            let pending = self.pending_targets.iter().any(|target| target == alias);
                            let selected = self.selected_target == Some(alias.as_str());
                            let dot_color = if active {
                                self.palette.ssh_accent_color()
                            } else if pending {
                                self.palette.warn_color()
                            } else {
                                self.palette.text_muted_color()
                            };
                            let tooltip = if active {
                                "Connected tab — click to activate"
                            } else if pending {
                                "Connecting — click to view"
                            } else {
                                "Open a new terminal tab"
                            };
                            if host_row(ui, alias, selected, dot_color, tooltip, self.palette) {
                                action = Some(HostsAction::Connect(alias.clone()));
                            }
                        }
                    });
            });

        action
    }
}

fn host_row(
    ui: &mut egui::Ui,
    alias: &str,
    selected: bool,
    dot_color: Color32,
    tooltip: &str,
    palette: &Palette,
) -> bool {
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), dim::TREE_ROW_HEIGHT),
        Sense::click(),
    );
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, alias));
    let hovered = response.hovered();
    let pressed = response.is_pointer_button_down_on();
    let fill = if selected {
        palette.selected_color()
    } else if pressed {
        palette.pressed_color()
    } else if hovered {
        palette.hover_color()
    } else {
        Color32::TRANSPARENT
    };
    let radius = CornerRadius::same(dim::TREE_ROW_RADIUS as u8);
    let painter = ui.painter_at(rect);
    if fill != Color32::TRANSPARENT {
        painter.rect_filled(rect, radius, fill);
    }
    if response.has_focus() {
        paint_focus_ring(ui.painter(), rect, radius, palette);
    }
    let dot_center = Pos2::new(
        rect.left() + dim::TREE_ROW_PADDING_H + dim::STATUS_DOT_SIZE * 0.5,
        rect.center().y,
    );
    paint_dot(&painter, dot_center, dot_color);
    let text_x = rect.left() + dim::TREE_ROW_PADDING_H + dim::STATUS_DOT_SIZE + space::TWO;
    let font = FontId::new(text::BODY, FontFamily::Proportional);
    let galley = painter.layout_no_wrap(alias.to_owned(), font, palette.text_color());
    painter.galley(
        Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        palette.text_color(),
    );

    let response = response
        .on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        response.request_focus();
        true
    } else {
        response.has_focus()
            && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space))
    }
}
