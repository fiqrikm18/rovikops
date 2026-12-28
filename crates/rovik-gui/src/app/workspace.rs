//! Central tabbed workspace: the tab strip, the tmux-style pane tree, and the
//! terminal panes they render.
//!
//! The workspace is a [`PaneTree`]: every leaf shows at most one tab and can be
//! split into two panes, so the workspace grows beyond two panes. Tabs are
//! placed by clicking a tab pill (swaps into the focused pane), by dragging a
//! tab pill onto a pane, or automatically when a new connection is made. The
//! window resize grips are registered last so they win hit-testing over the
//! terminals that fill the panel.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Layout, Pos2, Rect,
    ResizeDirection, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};
use rovik_ssh::SshSession;

use crate::design::{dim, margin_xy, panel, space, text};
use crate::icons::{Icon, paint_icon};
use crate::ids;
use crate::terminal::{TerminalViewConfig, terminal_view};
use crate::theme::{self, Palette, font_medium};
use crate::widgets::{EmptyState, IconButton, empty_state, paint_dot, tab_pill};

use super::RovikApp;
use super::panes::{PaneNode, PaneTree};
use super::tabs::{Tab, TabStatus};
use crate::hosts::{ConnectionDialogState, SelectProjectDialogState};

/// Configuration for rendering one terminal pane's content.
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

/// Configuration for rendering one pane header.
struct PaneHeaderConfig<'a> {
    ui: &'a mut Ui,
    leaf_id: u64,
    status_color: &'a Color32,
    target: &'a str,
    palette: &'a Palette,
    copy_clicked: &'a mut bool,
    /// Pending split request: leaf id and whether the divider is horizontal
    /// (top/bottom children when true, left/right when false).
    split_leaf: &'a mut Option<(u64, bool)>,
    close_pane: &'a mut Option<u64>,
    /// The root pane cannot be collapsed, so it hides the close-pane button.
    is_root: bool,
}

/// Mutable state threaded through the recursive pane render. Actions the user
/// triggers (split, close pane, drop a tab) are collected into flags here and
/// applied after the tree is drawn, so the tree can be borrowed immutably for
/// layout while still mutating tabs and focus.
struct PaneRenderCtx<'a> {
    ctx: &'a egui::Context,
    palette: &'a Palette,
    font_size: f32,
    line_height: f32,
    cursor_style: theme::CursorStyle,
    cursor_blink: bool,
    tabs: &'a mut [Tab],
    focus_terminal: &'a mut bool,
    terminal_focused: &'a mut bool,
    focused_leaf: &'a mut u64,
    copy_clicked: &'a mut bool,
    split_leaf: &'a mut Option<(u64, bool)>,
    close_pane: &'a mut Option<u64>,
    drop_tab: &'a mut Option<(u64, usize)>,
    sessions_to_close: &'a mut Vec<SshSession>,
    /// Draw the accent focus ring around the focused pane; only meaningful
    /// when more than one pane is visible.
    draw_focus_ring: bool,
}

