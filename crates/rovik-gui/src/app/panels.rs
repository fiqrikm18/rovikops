//! Toolbar, status bar, rail, navigator, inspector, settings, and prompt views.

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, Frame, Layout, Rect, RichText, Sense, Stroke,
    StrokeKind, Vec2,
};

use crate::auth::ResolvedAuth;
use crate::design::{dim, margin_all, margin_xy, panel, space, text};
use crate::hosts::{
    ConnectionDeleteDialogOutcome, ConnectionDialogOutcome, ConnectionDialogState, ConnectionType,
    ConnectionTypeDialogOutcome, HostsAction, HostsPanel, ProjectDialogOutcome,
    render_connection_delete_dialog, render_connection_dialog, render_connection_type_dialog,
    render_project_dialog,
};
use crate::icons::{Icon, paint_icon};
use crate::ids;
use crate::prompt_dialog::PromptOutcome;
use crate::settings_panel::settings_panel;
use crate::theme::font_semibold;
use crate::widgets::{
    self, EmptyState, IconButton, badge, empty_state, hairline, island_frame, paint_dot,
    section_caption, tool_window_header,
};

use super::RovikApp;
use super::tabs::TabStatus;

struct InspectorInfo {
    status: &'static str,
    color: Color32,
    target: String,
    cols: u16,
    rows: u16,
    connected: bool,
}

