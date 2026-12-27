//! Central tabbed workspace, terminal pane, and split workspace rendering.

use eframe::egui::{
    self, Align, Color32, CursorIcon, FontFamily, FontId, Frame, Layout, Pos2, Rect,
    ResizeDirection, RichText, Sense, Stroke, Ui, Vec2,
};
use rovik_ssh::SshSession;

use crate::design::{dim, margin_xy, panel, space, text};
use crate::icons::{Icon, paint_icon};
use crate::ids;
use crate::terminal::{TerminalViewConfig, terminal_view};
use crate::theme::{self, Palette, font_medium};
use crate::widgets::{EmptyState, IconButton, empty_state, paint_dot, tab_pill};

use super::RovikApp;
use super::tabs::{SplitState, Tab, TabStatus};

/// Configuration for rendering a single terminal pane.
struct PaneConfig<'a> {
    ui: &'a mut Ui,
    ctx: &'a egui::Context,
    tab: &'a mut Tab,
    palette: &'a Palette,
    font_size: f32,
    line_height: f32,
    cursor_style: theme::CursorStyle,
    cursor_blink: bool,
    request_focus: bool,
    copy_clicked: &'a mut bool,
}

/// Configuration for rendering a split workspace.
struct SplitConfig<'a> {
    ui: &'a mut Ui,
    ctx: &'a egui::Context,
    split: &'a mut SplitState,
    palette: &'a Palette,
    font_size: f32,
    line_height: f32,
    cursor_style: theme::CursorStyle,
    cursor_blink: bool,
    copy_clicked: &'a mut bool,
    toggle_split: &'a mut bool,
    focus_terminal: &'a mut bool,
    terminal_focused: &'a mut bool,
    tabs: &'a mut [Tab],
}

impl RovikApp {
    pub(super) fn toggle_workspace_split(&mut self, horizontal: bool) {
        let existing = self.workspace_split.take();
        match existing {
            None => {
                self.workspace_split = Some(SplitState {
                    horizontal,
                    fraction: 0.5,
                    left_tab: self.active_tab,
                    right_tab: None,
                });
            }
            Some(split) if split.horizontal == horizontal => {
                // Same orientation already split: collapse back to one pane.
                self.active_tab = split.left_tab;
            }
            Some(split) => {
                // Different orientation: re-orient, preserving both panes.
                self.workspace_split = Some(SplitState {
                    horizontal,
                    fraction: split.fraction,
                    left_tab: split.left_tab,
                    right_tab: split.right_tab,
                });
            }
        }
    }

    pub(super) fn show_central_panel(&mut self, ctx: &egui::Context) -> Option<SshSession> {
        let mut select_index = None;
        let mut close_index = None;
        let mut close_other_index = None;
        let mut new_tab_clicked = false;
        let mut copy_screen_clicked = false;
        let mut toggle_split = false;
        let mut session_to_close = None;
        let palette = self.settings.palette.clone();
        let font_size = self.settings.font_size;
        let line_height = self.settings.line_height;
        let cursor_style = self.settings.cursor_style;
        let cursor_blink = self.settings.cursor_blink;
        let mut focus_terminal = self.focus_terminal;
        let mut terminal_focused = self.terminal_focused;

        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let rect = ui.available_rect_before_wrap();
                ui.painter().rect_filled(rect, 0.0, palette.surface_color());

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
                                        let (response, pill_response) = tab_pill(
                                            ui,
                                            &tab.target,
                                            active,
                                            status_color,
                                            &tooltip,
                                            &palette,
                                        );
                                        if pill_response.close_clicked {
                                            close_index = Some(index);
                                        } else if pill_response.clicked {
                                            select_index = Some(index);
                                        }
                                        // Right-click context menu on tab pill
                                        response.context_menu(|ui| {
                                            if ui.button("Close tab").clicked() {
                                                close_index = Some(index);
                                                ui.close();
                                            }
                                            if ui.button("Close other tabs").clicked() {
                                                close_other_index = Some(index);
                                                ui.close();
                                            }
                                            ui.separator();
                                            if ui.button("New tab").clicked() {
                                                self.show_navigator = true;
                                                self.focus_quick_connect = true;
                                                ui.close();
                                            }
                                        });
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
                    Self::select_tab_in_focused_pane(self, index);
                    focus_terminal = self.focus_terminal;
                }
                if let Some(index) = close_index {
                    self.close_tab(index);
                }
                if let Some(keep_index) = close_other_index {
                    let keep_id = self.tabs[keep_index].id;
                    self.tabs.retain(|tab| tab.id == keep_id);
                    // Only one tab remains, so a split no longer makes sense.
                    self.workspace_split = None;
                    self.active_tab = Some(0);
                    if self.tabs[0].status.is_connected() {
                        self.focus_terminal = true;
                    }
                }
                if new_tab_clicked {
                    self.show_navigator = true;
                    self.focus_quick_connect = true;
                }