/// Register outer-edge resize grips for the borderless window.
///
/// The grips sit on a foreground layer over the full window so they win
/// hit-testing over the terminal and panels below, and cover every edge
/// and corner instead of only the central panel's right and bottom sides.
/// macOS uses its native decorated frame and does not call this.
#[cfg(not(target_os = "macos"))]
pub(super) fn show_window_resize_grips(ctx: &egui::Context) {
    let screen = ctx.input(|input| input.screen_rect());
    if screen.width() <= 0.0 || screen.height() <= 0.0 {
        return;
    }
    let viewport = ctx.input(|input| input.viewport().clone());
    if viewport.maximized.unwrap_or(false) || viewport.fullscreen.unwrap_or(false) {
        return;
    }

    let border = dim::WINDOW_RESIZE_BORDER;
    if screen.width() <= border * 2.0 || screen.height() <= border * 2.0 {
        return;
    }
    let left = screen.left();
    let right = screen.right();
    let top = screen.top();
    let bottom = screen.bottom();
    let zones = [
        (
            "north_west",
            Rect::from_min_max(Pos2::new(left, top), Pos2::new(left + border, top + border)),
            ResizeDirection::NorthWest,
            CursorIcon::ResizeNorthWest,
        ),
        (
            "north_east",
            Rect::from_min_max(
                Pos2::new(right - border, top),
                Pos2::new(right, top + border),
            ),
            ResizeDirection::NorthEast,
            CursorIcon::ResizeNorthEast,
        ),
        (
            "south_west",
            Rect::from_min_max(
                Pos2::new(left, bottom - border),
                Pos2::new(left + border, bottom),
            ),
            ResizeDirection::SouthWest,
            CursorIcon::ResizeSouthWest,
        ),
        (
            "south_east",
            Rect::from_min_max(
                Pos2::new(right - border, bottom - border),
                Pos2::new(right, bottom),
            ),
            ResizeDirection::SouthEast,
            CursorIcon::ResizeSouthEast,
        ),
        (
            "north",
            Rect::from_min_max(
                Pos2::new(left + border, top),
                Pos2::new(right - border, top + border),
            ),
            ResizeDirection::North,
            CursorIcon::ResizeNorth,
        ),
        (
            "south",
            Rect::from_min_max(
                Pos2::new(left + border, bottom - border),
                Pos2::new(right - border, bottom),
            ),
            ResizeDirection::South,
            CursorIcon::ResizeSouth,
        ),
        (
            "west",
            Rect::from_min_max(
                Pos2::new(left, top + border),
                Pos2::new(left + border, bottom - border),
            ),
            ResizeDirection::West,
            CursorIcon::ResizeWest,
        ),
        (
            "east",
            Rect::from_min_max(
                Pos2::new(right - border, top + border),
                Pos2::new(right, bottom - border),
            ),
            ResizeDirection::East,
            CursorIcon::ResizeEast,
        ),
    ];
    // One area per edge or corner keeps the rest of the window transparent
    // to pointer input; a single full-window overlay would block every click.
    for (tag, rect, direction, cursor) in zones {
        egui::Area::new(egui::Id::new((ids::RESIZE_EDGE, tag)))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .movable(false)
            .interactable(false)
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                let response = ui.interact(
                    rect,
                    egui::Id::new((ids::RESIZE_EDGE, tag, "zone")),
                    Sense::click_and_drag(),
                );
                let pressed =
                    response.hovered() && ui.input(|input| input.pointer.primary_pressed());
                if response.drag_started() || pressed {
                    ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                }
                response.on_hover_cursor(cursor);
            });
    }
}

impl RovikApp {
    /// Split the focused pane tmux-style: the pane keeps its tab, a new empty
    /// pane appears beside or below it, and focus moves to the new pane.
    pub(super) fn split_workspace(&mut self, horizontal: bool) {
        self.panes.split_focused(horizontal);
        self.sync_active_tab();
    }

    /// Close pane `leaf`: close its tab, if any, then collapse the pane into
    /// its sibling. The root leaf cannot be collapsed, so callers hide or
    /// guard the action while the tree is a single pane.
    fn close_pane_leaf(&mut self, leaf: u64) {
        if let Some(tab) = self.panes.leaf_tab(leaf) {
            self.close_tab(tab);
        }
        self.panes.remove_leaf(leaf);
        self.sync_active_tab();
    }

