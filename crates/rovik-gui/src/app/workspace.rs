//! Central tabbed workspace, terminal pane, and split workspace rendering.

use eframe::egui::{
    self, Align, CursorIcon, FontFamily, FontId, Frame, Layout, Pos2, Rect, ResizeDirection,
    RichText, Sense, Stroke, Ui, Vec2,
};
use rovik_ssh::SshSession;

use crate::design::{dim, margin_xy, panel, space, text};
use crate::icons::{Icon, paint_icon};
use crate::ids;
use crate::terminal::{TerminalResponse, TerminalState, TerminalViewConfig, terminal_view};
use crate::theme::{Palette, font_medium};
use crate::widgets::{EmptyState, IconButton, empty_state, paint_dot, tab_pill};

use super::RovikApp;
use super::tabs::TabStatus;

impl RovikApp {
    pub(super) fn toggle_workspace_split(&mut self, _horizontal: bool) {
        // The first split direction implemented is vertical; a horizontal
        // divider lands with the tiling/docking dependency. Toggling splits
        // the central workspace so a terminal can sit beside a secondary
        // pane, separated by the 1px resizable divider from DESIGN.md.
        self.workspace_split = match self.workspace_split {
            None => Some(0.5),
            Some(_) => None,
        };
    }

    pub(super) fn show_central_panel(&mut self, ctx: &egui::Context) -> Option<SshSession> {
        let mut select_index = None;
        let mut close_index = None;
        let mut new_tab_clicked = false;
        let mut copy_screen_clicked = false;
        let mut toggle_split = false;
        let mut session_to_close = None;
        let palette = self.settings.palette.clone();
        let font_size = self.settings.font_size;
        let line_height = self.settings.line_height;
        let cursor_style = self.settings.cursor_style;
        let cursor_blink = self.settings.cursor_blink;

        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                // Paint a full-bleed background covering the viewport so there
                // are no gaps between panels.
                let rect = ui.available_rect_before_wrap();
                ui.painter().rect_filled(rect, 0.0, palette.surface_color());

                // Resize borders for the borderless window: thin strips on the
                // right, bottom, and bottom-right corner. Registered before
                // content so they only catch edge motion where nothing else is
                // interactive.
                let available = ui.available_rect_before_wrap();
                let border = 6.0;

                let right_rect = Rect::from_min_size(
                    Pos2::new(available.right() - border, available.top()),
                    Vec2::new(border, available.height()),
                );
                let right_response = ui.interact(
                    right_rect,
                    egui::Id::new(ids::RESIZE_RIGHT),
                    egui::Sense::drag(),
                );
                if right_response.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(
                        ResizeDirection::East,
                    ));
                }
                right_response.on_hover_cursor(CursorIcon::ResizeHorizontal);

                let bottom_rect = Rect::from_min_size(
                    Pos2::new(available.left(), available.bottom() - border),
                    Vec2::new(available.width(), border),
                );
                let bottom_response = ui.interact(
                    bottom_rect,
                    egui::Id::new(ids::RESIZE_BOTTOM),
                    egui::Sense::drag(),
                );
                if bottom_response.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(
                        ResizeDirection::South,
                    ));
                }
                bottom_response.on_hover_cursor(CursorIcon::ResizeVertical);

                let corner_rect = Rect::from_min_size(
                    Pos2::new(available.right() - border, available.bottom() - border),
                    Vec2::splat(border),
                );
                let corner_response = ui.interact(
                    corner_rect,
                    egui::Id::new(ids::RESIZE_CORNER),
                    egui::Sense::drag(),
                );
                if corner_response.drag_started() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(
                        ResizeDirection::SouthEast,
                    ));
                }
                corner_response.on_hover_cursor(CursorIcon::ResizeSouthEast);

                // 40px tab strip with 32px pills and a trailing + button.
                Frame::NONE
                    .inner_margin(margin_xy(dim::TAB_BAR_PADDING_H, 0.0))
                    .show(ui, |ui| {
                        ui.allocate_ui_with_layout(
                            Vec2::new(ui.available_width(), dim::TAB_BAR_HEIGHT),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(space::ONE, 0.0);
                                for (index, tab) in self.tabs.iter().enumerate() {
                                    let active = self.active_tab == Some(index);
                                    let status_color = tab.status.color(&palette);
                                    let tooltip = tab.status.tooltip();
                                    ui.push_id(tab.id, |ui| {
                                        let response = tab_pill(
                                            ui,
                                            &tab.target,
                                            active,
                                            status_color,
                                            &tooltip,
                                            &palette,
                                        );
                                        if response.close_clicked {
                                            close_index = Some(index);
                                        } else if response.clicked {
                                            select_index = Some(index);
                                        }
                                    });
                                }
                                if IconButton::new(Icon::Plus, &palette)
                                    .tooltip("New tab — focus quick connect")
                                    .show(ui)
                                    .clicked()
                                {
                                    new_tab_clicked = true;
                                }
                            },
                        );
                    });

                if let Some(index) = select_index {
                    self.active_tab = Some(index);
                    self.focus_terminal = self
                        .tabs
                        .get(index)
                        .is_some_and(|tab| tab.status.is_connected());
                }
                if let Some(index) = close_index {
                    self.close_tab(index);
                }
                if new_tab_clicked {
                    self.show_navigator = true;
                    self.focus_quick_connect = true;
                }

                let Some(index) = self.active_tab.filter(|&index| index < self.tabs.len()) else {
                    self.active_tab = None;
                    self.focus_terminal = false;
                    self.terminal_focused = false;
                    let clicked = empty_state(
                        ui,
                        &palette,
                        EmptyState::new(
                            Icon::Terminal,
                            "No open terminal tabs",
                            "Pick a host or use quick connect.",
                        )
                        .action("Quick connect"),
                    );
                    if clicked {
                        self.show_navigator = true;
                        self.focus_quick_connect = true;
                        ctx.request_repaint();
                    }
                    return;
                };

                let (status_color, target) = {
                    let tab = &self.tabs[index];
                    (tab.status.color(&palette), tab.target.clone())
                };
                let split_active = self.workspace_split.is_some();

                // 36px pane header above the terminal.
                let header_frame =
                    Frame::NONE
                        .inner_margin(margin_xy(space::THREE, 0.0))
                        .show(ui, |ui| {
                            ui.allocate_ui_with_layout(
                                Vec2::new(ui.available_width(), dim::PANE_HEADER_HEIGHT),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(space::TWO, 0.0);
                                    let (dot_rect, _) = ui.allocate_exact_size(
                                        Vec2::splat(dim::STATUS_DOT_SIZE),
                                        Sense::hover(),
                                    );
                                    paint_dot(ui.painter(), dot_rect.center(), status_color);
                                    ui.label(
                                        RichText::new(&target)
                                            .font(font_medium(text::BODY))
                                            .color(palette.text_color()),
                                    );
                                    ui.label(
                                        RichText::new("SSH")
                                            .size(text::META)
                                            .color(palette.text_muted_color()),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if IconButton::new(Icon::Copy, &palette)
                                            .tooltip("Copy screen text")
                                            .show(ui)
                                            .clicked()
                                        {
                                            copy_screen_clicked = true;
                                        }
                                        if IconButton::new(Icon::Split, &palette)
                                            .selected(split_active)
                                            .tooltip("Toggle vertical split (Ctrl+D)")
                                            .show(ui)
                                            .clicked()
                                        {
                                            toggle_split = true;
                                        }
                                    });
                                },
                            );
                        });
                let header_rect = header_frame.response.rect;
                ui.painter().hline(
                    header_rect.x_range(),
                    header_rect.bottom() - dim::HAIRLINE * 0.5,
                    Stroke::new(dim::HAIRLINE, palette.border_color()),
                );

                if copy_screen_clicked {
                    ctx.copy_text(self.tabs[index].terminal.copy_text());
                    if self.tabs[index].status.is_connected() {
                        self.focus_terminal = true;
                    }
                }
                if toggle_split {
                    self.toggle_workspace_split(false);
                    if self.tabs[index].status.is_connected() {
                        self.focus_terminal = true;
                    }
                }

                let tab = &mut self.tabs[index];
                match &tab.status {
                    TabStatus::Connecting => {
                        self.terminal_focused = false;
                        show_connecting(ui, &target, &palette);
                    }
                    _ => {
                        let accepts_input = tab.status.is_connected() && tab.channel.is_some();
                        let config = TerminalViewConfig {
                            palette: &palette,
                            font_size,
                            line_height,
                            cursor_style,
                            cursor_blink,
                            accepts_input,
                            request_focus: self.focus_terminal,
                        };
                        let response = match self.workspace_split {
                            None => terminal_view(ui, &mut tab.terminal, &config),
                            Some(fraction) => {
                                let (response, new_fraction) = Self::show_split_workspace(
                                    ui,
                                    fraction,
                                    &mut tab.terminal,
                                    &config,
                                    &palette,
                                );
                                self.workspace_split = Some(new_fraction);
                                response
                            }
                        };
                        self.focus_terminal = false;
                        self.terminal_focused = response.focused;
                        if let Some((cols, rows)) = response.resize {
                            if let Some(channel) = &tab.channel {
                                let _ = channel.resize(cols, rows);
                            }
                        }
                        if !response.input.is_empty() {
                            if let Some(channel) = &tab.channel {
                                if let Err(error) = channel.write(&response.input) {
                                    tab.status = TabStatus::Failed(error.to_string());
                                    tab.channel = None;
                                    session_to_close = tab.session.take();
                                }
                            }
                        }
                        if response.copy_requested {
                            ctx.copy_text(tab.terminal.copy_text());
                        }
                    }
                }
            });
        session_to_close
    }

    fn show_split_workspace(
        ui: &mut egui::Ui,
        fraction: f32,
        terminal: &mut TerminalState,
        config: &TerminalViewConfig<'_>,
        palette: &Palette,
    ) -> (TerminalResponse, f32) {
        let mut response = TerminalResponse::default();
        let available = ui.available_rect_before_wrap();
        let divider = panel::DIVIDER_WIDTH;
        // Each pane must stay wide enough that the two panes together can
        // still reach the minimum workspace width. Narrow windows shrink the
        // minimum proportionally so splitting never panics.
        let total = available.width();
        let min_pane = (panel::WORKSPACE_MIN * 0.5).min((total - divider).max(0.0) * 0.5);
        let max_left = (total - divider - min_pane).max(min_pane);
        let mut left = if total > 0.0 {
            (fraction * total).clamp(min_pane, max_left)
        } else {
            0.0
        };
        let height = available.height();

        // Invisible 8px grab area around the 1px vertical divider.
        let handle_rect = Rect::from_center_size(
            Pos2::new(available.min.x + left + divider * 0.5, available.center().y),
            Vec2::new(dim::SPLIT_HANDLE_WIDTH, height),
        );
        let drag = ui
            .interact(
                handle_rect,
                egui::Id::new(ids::WORKSPACE_SPLITTER),
                egui::Sense::drag(),
            )
            .on_hover_cursor(CursorIcon::ResizeHorizontal);
        let mut new_fraction = fraction;
        if drag.dragged() && total > 0.0 {
            let min_fraction = min_pane / total;
            let max_fraction = (1.0 - (min_pane + divider) / total).max(min_fraction);
            new_fraction = ((left + drag.drag_delta().x) / total).clamp(min_fraction, max_fraction);
        }
        left = if total > 0.0 {
            (new_fraction * total).clamp(min_pane, max_left)
        } else {
            0.0
        };
        let right = (total - left - divider).max(0.0);

        let divider_rect = Rect::from_min_size(
            Pos2::new(available.min.x + left, available.min.y),
            Vec2::new(divider, height),
        );
        let divider_color = if drag.dragged() {
            palette.border_focus_color()
        } else {
            palette.border_color()
        };
        ui.painter().rect_filled(divider_rect, 0.0, divider_color);

        let left_rect = Rect::from_min_size(available.min, Vec2::new(left, height));
        let mut left_child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(left_rect)
                .layout(Layout::top_down(Align::Center)),
        );
        let left_response = terminal_view(&mut left_child, terminal, config);
        response.resize = left_response.resize;
        response.input = left_response.input;
        response.copy_requested = left_response.copy_requested;
        response.focused = left_response.focused;

        let right_rect = Rect::from_min_size(
            Pos2::new(available.min.x + left + divider, available.min.y),
            Vec2::new(right, height),
        );
        let mut right_child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(right_rect)
                .layout(Layout::top_down(Align::Center)),
        );
        show_secondary_pane(&mut right_child, palette);

        (response, new_fraction)
    }
}