                match self.workspace_split.take() {
                    None => {
                        let Some(index) = self.active_tab.filter(|&index| index < self.tabs.len())
                        else {
                            self.active_tab = None;
                            focus_terminal = false;
                            terminal_focused = false;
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

                        show_pane_header(
                            ui,
                            index,
                            &status_color,
                            &target,
                            &palette,
                            &mut copy_screen_clicked,
                            &mut toggle_split,
                        );

                        let tab = self.tabs.get_mut(index).expect("index out of bounds");
                        let (session, tf) = render_pane_content(PaneConfig {
                            ui,
                            ctx,
                            tab,
                            palette: &palette,
                            font_size,
                            line_height,
                            cursor_style,
                            cursor_blink,
                            request_focus: focus_terminal,
                            copy_clicked: &mut copy_screen_clicked,
                        });
                        terminal_focused = tf;
                        if session.is_some() {
                            session_to_close = session;
                        }
                    }
                    Some(mut split) => {
                        show_split_panes(SplitConfig {
                            ui,
                            ctx,
                            split: &mut split,
                            palette: &palette,
                            font_size,
                            line_height,
                            cursor_style,
                            cursor_blink,
                            copy_clicked: &mut copy_screen_clicked,
                            toggle_split: &mut toggle_split,
                            focus_terminal: &mut focus_terminal,
                            terminal_focused: &mut terminal_focused,
                            tabs: &mut self.tabs,
                        });

                        if toggle_split {
                            // Split button pressed: collapse back to a single
                            // pane, keeping the first pane's tab active. Leave
                            // workspace_split as None (taken above) to close.
                            self.active_tab = split.left_tab;
                            if let Some(index) = split.left_tab {
                                if let Some(tab) = self.tabs.get(index) {
                                    if tab.status.is_connected() {
                                        focus_terminal = true;
                                    }
                                }
                            }
                        } else {
                            self.workspace_split = Some(split);
                        }
                    }
                }
            });

        // Right-click context menu on the workspace area. Open state is
        // persisted in egui memory so the menu survives across frames instead
        // of flashing for a single frame.
        let ctx_menu_open_id = egui::Id::new("workspace_ctx_menu_open");
        let secondary_clicked = ctx.input(|i| i.pointer.secondary_clicked());
        if secondary_clicked {
            ctx.data_mut(|d| {
                d.insert_persisted(ctx_menu_open_id, true);
            });
        }
        let menu_open = ctx.data_mut(|d| *d.get_persisted_mut_or_default::<bool>(ctx_menu_open_id));
        if menu_open {
            let mut window = egui::Window::new("workspace_ctx_menu")
                .title_bar(false)
                .collapsible(false);
            if secondary_clicked {
                if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                    window = window.current_pos(pos);
                }
            }
            let mut close_after = false;
            window.show(ctx, |ui| {
                if ui.button("New tab").clicked() {
                    self.show_navigator = true;
                    self.focus_quick_connect = true;
                    close_after = true;
                }
                if ui.button("Split workspace").clicked() {
                    self.toggle_workspace_split(false);
                    close_after = true;
                }
                ui.separator();
                if let Some(index) = self.active_tab {
                    if let Some(tab) = self.tabs.get(index) {
                        if ui.button("Copy screen text").clicked() {
                            ctx.copy_text(tab.terminal.copy_text());
                            close_after = true;
                        }
                    }
                }
            });
            if close_after || ctx.input(|i| i.pointer.primary_clicked()) {
                ctx.data_mut(|d| {
                    d.insert_persisted(ctx_menu_open_id, false);
                });
            }
        }

        self.focus_terminal = focus_terminal;
        self.terminal_focused = terminal_focused;

        session_to_close
    }

    fn select_tab_in_focused_pane(&mut self, index: usize) {
        match &mut self.workspace_split {
            None => {
                self.active_tab = Some(index);
                self.focus_terminal = self
                    .tabs
                    .get(index)
                    .is_some_and(|tab| tab.status.is_connected());
            }
            Some(split) => {
                // Fill the empty second pane first so a split can show two
                // different connections; once both are full, move the first
                // pane's tab.
                if split.right_tab.is_none() {
                    split.right_tab = Some(index);
                } else {
                    split.left_tab = Some(index);
                }
                self.focus_terminal = self
                    .tabs
                    .get(index)
                    .is_some_and(|tab| tab.status.is_connected());
            }
        }
    }
}