    pub(super) fn show_central_panel(&mut self, ctx: &egui::Context) -> Vec<SshSession> {
        let mut select_index = None;
        let mut close_index = None;
        let mut close_other_index = None;
        let mut copy_screen_clicked = false;
        let mut split_leaf: Option<(u64, bool)> = None;
        let mut close_pane: Option<u64> = None;
        let mut drop_tab: Option<(u64, usize)> = None;
        let mut sessions_to_close: Vec<SshSession> = Vec::new();
        // Set when a right-click lands on a tab pill, so the workspace menu
        // does not open (and overlap) on top of the tab's own menu.
        let mut right_clicked_tab = false;

        let palette = self.settings.palette.clone();
        let font_size = self.settings.font_size;
        let line_height = self.settings.line_height;
        let cursor_style = self.settings.cursor_style;
        let cursor_blink = self.settings.cursor_blink;
        let mut focus_terminal = self.focus_terminal;
        let mut terminal_focused = false;
        let draw_focus_ring = self.panes.leaf_count() > 1;

        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let panel_rect = ui.available_rect_before_wrap();
                ui.painter()
                    .rect_filled(panel_rect, 0.0, palette.surface_color());

                // ---- Tab strip ----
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
                                        // Drag source: carrying the pill carries
                                        // the tab index as a drop payload.
                                        response.dnd_set_drag_payload(index);
                                        if response.secondary_clicked() {
                                            right_clicked_tab = true;
                                        }
                                        if pill_response.close_clicked {
                                            close_index = Some(index);
                                        } else if pill_response.clicked {
                                            select_index = Some(index);
                                        }
                                        response.context_menu(|ui| {
                                            if menu_item(ui, "Close tab") {
                                                close_index = Some(index);
                                                ui.close();
                                            }
                                            if menu_item(ui, "Close other tabs") {
                                                close_other_index = Some(index);
                                                ui.close();
                                            }
                                            ui.separator();
                                            if menu_item(ui, "New tab") {
                                                if self.inventory.active_project_id().is_some() {
                                                    self.navigator.connection_dialog =
                                                        Some(ConnectionDialogState::create());
                                                } else {
                                                    self.show_select_project_dialog = true;
                                                    self.navigator.select_project_dialog =
                                                        Some(SelectProjectDialogState::create());
                                                }
                                                ui.close();
                                            }
                                        });
                                    });
                                }
                                if IconButton::new(Icon::Plus, &palette)
                                    .tooltip("New tab")
                                    .show(ui)
                                    .clicked()
                                {
                                    if self.inventory.active_project_id().is_some() {
                                        self.navigator.connection_dialog =
                                            Some(ConnectionDialogState::create());
                                    } else {
                                        self.show_select_project_dialog = true;
                                        self.navigator.select_project_dialog =
                                            Some(SelectProjectDialogState::create());
                                    }
                                }
                            },
                        );
                    });

                // ---- Tab strip actions ----
                if let Some(index) = select_index {
                    if index < self.tabs.len() {
                        let focused = self.panes.focused_leaf;
                        self.panes.swap_tab_into_leaf(focused, index);
                        if self.tabs[index].status.is_connected() {
                            focus_terminal = true;
                        }
                        self.sync_active_tab();
                    }
                }
                if let Some(index) = close_index {
                    self.close_tab(index);
                }
                if let Some(keep_index) = close_other_index {
                    if keep_index < self.tabs.len() {
                        let keep_id = self.tabs[keep_index].id;
                        self.tabs.retain(|tab| tab.id == keep_id);
                        // Only one tab remains: collapse to a single pane.
                        self.panes = PaneTree::single(Some(0));
                        self.sync_active_tab();
                        if self.tabs[0].status.is_connected() {
                            focus_terminal = true;
                        }
                    }
                }
                // ---- Pane tree ----
                // Capture focus fresh: the tab-strip actions above (close,
                // close-others) may have moved or recreated the tree.
                let mut focused_leaf = self.panes.focused_leaf;
                if self.tabs.is_empty() {
                    self.active_tab = None;
                    focus_terminal = false;
                    terminal_focused = false;
                    let clicked = empty_state(
                        ui,
                        &palette,
                        EmptyState::new(
                            Icon::Terminal,
                            "No open terminal tabs",
                            "Pick a host from saved connections.",
                        )
                        .action("Quick connect"),
                    );
                    if clicked {
                        if self.inventory.active_project_id().is_some() {
                            self.navigator.connection_dialog =
                                Some(ConnectionDialogState::create());
                        } else {
                            self.show_select_project_dialog = true;
                            self.navigator.select_project_dialog =
                                Some(SelectProjectDialogState::create());
                        }
                        ctx.request_repaint();
                    }
                } else {
                    let tree_rect = ui.available_rect_before_wrap();
                    if tree_rect.width() > 0.0 && tree_rect.height() > 0.0 {
                        let mut pane_ctx = PaneRenderCtx {
                            ctx,
                            palette: &palette,
                            font_size,
                            line_height,
                            cursor_style,
                            cursor_blink,
                            tabs: &mut self.tabs,
                            focus_terminal: &mut focus_terminal,
                            terminal_focused: &mut terminal_focused,
                            focused_leaf: &mut focused_leaf,
                            copy_clicked: &mut copy_screen_clicked,
                            split_leaf: &mut split_leaf,
                            close_pane: &mut close_pane,
                            drop_tab: &mut drop_tab,
                            sessions_to_close: &mut sessions_to_close,
                            draw_focus_ring,
                        };
                        render_pane_node(ui, &mut self.panes.root, tree_rect, true, &mut pane_ctx);
                    }
                }

                // ---- Pane tree actions (after the tree is drawn) ----
                self.panes.focused_leaf = focused_leaf;
                if let Some((leaf, tab)) = drop_tab {
                    if tab < self.tabs.len() {
                        self.panes.swap_tab_into_leaf(leaf, tab);
                        self.panes.focused_leaf = leaf;
                        if self.tabs[tab].status.is_connected() {
                            focus_terminal = true;
                        }
                        self.sync_active_tab();
                    }
                }
                if let Some((leaf, horizontal)) = split_leaf {
                    self.panes.split_leaf(leaf, horizontal);
                    self.sync_active_tab();
                }
                if let Some(leaf) = close_pane {
                    self.close_pane_leaf(leaf);
                }
            });

        // Right-click context menu on the workspace area. Open state is
        // persisted in egui memory so the menu survives across frames instead
        // of flashing for a single frame.
        let ctx_menu_open_id = egui::Id::new("workspace_ctx_menu_open");
        let secondary_clicked = ctx.input(|i| i.pointer.secondary_clicked());
        if secondary_clicked {
            // A right-click on a tab pill opens that tab's own menu instead;
            // close the workspace menu so the two never overlap.
            let open = !right_clicked_tab;
            ctx.data_mut(|d| {
                d.insert_persisted(ctx_menu_open_id, open);
            });
        }
        let menu_open = ctx.data_mut(|d| *d.get_persisted_mut_or_default::<bool>(ctx_menu_open_id));
        if menu_open {
            let mut window = egui::Window::new("workspace_ctx_menu")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .default_width(200.0);
            if secondary_clicked && !right_clicked_tab {
                if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                    window = window.current_pos(pos);
                }
            }
            let mut close_after = false;
            window.show(ctx, |ui| {
                if menu_item(ui, "New tab") {
                    if self.inventory.active_project_id().is_some() {
                        self.navigator.connection_dialog = Some(ConnectionDialogState::create());
                    } else {
                        self.show_select_project_dialog = true;
                        self.navigator.select_project_dialog =
                            Some(SelectProjectDialogState::create());
                    }
                    close_after = true;
                }
                if menu_item(ui, "Split right") {
                    self.split_workspace(false);
                    close_after = true;
                }
                if menu_item(ui, "Split down") {
                    self.split_workspace(true);
                    close_after = true;
                }
                if self.panes.leaf_count() > 1 && menu_item(ui, "Close split") {
                    self.close_pane_leaf(self.panes.focused_leaf);
                    close_after = true;
                }
                ui.separator();
                if let Some(index) = self.active_tab {
                    if let Some(tab) = self.tabs.get(index) {
                        if menu_item(ui, "Copy screen text") {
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
        sessions_to_close
    }
}

/// Recursively render a pane tree node into `rect`.
fn render_pane_node(
    ui: &mut Ui,
    node: &mut PaneNode,
    rect: Rect,
    is_root: bool,
    ctx: &mut PaneRenderCtx<'_>,
) {
    match node {
        PaneNode::Leaf { id, tab } => {
            let id = *id;
            let tab = *tab;
            render_leaf(ui, rect, id, tab, is_root, ctx);
        }
        PaneNode::Branch {
            id,
            horizontal,
            fraction,
            first,
            second,
        } => {
            let branch_id = *id;
            let horizontal = *horizontal;
            let divider = panel::DIVIDER_WIDTH;
            let total = if horizontal {
                rect.height()
            } else {
                rect.width()
            };
            let cross = if horizontal {
                rect.width()
            } else {
                rect.height()
            };
            let min_pane = if horizontal {
                120.0_f32.min((total - divider).max(0.0) * 0.5)
            } else {
                (panel::WORKSPACE_MIN * 0.5).min((total - divider).max(0.0) * 0.5)
            };
            let max_first = (total - divider - min_pane).max(min_pane);
            let mut first_size = if total > 0.0 {
                (*fraction * total).clamp(min_pane, max_first)
            } else {
                0.0
            };
            let second_size = (total - first_size - divider).max(0.0);

            let first_rect = if horizontal {
                Rect::from_min_size(rect.min, Vec2::new(cross, first_size))
            } else {
                Rect::from_min_size(rect.min, Vec2::new(first_size, cross))
            };
            let second_rect = if horizontal {
                Rect::from_min_size(
                    Pos2::new(rect.min.x, rect.min.y + first_size + divider),
                    Vec2::new(cross, second_size),
                )
            } else {
                Rect::from_min_size(
                    Pos2::new(rect.min.x + first_size + divider, rect.min.y),
                    Vec2::new(second_size, cross),
                )
            };

            // Children first, so the drag handle registered below wins
            // hit-testing over the terminals that fill the panes.
            let mut first_child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(first_rect)
                    .layout(Layout::top_down(Align::Center)),
            );
            render_pane_node(&mut first_child, first, first_rect, false, ctx);
            let mut second_child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(second_rect)
                    .layout(Layout::top_down(Align::Center)),
            );
            render_pane_node(&mut second_child, second, second_rect, false, ctx);

            // Drag handle centered on the divider.
            let handle_rect = if horizontal {
                Rect::from_center_size(
                    Pos2::new(rect.center().x, rect.min.y + first_size + divider * 0.5),
                    Vec2::new(cross, dim::SPLIT_HANDLE_WIDTH),
                )
            } else {
                Rect::from_center_size(
                    Pos2::new(rect.min.x + first_size + divider * 0.5, rect.center().y),
                    Vec2::new(dim::SPLIT_HANDLE_WIDTH, cross),
                )
            };
            let drag = ui
                .interact(
                    handle_rect,
                    egui::Id::new((ids::WORKSPACE_SPLITTER, branch_id)),
                    egui::Sense::drag(),
                )
                .on_hover_cursor(if horizontal {
                    CursorIcon::ResizeVertical
                } else {
                    CursorIcon::ResizeHorizontal
                });
            let mut new_fraction = *fraction;
            if drag.dragged() && total > 0.0 {
                let delta = if horizontal {
                    drag.drag_delta().y
                } else {
                    drag.drag_delta().x
                };
                let min_fraction = min_pane / total;
                let max_fraction = (1.0 - (min_pane + divider) / total).max(min_fraction);
                new_fraction = ((first_size + delta) / total).clamp(min_fraction, max_fraction);
            }
            *fraction = new_fraction;
            first_size = if total > 0.0 {
                (new_fraction * total).clamp(min_pane, max_first)
            } else {
                0.0
            };

            // Divider line, highlighted while dragged.
            let divider_rect = if horizontal {
                Rect::from_min_size(
                    Pos2::new(rect.min.x, rect.min.y + first_size),
                    Vec2::new(cross, divider),
                )
            } else {
                Rect::from_min_size(
                    Pos2::new(rect.min.x + first_size, rect.min.y),
                    Vec2::new(divider, cross),
                )
            };
            let divider_color = if drag.dragged() {
                ctx.palette.border_focus_color()
            } else {
                ctx.palette.border_color()
            };
            ui.painter().rect_filled(divider_rect, 0.0, divider_color);
        }
    }
}

/// Render one leaf: its focus/drop surface, header, and terminal (or the empty
/// pane hint).
fn render_leaf(
    ui: &mut Ui,
    rect: Rect,
    id: u64,
    tab: Option<usize>,
    is_root: bool,
    ctx: &mut PaneRenderCtx<'_>,
) {
    let tab_count = ctx.tabs.len();

    // Focus + drop surface. Registered before the header/terminal so those win
    // on their own areas, but it still geometrically contains the pointer for
    // drag-and-drop (egui reports `contains_pointer` for every widget under
    // the pointer, not just the top-most).
    let pane_response = ui.interact(rect, egui::Id::new(("pane", id)), Sense::click());
    if pane_response.clicked() {
        *ctx.focused_leaf = id;
        *ctx.focus_terminal = true;
    }
    let dragging = egui::DragAndDrop::has_payload_of_type::<usize>(ctx.ctx);
    let hover_drop = pane_response.dnd_hover_payload::<usize>();
    if let Some(dropped) = pane_response.dnd_release_payload::<usize>() {
        *ctx.drop_tab = Some((id, *dropped));
    }

    // Drop highlight, else the focus ring when several panes are visible.
    if hover_drop.is_some() {
        ui.painter().rect(
            rect,
            CornerRadius::ZERO,
            Color32::TRANSPARENT,
            Stroke::new(2.0_f32, ctx.palette.border_focus_color()),
            StrokeKind::Inside,
        );
    } else if ctx.draw_focus_ring && id == *ctx.focused_leaf {
        ui.painter().rect(
            rect,
            CornerRadius::ZERO,
            Color32::TRANSPARENT,
            Stroke::new(1.0_f32, ctx.palette.border_focus_color()),
            StrokeKind::Inside,
        );
    }

    match tab {
        Some(index) if index < tab_count => {
            let (status_color, target) = {
                let tab = &ctx.tabs[index];
                (tab.status.color(ctx.palette), tab.target.clone())
            };
            show_pane_header(PaneHeaderConfig {
                ui,
                leaf_id: id,
                status_color: &status_color,
                target: &target,
                palette: ctx.palette,
                copy_clicked: ctx.copy_clicked,
                split_leaf: ctx.split_leaf,
                close_pane: ctx.close_pane,
                is_root,
            });
            let leaf_focused = id == *ctx.focused_leaf;
            let request = *ctx.focus_terminal && leaf_focused;
            let tab_ref = ctx.tabs.get_mut(index).expect("index checked above");
            let (session, focused) = render_pane_content(PaneConfig {
                ui,
                ctx: ctx.ctx,
                tab: tab_ref,
                palette: ctx.palette,
                font_size: ctx.font_size,
                line_height: ctx.line_height,
                cursor_style: ctx.cursor_style,
                cursor_blink: ctx.cursor_blink,
                request_focus: request,
                copy_clicked: ctx.copy_clicked,
            });
            if focused {
                *ctx.focused_leaf = id;
                // Consume the one-shot focus request now that the terminal has
                // focus, so it stops stealing focus from other widgets.
                if request {
                    *ctx.focus_terminal = false;
                }
            }
            *ctx.terminal_focused |= focused;
            if let Some(session) = session {
                ctx.sessions_to_close.push(session);
            }
        }
        _ => {
            let hint = if dragging {
                "Drop a tab here"
            } else {
                "No tab in this pane"
            };
            show_empty_pane(ui, ctx.palette, hint);
        }
    }
}

/// Render the header for a single pane.
fn show_pane_header(config: PaneHeaderConfig<'_>) {
    let PaneHeaderConfig {
        ui,
        leaf_id,
        status_color,
        target,
        palette,
        copy_clicked,
        split_leaf,
        close_pane,
        is_root,
    } = config;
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
                        if !is_root
                            && IconButton::new(Icon::Close, palette)
                                .tooltip("Close pane")
                                .show(ui)
                                .clicked()
                        {
                            *close_pane = Some(leaf_id);
                        }
                        if IconButton::new(Icon::Split, palette)
                            .tooltip("Split right (Ctrl+D)")
                            .show(ui)
                            .clicked()
                        {
                            *split_leaf = Some((leaf_id, false));
                        }
                        if IconButton::new(Icon::Copy, palette)
                            .tooltip("Copy screen text")
                            .show(ui)
                            .clicked()
                        {
                            *copy_clicked = true;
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
        tab_id: tab.id,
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

/// A context-menu row: plain text that highlights on hover, like a native
/// menu item, rather than a bordered button. The width is clamped so the
/// popup stays menu-sized instead of spanning the screen. Returns true when
/// the item is clicked.
fn menu_item(ui: &mut Ui, text: &str) -> bool {
    let font = FontId::new(text::BODY, FontFamily::Proportional);
    let row_width = ui.available_width().clamp(140.0, 200.0);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(row_width, dim::COMPACT_BUTTON_HEIGHT),
        Sense::click(),
    );
    let visuals = ui.visuals();
    let fill = if response.is_pointer_button_down_on() {
        visuals.widgets.active.bg_fill
    } else if response.hovered() {
        visuals.widgets.hovered.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(dim::COMPACT_BUTTON_RADIUS as u8),
            fill,
        );
    }
    let text_color = visuals.text_color();
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, text_color);
    ui.painter().galley(
        Pos2::new(
            rect.min.x + space::THREE,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        text_color,
    );
    response.clicked()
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

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use eframe::egui::{
        self, Event, Modifiers, PointerButton, Pos2, RawInput, Rect, Sense, ViewportId,
        ViewportInfo,
    };

    use super::{ResizeDirection, show_window_resize_grips};

    const SCREEN: Rect = Rect {
        min: Pos2::ZERO,
        max: Pos2::new(1200.0, 800.0),
    };

    fn input_at(pos: Pos2, pressed: bool, maximized: bool) -> RawInput {
        let mut events = vec![Event::PointerMoved(pos)];
        if pressed {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            });
        }
        let mut input = RawInput {
            screen_rect: Some(SCREEN),
            events,
            ..Default::default()
        };
        if maximized {
            input.viewports.insert(
                ViewportId::ROOT,
                ViewportInfo {
                    maximized: Some(true),
                    ..Default::default()
                },
            );
        }
        input
    }

    fn resize_commands(pos: Pos2, maximized: bool) -> Vec<ResizeDirection> {
        let ctx = egui::Context::default();
        // The first frame is the Area sizing pass and the next registers
        // interactive widgets for hit-testing on the frame after it.
        for _ in 0..2 {
            drop(ctx.run(input_at(pos, false, maximized), |ctx| {
                show_window_resize_grips(ctx);
            }));
        }
        let output = ctx.run(input_at(pos, true, maximized), |ctx| {
            show_window_resize_grips(ctx);
        });
        output
            .viewport_output
            .values()
            .flat_map(|viewport| viewport.commands.iter())
            .filter_map(|command| match command {
                egui::ViewportCommand::BeginResize(direction) => Some(*direction),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn outer_edges_and_corners_start_window_resizing() {
        let cases = [
            (Pos2::new(600.0, 2.0), ResizeDirection::North),
            (Pos2::new(600.0, 798.0), ResizeDirection::South),
            (Pos2::new(1198.0, 400.0), ResizeDirection::East),
            (Pos2::new(2.0, 400.0), ResizeDirection::West),
            (Pos2::new(1198.0, 2.0), ResizeDirection::NorthEast),
            (Pos2::new(1198.0, 798.0), ResizeDirection::SouthEast),
            (Pos2::new(2.0, 2.0), ResizeDirection::NorthWest),
            (Pos2::new(2.0, 798.0), ResizeDirection::SouthWest),
        ];
        for (pos, expected) in cases {
            assert_eq!(resize_commands(pos, false), vec![expected], "at {pos:?}");
        }
    }

    #[test]
    fn interior_pointer_and_maximized_windows_do_not_resize() {
        assert!(resize_commands(Pos2::new(600.0, 400.0), false).is_empty());
        assert!(resize_commands(Pos2::new(2.0, 400.0), true).is_empty());
    }

    #[test]
    fn resize_overlay_does_not_block_interior_clicks() {
        let ctx = egui::Context::default();
        let mut clicked = false;
        let target = Rect::from_min_size(Pos2::new(100.0, 100.0), egui::vec2(80.0, 40.0));
        let pos = target.center();
        let input = |pressed: bool| {
            let mut events = vec![Event::PointerMoved(pos)];
            if pressed {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                });
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    modifiers: Modifiers::NONE,
                });
            }
            RawInput {
                screen_rect: Some(SCREEN),
                events,
                ..Default::default()
            }
        };
        for frame in 0..4 {
            clicked = false;
            drop(ctx.run(input(frame >= 2), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.interact(target, egui::Id::new("underlay"), Sense::click());
                    if response.clicked() {
                        clicked = true;
                    }
                });
                show_window_resize_grips(ctx);
            }));
        }
        assert!(
            clicked,
            "interaction should reach widgets under the overlay"
        );
    }
}