fn show_connecting(ui: &mut Ui, target: &str, palette: &Palette) {
    let container = ui.available_rect_before_wrap();
    ui.allocate_rect(container, Sense::hover());
    if container.width() <= 0.0 || container.height() <= 0.0 {
        return;
    }

    // Subtle pulse on the connecting label so the state feels alive.
    let ctx = ui.ctx();
    let time = ctx.input(|i| i.time as f32);
    let pulse = (time * 3.0).sin() * 0.15 + 0.85; // oscillates ~0.70..1.00
    ctx.request_repaint(); // keep the spinner and pulse animating

    let spinner_size = dim::ICON_MEDIUM;
    let label = format!("Connecting to {target}…");
    let base_color = palette.text_secondary_color();
    let color = egui::Color32::from_rgba_unmultiplied(
        base_color.r(),
        base_color.g(),
        base_color.b(),
        (base_color.a() as f32 * pulse) as u8,
    );
    let galley = ui.painter().layout_no_wrap(
        label,
        FontId::new(text::BODY, FontFamily::Proportional),
        color,
    );
    let row_size = Vec2::new(
        spinner_size + space::TWO + galley.size().x,
        spinner_size.max(galley.size().y),
    );
    let row_center = container.center();
    let spinner_center = Pos2::new(
        row_center.x - row_size.x * 0.5 + spinner_size * 0.5,
        row_center.y,
    );
    let spinner_rect = Rect::from_center_size(spinner_center, Vec2::splat(spinner_size));
    egui::Spinner::new()
        .size(spinner_size)
        .color(color)
        .paint_at(ui, spinner_rect);
    ui.painter().galley(
        Pos2::new(
            spinner_rect.right() + space::TWO,
            row_center.y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
}

fn show_secondary_pane(ui: &mut Ui, palette: &Palette) {
    let total = dim::ICON_LARGE + space::FOUR + dim::BUTTON_HEIGHT;
    ui.vertical_centered(|ui| {
        let top = ((ui.available_height() - total) * 0.5).max(0.0);
        ui.add_space(top);
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(dim::ICON_LARGE), Sense::hover());
        paint_icon(ui, icon_rect, Icon::Split, palette.text_muted_color(), None);
        ui.add_space(space::FOUR);
        ui.label(
            RichText::new("Secondary pane")
                .size(text::BODY)
                .color(palette.text_muted_color()),
        );
    });
}