impl RovikApp {
    pub(super) fn show_toolbar(&mut self, ctx: &egui::Context) {
        let palette = self.settings.palette.clone();
        let _nav_selected = self.show_navigator;
        let toggle_nav = false;
        egui::TopBottomPanel::top(ids::TOOLBAR)
            .exact_height(dim::TOOLBAR_HEIGHT)
            .frame(
                Frame::NONE
                    .fill(palette.surface_color())
                    .inner_margin(margin_xy(space::THREE, 0.0)),
            )
            .show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), dim::TOOLBAR_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(space::TWO, 0.0);
                        // Drag-to-move and double-click-to-maximize for the
                        // borderless window, matching a native OS title bar.
                        // The whole toolbar strip is the handle; buttons
                        // registered after it win hit-testing on their own
                        // areas, so this only catches empty-toolbar motion.
                        let drag_rect = ui.available_rect_before_wrap();
                        let drag_response = ui.interact(
                            drag_rect,
                            egui::Id::new(ids::TOOLBAR_DRAG),
                            egui::Sense::click_and_drag(),
                        );
                        if drag_response.drag_started() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        }
                        if drag_response.double_clicked() {
                            let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
                        }
                        drag_response.on_hover_cursor(CursorIcon::Move);
                        let (icon_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(dim::ICON_MEDIUM), Sense::hover());
                        paint_icon(
                            ui,
                            icon_rect,
                            Icon::Project,
                            palette.text_secondary_color(),
                            None,
                        );
                        ui.label(
                            RichText::new("Rovik")
                                .font(font_semibold(text::SECTION_TITLE))
                                .color(palette.text_color()),
                        );
                        ui.label(
                            RichText::new("·")
                                .size(text::BODY)
                                .color(palette.text_muted_color()),
                        );
                        // Project selector: switching projects here updates the
                        // active project in the inventory.
                        let active_project_id = self.inventory.active_project_id();
                        let active_name = self
                            .inventory
                            .active_project()
                            .map(|p| p.name.as_str())
                            .unwrap_or("No project");
                        let projects: Vec<(u64, String)> = self
                            .inventory
                            .projects()
                            .iter()
                            .map(|p| (p.id, p.name.clone()))
                            .collect();
                        let mut selected_project: Option<u64> = None;
                        egui::ComboBox::from_id_salt(ids::PROJECT_SELECTOR)
                            .selected_text(active_name)
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for (id, name) in &projects {
                                    if ui
                                        .selectable_label(active_project_id == Some(*id), name)
                                        .clicked()
                                    {
                                        selected_project = Some(*id);
                                        ui.close();
                                    }
                                }
                            });
                        if let Some(id) = selected_project {
                            if let Err(error) = self.inventory.set_active_project(id) {
                                self.navigator.error = Some(error.to_string());
                            } else {
                                self.persist_inventory();
                            }
                        }
                        ui.add_space(space::ONE);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !cfg!(target_os = "macos") {
                                if IconButton::new(Icon::Close, &palette)
                                    .tooltip("Close")
                                    .show(ui)
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                let maximized =
                                    ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                                let max_icon = if maximized {
                                    Icon::Restore
                                } else {
                                    Icon::Maximize
                                };
                                if IconButton::new(max_icon, &palette)
                                    .tooltip(if maximized { "Restore" } else { "Maximize" })
                                    .show(ui)
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(
                                        !maximized,
                                    ));
                                }
                                ui.add_space(space::TWO);
                                if IconButton::new(Icon::Minimize, &palette)
                                    .tooltip("Minimize")
                                    .show(ui)
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                                }
                            }
                        });
                    },
                );
            });
        if toggle_nav {
            self.show_navigator = !self.show_navigator;
        }
    }

    pub(super) fn show_status_bar(&mut self, ctx: &egui::Context) {
        let palette = self.settings.palette.clone();
        let active = self
            .active_tab
            .and_then(|index| self.tabs.get(index))
            .map(|tab| {
                (
                    tab.status.color(&palette),
                    tab.status.label(),
                    tab.target.clone(),
                    tab.terminal.cols(),
                    tab.terminal.rows(),
                )
            });
        egui::TopBottomPanel::bottom(ids::STATUS_BAR)
            .exact_height(dim::STATUS_BAR_HEIGHT)
            .frame(
                Frame::NONE
                    .fill(palette.surface_color())
                    .inner_margin(margin_xy(space::THREE, 0.0)),
            )
            .show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), dim::STATUS_BAR_HEIGHT),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(space::TWO, 0.0);
                        let (dot_color, label) = match &active {
                            Some((color, status, target, _, _)) => {
                                (*color, format!("{status} · {target}"))
                            }
                            None => (
                                palette.text_muted_color(),
                                "No active connection".to_owned(),
                            ),
                        };
                        let (dot_rect, _) = ui
                            .allocate_exact_size(Vec2::splat(dim::STATUS_DOT_SIZE), Sense::hover());
                        paint_dot(ui.painter(), dot_rect.center(), dot_color);
                        ui.label(
                            RichText::new(label)
                                .size(text::META)
                                .color(palette.text_muted_color()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if let Some((_, _, _, cols, rows)) = &active {
                                ui.label(
                                    RichText::new(format!("{cols}×{rows} · SSH"))
                                        .size(text::META)
                                        .color(palette.text_muted_color()),
                                );
                            }
                        });
                    },
                );
            });
    }

    pub(super) fn show_rail_panel(&mut self, ctx: &egui::Context) {
        let palette = self.settings.palette.clone();
        let active_project_name = self
            .inventory
            .active_project()
            .map(|project| project.name.clone())
            .unwrap_or_else(|| String::from("No project"));
        let inspector_selected = self.show_inspector;
        let mut toggle_inspector = false;
        let mut open_settings = false;
        egui::SidePanel::left(ids::RAIL)
            .resizable(false)
            .default_width(panel::RAIL_WIDTH)
            .width_range(panel::RAIL_WIDTH..=panel::RAIL_WIDTH)
            .frame(Frame::NONE.fill(palette.surface_color()))
            .show(ctx, |ui| {
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.add_space(space::TWO);
                    // Active project icon; project management lives in the
                    // navigator.
                    let (tile_rect, tile_response) =
                        ui.allocate_exact_size(Vec2::splat(panel::RAIL_ICON_SIZE), Sense::hover());
                    let painter = ui.painter();
                    painter.rect(
                        tile_rect,
                        CornerRadius::same(panel::RAIL_ICON_RADIUS as u8),
                        palette.panel_color(),
                        Stroke::new(dim::HAIRLINE, palette.border_color()),
                        StrokeKind::Inside,
                    );
                    paint_icon(
                        ui,
                        Rect::from_center_size(tile_rect.center(), Vec2::splat(dim::ICON_MEDIUM)),
                        Icon::Project,
                        palette.text_secondary_color(),
                        None,
                    );
                    tile_response.on_hover_text(active_project_name.as_str());
                    ui.add_space(space::TWO);
                    let (separator_rect, _) = ui.allocate_exact_size(
                        Vec2::new(panel::RAIL_ICON_SIZE - space::THREE, dim::HAIRLINE),
                        Sense::hover(),
                    );
                    ui.painter().hline(
                        separator_rect.x_range(),
                        separator_rect.center().y,
                        Stroke::new(dim::HAIRLINE, palette.border_color()),
                    );
                    ui.add_space(space::TWO);
                    if IconButton::new(Icon::PanelRight, &palette)
                        .size(panel::RAIL_ICON_SIZE)
                        .icon_size(dim::ICON_MEDIUM)
                        .radius(panel::RAIL_ICON_RADIUS)
                        .selected(inspector_selected)
                        .tooltip("Inspector (Ctrl+I)")
                        .show(ui)
                        .clicked()
                    {
                        toggle_inspector = true;
                    }
                    let bottom_height = panel::RAIL_ICON_SIZE * 2.0 + space::ONE + space::TWO;
                    let remaining = ui.available_height() - bottom_height;
                    if remaining > 0.0 {
                        ui.add_space(remaining);
                    }
                    if IconButton::new(Icon::Settings, &palette)
                        .size(panel::RAIL_ICON_SIZE)
                        .icon_size(dim::ICON_MEDIUM)
                        .tooltip("Settings")
                        .show(ui)
                        .clicked()
                    {
                        open_settings = true;
                    }
                    ui.add_space(space::ONE);
                    IconButton::new(Icon::Lock, &palette)
                        .size(panel::RAIL_ICON_SIZE)
                        .icon_size(dim::ICON_MEDIUM)
                        .enabled(false)
                        .tooltip("Credential vault (not available yet)")
                        .show(ui);
                    ui.add_space(space::TWO);
                });
            });
        if toggle_inspector {
            self.show_inspector = !self.show_inspector;
        }
        if open_settings {
            self.open_settings();
        }
    }

    pub(super) fn show_navigator_panel(&mut self, ctx: &egui::Context) {
        let palette = self.settings.palette.clone();
        let pending_targets: Vec<String> = self
            .tabs
            .iter()
            .filter(|tab| matches!(tab.status, TabStatus::Connecting))
            .map(|tab| tab.target.clone())
            .collect();
        let active_targets: Vec<String> = self
            .tabs
            .iter()
            .filter(|tab| matches!(tab.status, TabStatus::Connected))
            .map(|tab| tab.target.clone())
            .collect();
        let selected_target = self
            .active_tab
            .and_then(|index| self.tabs.get(index))
            .map(|tab| tab.target.clone());
        let locked = self.store_session.is_none();

        let action = {
            let state = &mut self.navigator;
            let inventory = &self.inventory;
            let store_error = self.store_error.as_deref();
            let aliases = &self.aliases;
            let config_error = self.config_error.as_deref();
            let mut action = None;
            egui::SidePanel::left(ids::NAVIGATOR)
                .resizable(true)
                .default_width(panel::NAV_WIDTH)
                .width_range(panel::NAV_MIN..=panel::NAV_MAX)
                .frame(
                    Frame::NONE
                        .fill(palette.surface_color())
                        .inner_margin(margin_all(panel::ISLAND_GUTTER)),
                )
                .show(ctx, |ui| {
                    island_frame(&palette).show(ui, |ui| {
                        ui.set_min_size(ui.available_size());
                        action = HostsPanel {
                            state,
                            inventory,
                            store_error,
                            locked,
                            aliases,
                            config_error,
                            pending_targets: &pending_targets,
                            active_targets: &active_targets,
                            selected_target: selected_target.as_deref(),
                            palette: &palette,
                        }
                        .show(ui);
                    });
                });
            action
        };

        if let Some(action) = action {
            self.handle_hosts_action(ctx, action);
        }
    }

    fn handle_hosts_action(&mut self, ctx: &egui::Context, action: HostsAction) {
        use HostsAction::{
            Connect, ConnectSaved, CreateConnection, CreateProject, DeleteConnection,
            DeleteProject, Hide, Reload, RenameProject, UnlockInventory, UpdateConnection,
        };
        match action {
            UnlockInventory => {
                self.store_dialog_open = true;
            }
            Connect(target) => match self.navigator.auth.resolve() {
                Ok(auth) => {
                    self.navigator.error = None;
                    self.connect_tab(ctx, target, auth);
                    self.navigator.auth.clear_password();
                }
                Err(error) => self.navigator.error = Some(error),
            },
            ConnectSaved(id) => {
                let Some(connection) = self.inventory.connection(id).cloned() else {
                    self.navigator.error = Some(format!("Saved connection {id} no longer exists."));
                    return;
                };
                match ResolvedAuth::from_saved(&connection.auth) {
                    Ok(auth) => {
                        self.navigator.error = None;
                        self.connect_tab(ctx, connection.target, auth);
                        self.navigator.auth.clear_password();
                    }
                    Err(error) => self.navigator.error = Some(error),
                }
            }
            Reload => self.reload_config(),
            Hide => self.show_navigator = false,
            CreateProject { name, password } => {
                match self
                    .inventory
                    .create_project_with_password(&name, password.as_deref())
                {
                    Ok(_) => {
                        self.navigator.error = None;
                        self.clear_navigator_forms();
                        self.persist_inventory();
                    }
                    Err(error) => self.navigator.error = Some(error.to_string()),
                }
            }
            RenameProject(id, name) => match self.inventory.rename_project(id, &name) {
                Ok(_) => {
                    self.navigator.error = None;
                    self.navigator.project_form = None;
                    self.persist_inventory();
                }
                Err(error) => {
                    let message = error.to_string();
                    if let Some(form) = self.navigator.project_form.as_mut() {
                        form.error = Some(message);
                    } else {
                        self.navigator.error = Some(message);
                    }
                }
            },
            DeleteProject(id) => match self.inventory.delete_project(id) {
                Ok(_) => {
                    self.navigator.error = None;
                    self.clear_navigator_forms();
                    self.persist_inventory();
                }
                Err(error) => self.navigator.error = Some(error.to_string()),
            },
            CreateConnection(draft) => {
                let Some(project_id) = self.inventory.active_project_id() else {
                    self.navigator.error =
                        Some(String::from("Create a project before saving connections."));
                    return;
                };
                match self.inventory.create_connection(project_id, draft) {
                    Ok(_) => {
                        self.navigator.error = None;
                        self.persist_inventory();
                    }
                    Err(error) => self.navigator.error = Some(error.to_string()),
                }
            }
            UpdateConnection(id, draft) => match self.inventory.update_connection(id, draft) {
                Ok(_) => {
                    self.navigator.error = None;
                    self.persist_inventory();
                }
                Err(error) => self.navigator.error = Some(error.to_string()),
            },
            DeleteConnection(id) => match self.inventory.delete_connection(id) {
                Ok(_) => {
                    self.navigator.error = None;
                    self.navigator.connection_delete_dialog = None;
                    if self
                        .navigator
                        .connection_dialog
                        .as_ref()
                        .is_some_and(|dialog| dialog.editing == Some(id))
                    {
                        self.navigator.connection_dialog = None;
                    }
                    self.persist_inventory();
                }
                Err(error) => self.navigator.error = Some(error.to_string()),
            },
        }
    }

    /// Close the inline rename form and all creation/delete dialogs.
    fn clear_navigator_forms(&mut self) {
        self.navigator.project_form = None;
        self.navigator.project_dialog = None;
        self.navigator.connection_dialog = None;
        self.navigator.connection_delete_dialog = None;
        self.navigator.confirm_delete_project = None;
    }

    /// Render the DataGrip-style creation dialogs and apply their results.
    pub(super) fn render_creation_dialogs(&mut self, ctx: &egui::Context) {
        let palette = self.settings.palette.clone();

        let editing = self
            .navigator
            .connection_dialog
            .as_ref()
            .and_then(|d| d.editing);
        // Connection-type picker: when SSH is chosen, open the SSH connection dialog.
        let mut outcome = None;
        if let Some(dialog) = self.navigator.connection_type_dialog.as_mut() {
            outcome = render_connection_type_dialog(ctx, &palette, dialog);
        }
        if let Some(outcome) = outcome {
            self.navigator.connection_type_dialog = None;
            if let ConnectionTypeDialogOutcome::Select(conn_type) = outcome {
                match conn_type {
                    ConnectionType::Ssh => {
                        let dialog = ConnectionDialogState::create(&self.navigator.auth);
                        self.navigator.connection_dialog = Some(dialog);
                    }
                    ConnectionType::Docker | ConnectionType::Sftp => {
                        self.navigator.error = Some(format!(
                            "{} connections are not implemented yet.",
                            conn_type.label()
                        ));
                    }
                }
            }
        }

        // SSH connection dialog (opened after SSH is chosen in the type picker).
        let mut outcome = None;
        if let Some(dialog) = self.navigator.connection_dialog.as_mut() {
            outcome = render_connection_dialog(ctx, &palette, dialog);
        }
        if let Some(outcome) = outcome {
            self.navigator.connection_dialog = None;
            if let ConnectionDialogOutcome::Save(draft) = outcome {
                let action = match editing {
                    Some(id) => HostsAction::UpdateConnection(id, draft),
                    None => HostsAction::CreateConnection(draft),
                };
                self.handle_hosts_action(ctx, action);
            }
        }

        // Delete-connection confirmation dialog.
        let mut outcome = None;
        if let Some(dialog) = self.navigator.connection_delete_dialog.as_mut() {
            outcome = render_connection_delete_dialog(ctx, &palette, dialog);
        }
        if let Some(outcome) = outcome {
            self.navigator.connection_delete_dialog = None;
            if let ConnectionDeleteDialogOutcome::Delete(id) = outcome {
                self.handle_hosts_action(ctx, HostsAction::DeleteConnection(id));
            }
        }

        // New-project dialog.
        let mut outcome = None;
        if let Some(dialog) = self.navigator.project_dialog.as_mut() {
            outcome = render_project_dialog(ctx, &palette, dialog);
        }
        if let Some(outcome) = outcome {
            self.navigator.project_dialog = None;
            if let ProjectDialogOutcome::Save { name, password } = outcome {
                self.handle_hosts_action(ctx, HostsAction::CreateProject { name, password });
            }
        }
    }

    pub(super) fn show_settings_window(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let palette = self.settings.palette.clone();
        let mut open = self.show_settings;
        let mut changed = false;
        egui::Window::new("Settings")
            .id(egui::Id::new(ids::SETTINGS_WINDOW))
            .open(&mut open)
            .resizable(true)
            .default_width(dim::MODAL_WIDTH)
            .min_width(dim::MODAL_MIN_WIDTH)
            .frame(widgets::dialog_frame(&palette))
            .show(ctx, |ui| {
                changed = settings_panel(ui, &mut self.settings, &mut self.reset_confirmation);
            });
        if changed {
            self.theme_dirty = true;
            ctx.request_repaint();
        }
        if !open {
            self.show_settings = false;
            self.reset_confirmation.reset();
        }
    }

    pub(super) fn show_inspector_panel(&mut self, ctx: &egui::Context) {
        let palette = self.settings.palette.clone();
        let info = self
            .active_tab
            .and_then(|index| self.tabs.get(index))
            .map(|tab| InspectorInfo {
                status: tab.status.label(),
                color: tab.status.color(&palette),
                target: tab.target.clone(),
                cols: tab.terminal.cols(),
                rows: tab.terminal.rows(),
                connected: tab.status.is_connected(),
            });
        let mut hide_inspector = false;
        egui::SidePanel::right(ids::INSPECTOR)
            .resizable(true)
            .default_width(panel::INSPECTOR_WIDTH)
            .width_range(panel::INSPECTOR_MIN..=panel::INSPECTOR_MAX)
            .frame(
                Frame::NONE
                    .fill(palette.surface_color())
                    .inner_margin(margin_all(panel::ISLAND_GUTTER)),
            )
            .show(ctx, |ui| {
                island_frame(&palette).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    tool_window_header(ui, "Inspector", &palette, |ui| {
                        if IconButton::new(Icon::Hide, &palette)
                            .tooltip("Hide inspector (Ctrl+I)")
                            .show(ui)
                            .clicked()
                        {
                            hide_inspector = true;
                        }
                    });
                    Frame::NONE
                        .inner_margin(margin_all(space::THREE))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            let Some(info) = &info else {
                                empty_state(
                                    ui,
                                    &palette,
                                    EmptyState::new(
                                        Icon::Terminal,
                                        "No active tab",
                                        "Open a terminal tab to inspect its connection.",
                                    ),
                                );
                                return;
                            };

                            section_caption(ui, "Active tab", &palette);
                            ui.add_space(space::TWO);
                            egui::Grid::new(ids::INSPECTOR_GRID)
                                .num_columns(2)
                                .spacing([space::TWO, space::TWO])
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("Status")
                                            .size(text::META)
                                            .color(palette.text_muted_color()),
                                    );
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = space::ONE;
                                        let (dot_rect, _) = ui.allocate_exact_size(
                                            Vec2::splat(dim::STATUS_DOT_SIZE),
                                            Sense::hover(),
                                        );
                                        paint_dot(ui.painter(), dot_rect.center(), info.color);
                                        ui.label(
                                            RichText::new(info.status)
                                                .size(text::BODY)
                                                .color(palette.text_color()),
                                        );
                                    });
                                    ui.end_row();
                                    ui.label(
                                        RichText::new("Target")
                                            .size(text::META)
                                            .color(palette.text_muted_color()),
                                    );
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&info.target)
                                                .size(text::BODY)
                                                .color(palette.text_color()),
                                        )
                                        .truncate(),
                                    );
                                    ui.end_row();
                                    ui.label(
                                        RichText::new("Dimensions")
                                            .size(text::META)
                                            .color(palette.text_muted_color()),
                                    );
                                    ui.label(
                                        RichText::new(format!("{}×{}", info.cols, info.rows))
                                            .size(text::BODY)
                                            .color(palette.text_color()),
                                    );
                                    ui.end_row();
                                });

                            ui.add_space(space::FOUR);
                            hairline(ui, &palette);
                            ui.add_space(space::FOUR);
                            section_caption(ui, "Protocols", &palette);
                            ui.add_space(space::TWO);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = space::ONE;
                                let ssh_color = if info.connected {
                                    palette.ssh_accent_color()
                                } else {
                                    palette.text_muted_color()
                                };
                                badge(ui, "[SSH]", ssh_color, &palette);
                                badge(ui, "[K8S]", palette.k8s_accent_color(), &palette);
                                badge(ui, "[SFTP]", palette.sftp_accent_color(), &palette);
                            });

                            ui.add_space(space::FOUR);
                            hairline(ui, &palette);
                            ui.add_space(space::FOUR);
                            section_caption(ui, "Active tunnels", &palette);
                            ui.add_space(space::TWO);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = space::ONE;
                                let (icon_rect, _) = ui.allocate_exact_size(
                                    Vec2::splat(dim::ICON_SMALL),
                                    Sense::hover(),
                                );
                                paint_icon(
                                    ui,
                                    icon_rect,
                                    Icon::Host,
                                    palette.text_muted_color(),
                                    None,
                                );
                                ui.label(
                                    RichText::new("No active tunnels")
                                        .size(text::BODY)
                                        .color(palette.text_muted_color()),
                                );
                            });
                        });
                });
            });
        if hide_inspector {
            self.show_inspector = false;
        }
    }

    pub(super) fn show_prompt_dialog(&mut self, ctx: &egui::Context) {
        let outcome = self
            .active_prompt
            .as_mut()
            .map(|dialog| dialog.show(ctx, &self.settings.palette));
        if let Some(PromptOutcome::Reply(reply)) = outcome {
            if let Some(dialog) = self.active_prompt.take() {
                dialog.pending.reply(reply);
            }
            self.focus_terminal = true;
            self.activate_next_prompt();
            ctx.request_repaint();
        }
    }
}