/// Render the header for a single pane.
fn show_pane_header(
    ui: &mut Ui,
    index: usize,
    status_color: &Color32,
    target: &str,
    palette: &Palette,
    copy_clicked: &mut bool,
    toggle_split: &mut bool,
) {
    let _ = index;
    let header_frame = Frame::NONE
        .inner_margin(margin_xy(space::THREE, 0.0))
        .show(ui, |ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), dim::PANE_HEADER_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(space::TWO, 0.0);
                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(dim::STATUS_DOT_SIZE), Sense::hover());
                    paint_dot(ui.painter(), dot_rect.center(), *status_color);
                    ui.label(
                        RichText::new(target)
                            .font(font_medium(text::BODY))
                            .color(palette.text_color()),
                    );
                    ui.label(
                        RichText::new("SSH")
                            .size(text::META)
                            .color(palette.text_muted_color()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if IconButton::new(Icon::Copy, palette)
                            .tooltip("Copy screen text")
                            .show(ui)
                            .clicked()
                        {
                            *copy_clicked = true;
                        }
                        if IconButton::new(Icon::Split, palette).show(ui).clicked() {
                            *toggle_split = true;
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
}

fn render_pane_content(config: PaneConfig<'_>) -> (Option<SshSession>, bool) {
    let PaneConfig {
        ui,
        ctx,
        tab,
        palette,
        font_size,
        line_height,
        cursor_style,
        cursor_blink,
        request_focus,
        copy_clicked,
    } = config;

    let mut session_to_close = None;

    // Show connecting spinner while the SSH session is being established.
    if matches!(tab.status, TabStatus::Connecting) {
        show_connecting(ui, &tab.target, palette);
        return (None, false);
    }

    let accepts_input = tab.status.is_connected() && tab.channel.is_some();
    let config_inner = TerminalViewConfig {
        palette,
        font_size,
        line_height,
        cursor_style,
        cursor_blink,
        accepts_input,
        request_focus,
    };
    let response = terminal_view(ui, &mut tab.terminal, &config_inner);
    let terminal_focused = response.focused;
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
    if *copy_clicked {
        ctx.copy_text(tab.terminal.copy_text());
        *copy_clicked = false;
    }
    (session_to_close, terminal_focused)
}

fn show_split_panes(config: SplitConfig<'_>) -> Option<SshSession> {
    let SplitConfig {
        ui,
        ctx,
        split,
        palette,
        font_size,
        line_height,
        cursor_style,
        cursor_blink,
        copy_clicked,
        toggle_split,
        focus_terminal,
        terminal_focused,
        tabs,
    } = config;

    let mut session_to_close = None;
    let horizontal = split.horizontal;
    let available = ui.available_rect_before_wrap();
    let divider = panel::DIVIDER_WIDTH;
    // Extent along the split axis (width for a vertical split, height for a
    // horizontal split) and across it.
    let total = if horizontal {
        available.height()
    } else {
        available.width()
    };
    let cross = if horizontal {
        available.width()
    } else {
        available.height()
    };
    let min_pane = if horizontal {
        120.0_f32.min((total - divider).max(0.0) * 0.5)
    } else {
        (panel::WORKSPACE_MIN * 0.5).min((total - divider).max(0.0) * 0.5)
    };
    let max_first = (total - divider - min_pane).max(min_pane);
    let mut first = if total > 0.0 {
        (split.fraction * total).clamp(min_pane, max_first)
    } else {
        0.0
    };

    // Drag handle centered on the divider.
    let handle_rect = if horizontal {
        Rect::from_center_size(
            Pos2::new(
                available.center().x,
                available.min.y + first + divider * 0.5,
            ),
            Vec2::new(cross, dim::SPLIT_HANDLE_WIDTH),
        )
    } else {
        Rect::from_center_size(
            Pos2::new(
                available.min.x + first + divider * 0.5,
                available.center().y,
            ),
            Vec2::new(dim::SPLIT_HANDLE_WIDTH, cross),
        )
    };
    let drag = ui
        .interact(
            handle_rect,
            egui::Id::new(ids::WORKSPACE_SPLITTER),
            egui::Sense::drag(),
        )
        .on_hover_cursor(if horizontal {
            CursorIcon::ResizeVertical
        } else {
            CursorIcon::ResizeHorizontal
        });
    let mut new_fraction = split.fraction;
    if drag.dragged() && total > 0.0 {
        let delta = if horizontal {
            drag.drag_delta().y
        } else {
            drag.drag_delta().x
        };
        let min_fraction = min_pane / total;
        let max_fraction = (1.0 - (min_pane + divider) / total).max(min_fraction);
        new_fraction = ((first + delta) / total).clamp(min_fraction, max_fraction);
    }
    first = if total > 0.0 {
        (new_fraction * total).clamp(min_pane, max_first)
    } else {
        0.0
    };
    let second = (total - first - divider).max(0.0);

    let divider_rect = if horizontal {
        Rect::from_min_size(
            Pos2::new(available.min.x, available.min.y + first),
            Vec2::new(cross, divider),
        )
    } else {
        Rect::from_min_size(
            Pos2::new(available.min.x + first, available.min.y),
            Vec2::new(divider, cross),
        )
    };
    let divider_color = if drag.dragged() {
        palette.border_focus_color()
    } else {
        palette.border_color()
    };
    ui.painter().rect_filled(divider_rect, 0.0, divider_color);

    let first_rect = if horizontal {
        Rect::from_min_size(available.min, Vec2::new(cross, first))
    } else {
        Rect::from_min_size(available.min, Vec2::new(first, cross))
    };
    let second_rect = if horizontal {
        Rect::from_min_size(
            Pos2::new(available.min.x, available.min.y + first + divider),
            Vec2::new(cross, second),
        )
    } else {
        Rect::from_min_size(
            Pos2::new(available.min.x + first + divider, available.min.y),
            Vec2::new(second, cross),
        )
    };
    let first_hint = if horizontal {
        "No tab in top pane"
    } else {
        "No tab in left pane"
    };
    let second_hint = if horizontal {
        "No tab in bottom pane"
    } else {
        "No tab in right pane"
    };

    let mut first_child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(first_rect)
            .layout(Layout::top_down(Align::Center)),
    );
    if let Some(index) = split.left_tab.filter(|&index| index < tabs.len()) {
        let tab = tabs.get_mut(index).expect("index out of bounds");
        let status_color = tab.status.color(palette);
        let target = tab.target.clone();
        show_pane_header(
            &mut first_child,
            index,
            &status_color,
            &target,
            palette,
            copy_clicked,
            toggle_split,
        );
        let (session, tf) = render_pane_content(PaneConfig {
            ui: &mut first_child,
            ctx,
            tab,
            palette,
            font_size,
            line_height,
            cursor_style,
            cursor_blink,
            request_focus: *focus_terminal,
            copy_clicked,
        });
        *terminal_focused = tf;
        if session.is_some() {
            session_to_close = session;
        }
    } else {
        show_empty_pane(&mut first_child, palette, first_hint);
    }

    let mut second_child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(second_rect)
            .layout(Layout::top_down(Align::Center)),
    );
    if let Some(index) = split.right_tab.filter(|&index| index < tabs.len()) {
        let tab = tabs.get_mut(index).expect("index out of bounds");
        let status_color = tab.status.color(palette);
        let target = tab.target.clone();
        show_pane_header(
            &mut second_child,
            index,
            &status_color,
            &target,
            palette,
            copy_clicked,
            toggle_split,
        );
        let (session, tf) = render_pane_content(PaneConfig {
            ui: &mut second_child,
            ctx,
            tab,
            palette,
            font_size,
            line_height,
            cursor_style,
            cursor_blink,
            request_focus: *focus_terminal,
            copy_clicked,
        });
        *terminal_focused = tf;
        if session.is_some() {
            session_to_close = session;
        }
    } else {
        show_empty_pane(&mut second_child, palette, second_hint);
    }

    split.fraction = new_fraction;

    session_to_close
}

fn show_empty_pane(ui: &mut Ui, palette: &Palette, hint: &str) {
    let total = dim::ICON_LARGE + space::FOUR + dim::BUTTON_HEIGHT;
    ui.vertical_centered(|ui| {
        let top = ((ui.available_height() - total) * 0.5).max(0.0);
        ui.add_space(top);
        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(dim::ICON_LARGE), Sense::hover());
        paint_icon(ui, icon_rect, Icon::Split, palette.text_muted_color(), None);
        ui.add_space(space::FOUR);
        ui.label(
            RichText::new(hint)
                .size(text::BODY)
                .color(palette.text_muted_color()),
        );
    });
}

fn show_connecting(ui: &mut Ui, target: &str, palette: &Palette) {
    let container = ui.available_rect_before_wrap();
    ui.allocate_rect(container, Sense::hover());
    if container.width() <= 0.0 || container.height() <= 0.0 {
        return;
    }

    let time = ui.ctx().input(|i| i.time as f32);
    let pulse = (time * 3.0).sin() * 0.15 + 0.85;
    ui.ctx().request_repaint();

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
