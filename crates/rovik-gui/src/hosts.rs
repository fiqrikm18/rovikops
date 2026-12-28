//! Project navigator: projects, quick connect, authentication, saved
//! connections, SSH config aliases, and header actions.
//!
//! The panel receives all state explicitly and returns an action instead of
//! reaching into the app, so it can be rendered and tested in isolation.
//! All spacing and sizing follow the design tokens in [`crate::design`].

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Frame, Id, Key, Layout,
    Pos2, Rect, RichText, ScrollArea, Sense, Vec2, WidgetInfo, WidgetType,
};
use rovik_store::{AuthMode, Connection, ConnectionAuth, ConnectionDraft, Inventory, Project};

use crate::auth::{AuthDraft, mode_label};
use crate::design::{dim, margin_all, space, text};
use crate::icons::Icon;
use crate::ids;
use crate::theme::{Palette, font_semibold};
use crate::widgets::{
    ButtonKind, IconButton, button, button_size, modal_frame, paint_dot, paint_focus_ring,
    section_caption, text_input, text_input_password, tool_window_header,
};

/// Action requested by an interaction in the project navigator.
pub(crate) enum HostsAction {
    /// Connect to a typed quick-connect target or SSH config alias.
    Connect(String),
    /// Connect using a saved connection record.
    ConnectSaved(u64),
    /// Reload `~/.ssh/config`.
    Reload,
    /// Hide the navigator panel.
    Hide,
    /// Open the inventory master-password unlock/setup dialog.
    UnlockInventory,
    /// Switch the active project.
    SelectProject(u64),
    /// Create a project with this name and optional password.
    CreateProject {
        name: String,
        password: Option<String>,
    },
    /// Rename a project.
    RenameProject(u64, String),
    /// Delete a project and its saved connections.
    DeleteProject(u64),
    /// Create a saved connection in the active project.
    CreateConnection(ConnectionDraft),
    /// Update a saved connection.
    UpdateConnection(u64, ConnectionDraft),
    /// Delete a saved connection.
    DeleteConnection(u64),
}

/// Type of connection to create. Only SSH is implemented; Docker and SFTP
/// are listed as placeholders for future integrations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConnectionType {
    Ssh,
    Docker,
    Sftp,
}

impl ConnectionType {
    /// Every connection type in display order.
    pub const ALL: [Self; 3] = [Self::Ssh, Self::Docker, Self::Sftp];

    /// Human-readable label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ssh => "SSH",
            Self::Docker => "Docker",
            Self::Sftp => "SFTP",
        }
    }

    /// Whether this type is implemented and can be created.
    pub fn is_available(self) -> bool {
        matches!(self, Self::Ssh)
    }
}

/// State for the connection-type picker dialog.
pub(crate) struct ConnectionTypeDialogState {
    pub(crate) selected: ConnectionType,
    pub(crate) error: Option<String>,
}

impl ConnectionTypeDialogState {
    pub(crate) fn create() -> Self {
        Self {
            selected: ConnectionType::Ssh,
            error: None,
        }
    }
}

/// Outcome of the connection-type picker dialog.
pub(crate) enum ConnectionTypeDialogOutcome {
    /// Create a connection of this type.
    Select(ConnectionType),
    /// Dismiss without creating.
    Cancel,
}

/// Inline create/rename project form.
pub(crate) struct ProjectForm {
    /// `None` creates a new project; `Some(id)` renames that project.
    pub(crate) editing: Option<u64>,
    pub(crate) name: String,
    pub(crate) error: Option<String>,
}

impl ProjectForm {
    fn rename(project: &Project) -> Self {
        Self {
            editing: Some(project.id),
            name: project.name.clone(),
            error: None,
        }
    }
}

/// DataGrip-style modal state for creating or editing a saved connection.
///
/// The structured Host / Port / User fields are composed into the store's
/// single `target` string on save, so the inventory model is unchanged.
pub(crate) struct ConnectionDialogState {
    /// `None` creates a new connection; `Some(id)` edits that connection.
    pub(crate) editing: Option<u64>,
    pub(crate) name: String,
    pub(crate) host: String,
    pub(crate) port: String,
    pub(crate) user: String,
    pub(crate) mode: AuthMode,
    pub(crate) key_path: String,
    pub(crate) cert_path: String,
    pub(crate) error: Option<String>,
    pub(crate) focus_requested: bool,
}

impl ConnectionDialogState {
    pub(crate) fn create(prefill: &AuthDraft) -> Self {
        Self {
            editing: None,
            name: String::new(),
            host: String::new(),
            port: String::new(),
            user: String::new(),
            mode: prefill.mode,
            key_path: prefill.key_path.clone(),
            cert_path: prefill.cert_path.clone(),
            error: None,
            focus_requested: false,
        }
    }

    pub(crate) fn edit(connection: &Connection) -> Self {
        let parts = decompose_target(&connection.target);
        Self {
            editing: Some(connection.id),
            name: connection.name.clone(),
            host: parts.host,
            port: parts.port,
            user: parts.user,
            mode: connection.auth.mode,
            key_path: connection.auth.key_path.clone().unwrap_or_default(),
            cert_path: connection
                .auth
                .openssh_cert_path
                .clone()
                .unwrap_or_default(),
            error: None,
            focus_requested: false,
        }
    }

    /// Build the inventory draft, composing the target from the fields.
    pub(crate) fn draft(&self) -> ConnectionDraft {
        ConnectionDraft {
            name: self.name.trim().to_owned(),
            target: compose_target(&self.user, &self.host, &self.port),
            auth: ConnectionAuth {
                mode: self.mode,
                key_path: Some(self.key_path.clone()),
                openssh_cert_path: Some(self.cert_path.clone()),
            },
        }
    }
}

/// The connection dialog's result.
pub(crate) enum ConnectionDialogOutcome {
    /// Save with this draft.
    Save(ConnectionDraft),
    /// Dismiss without saving.
    Cancel,
}

/// Modal state for creating a project. Rename stays inline via [`ProjectForm`].
pub(crate) struct ProjectDialogState {
    pub(crate) name: String,
    pub(crate) password: String,
    pub(crate) confirm_password: String,
    pub(crate) error: Option<String>,
    pub(crate) focus_requested: bool,
}

impl ProjectDialogState {
    pub(crate) fn create() -> Self {
        Self {
            name: String::new(),
            password: String::new(),
            confirm_password: String::new(),
            error: None,
            focus_requested: false,
        }
    }
}

/// The project dialog's result.
pub(crate) enum ProjectDialogOutcome {
    /// Create a project with this name and optional password.
    Save {
        name: String,
        password: Option<String>,
    },
    /// Dismiss without saving.
    Cancel,
}

/// State for the select-project dialog shown at startup.
pub(crate) struct SelectProjectDialogState {
    pub(crate) selected_project: Option<u64>,
    pub(crate) password: String,
    pub(crate) error: Option<String>,
    pub(crate) focus_requested: bool,
}

impl SelectProjectDialogState {
    pub(crate) fn create() -> Self {
        Self {
            selected_project: None,
            password: String::new(),
            error: None,
            focus_requested: false,
        }
    }
}

/// Outcome of the select-project dialog.
pub(crate) enum SelectProjectDialogOutcome {
    /// Open the selected project.
    Open(u64),
    /// Create a new project.
    NewProject,
    /// Dismiss and stay on the empty workspace.
    Cancel,
}

/// A target split into its display fields for the connection dialog.
struct TargetParts {
    user: String,
    host: String,
    port: String,
}

/// Compose `user@host:port`, omitting blank parts so SSH config defaults apply.
fn compose_target(user: &str, host: &str, port: &str) -> String {
    let user = user.trim();
    let host = host.trim();
    let port = port.trim();
    let mut target = String::new();
    if !user.is_empty() {
        target.push_str(user);
        target.push('@');
    }
    target.push_str(host);
    if !port.is_empty() {
        target.push(':');
        target.push_str(port);
    }
    target
}

/// Decompose a saved target into display fields, mirroring the `rovik-ssh`
/// target grammar including bracketed IPv6. A bare alias lands in `host`.
fn decompose_target(target: &str) -> TargetParts {
    let target = target.trim();
    let (user, destination) = match target.split_once('@') {
        Some((user, destination)) => (user.to_owned(), destination),
        None => (String::new(), target),
    };
    let (host, port) = if let Some(rest) = destination.strip_prefix('[') {
        match rest.find(']') {
            Some(close) => {
                let host = format!("[{}]", &rest[..close]);
                let tail = &rest[close + 1..];
                (host, tail.strip_prefix(':').unwrap_or("").to_owned())
            }
            None => (destination.to_owned(), String::new()),
        }
    } else {
        match destination.matches(':').count() {
            1 => match destination.split_once(':') {
                Some((host, port)) => (host.to_owned(), port.to_owned()),
                None => (destination.to_owned(), String::new()),
            },
            // No colon, or several (a bare IPv6 literal): all host.
            _ => (destination.to_owned(), String::new()),
        }
    };
    TargetParts { user, host, port }
}

/// Validate the connection dialog fields before composing a draft.
fn connection_dialog_error(dialog: &ConnectionDialogState) -> Option<String> {
    if dialog.name.trim().is_empty() {
        return Some(String::from("Name is required."));
    }
    if dialog.host.trim().is_empty() {
        return Some(String::from("Host is required."));
    }
    let port = dialog.port.trim();
    if !port.is_empty() && !matches!(port.parse::<u16>(), Ok(1..=65535)) {
        return Some(String::from("Port must be a number between 1 and 65535."));
    }
    if dialog.mode == AuthMode::PublicKey
        && !dialog.cert_path.trim().is_empty()
        && dialog.key_path.trim().is_empty()
    {
        return Some(String::from(
            "Certificate path requires a private key path.",
        ));
    }
    None
}

/// Render the new/edit connection modal and report the user's action.
pub(crate) fn render_connection_dialog(
    ctx: &egui::Context,
    palette: &Palette,
    dialog: &mut ConnectionDialogState,
) -> Option<ConnectionDialogOutcome> {
    let mut outcome = None;
    let modal = egui::Modal::new(Id::new(ids::CONNECTION_DIALOG))
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            ui.set_min_width(dim::DIALOG_MIN_WIDTH);
            ui.set_max_width(dim::DIALOG_MAX_WIDTH);
            outcome = connection_dialog_body(ui, palette, dialog);
        });
    if modal.should_close() {
        return Some(ConnectionDialogOutcome::Cancel);
    }
    outcome
}

fn connection_dialog_body(
    ui: &mut egui::Ui,
    palette: &Palette,
    dialog: &mut ConnectionDialogState,
) -> Option<ConnectionDialogOutcome> {
    dialog_title(
        ui,
        if dialog.editing.is_some() {
            "Edit connection"
        } else {
            "New connection"
        },
        palette.text_color(),
    );
    ui.add_space(space::TWO);
    field_label(ui, "Name", palette);
    let name_response = text_input(
        ui,
        &mut dialog.name,
        "web-01",
        ui.available_width(),
        palette,
    );
    ui.add_space(space::ONE);
    field_label(ui, "Host", palette);
    let host_response = text_input(
        ui,
        &mut dialog.host,
        "example.com",
        ui.available_width(),
        palette,
    );
    ui.add_space(space::ONE);
    field_label(ui, "User", palette);
    let user_response = text_input(
        ui,
        &mut dialog.user,
        "optional",
        ui.available_width(),
        palette,
    );
    ui.add_space(space::ONE);
    field_label(ui, "Port", palette);
    let port_response = text_input(
        ui,
        &mut dialog.port,
        "optional",
        ui.available_width(),
        palette,
    );
    ui.add_space(space::ONE);
    field_label(ui, "Authentication", palette);
    let mut mode = dialog.mode;
    egui::ComboBox::from_id_salt(ids::CONNECTION_AUTH_COMBO)
        .selected_text(mode_label(mode))
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for option in AuthMode::ALL {
                ui.selectable_value(&mut mode, option, mode_label(option));
            }
        });
    dialog.mode = mode;
    ui.add_space(space::ONE);
    match dialog.mode {
        AuthMode::Auto => {
            muted_note(
                ui,
                palette,
                "Tries keys, then password and keyboard-interactive prompts.",
            );
        }
        AuthMode::PublicKey => {
            field_label(ui, "Private key path", palette);
            text_input(
                ui,
                &mut dialog.key_path,
                "agent / config / default keys",
                ui.available_width(),
                palette,
            );
            ui.add_space(space::ONE);
            field_label(ui, "Certificate path (optional)", palette);
            text_input(
                ui,
                &mut dialog.cert_path,
                "id_ed25519-cert.pub",
                ui.available_width(),
                palette,
            );
        }
        AuthMode::Password => {
            muted_note(
                ui,
                palette,
                "Password is requested when connecting; it is never saved.",
            );
        }
        AuthMode::KeyboardInteractive => {
            muted_note(
                ui,
                palette,
                "Server prompts open in a dialog while connecting.",
            );
        }
    }
    if !dialog.focus_requested {
        name_response.request_focus();
        dialog.focus_requested = true;
    }
    dialog.error = connection_dialog_error(dialog);
    if let Some(error) = dialog.error.as_ref() {
        ui.add_space(space::ONE);
        ui.label(
            RichText::new(error)
                .size(text::META)
                .color(palette.alert_color()),
        );
    }
    let text_focused = name_response.has_focus()
        || host_response.has_focus()
        || user_response.has_focus()
        || port_response.has_focus();
    let enter_submit = ui.input(|input| input.key_pressed(Key::Enter)) && text_focused;
    let can_save = dialog.error.is_none();
    let draft = dialog.draft();
    ui.add_space(space::FOUR);
    let mut action = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let save_clicked = button(ui, "Save", ButtonKind::Primary, palette, can_save).clicked();
        let cancel_clicked = button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked();
        if (save_clicked || enter_submit) && can_save {
            action = Some(ConnectionDialogOutcome::Save(draft));
        }
        if cancel_clicked {
            action = Some(ConnectionDialogOutcome::Cancel);
        }
    });
    action
}

/// Render the new project modal and report the user's action.
pub(crate) fn render_project_dialog(
    ctx: &egui::Context,
    palette: &Palette,
    dialog: &mut ProjectDialogState,
) -> Option<ProjectDialogOutcome> {
    let mut outcome = None;
    let modal = egui::Modal::new(Id::new(ids::PROJECT_DIALOG))
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            ui.set_min_width(dim::DIALOG_MIN_WIDTH);
            outcome = project_dialog_body(ui, palette, dialog);
        });
    if modal.should_close() {
        return Some(ProjectDialogOutcome::Cancel);
    }
    outcome
}

fn project_dialog_body(
    ui: &mut egui::Ui,
    palette: &Palette,
    dialog: &mut ProjectDialogState,
) -> Option<ProjectDialogOutcome> {
    dialog_title(ui, "New project", palette.text_color());
    ui.add_space(space::TWO);
    field_label(ui, "Name", palette);
    let name_response = text_input(
        ui,
        &mut dialog.name,
        "Project name",
        ui.available_width(),
        palette,
    );
    if !dialog.focus_requested {
        name_response.request_focus();
        dialog.focus_requested = true;
    }
    ui.add_space(space::ONE);
    field_label(ui, "Password (optional)", palette);
    let password_response = text_input_password(
        ui,
        &mut dialog.password,
        "Leave empty for no password",
        ui.available_width(),
        palette,
    );
    ui.add_space(space::ONE);
    field_label(ui, "Confirm password", palette);
    let confirm_response = text_input_password(
        ui,
        &mut dialog.confirm_password,
        "Confirm",
        ui.available_width(),
        palette,
    );
    if !dialog.confirm_password.is_empty() && dialog.password != dialog.confirm_password {
        ui.add_space(space::ONE);
        ui.label(
            RichText::new("Passwords do not match.")
                .size(text::META)
                .color(palette.alert_color()),
        );
    }
    dialog.error = if dialog.name.trim().is_empty() {
        Some(String::from("Name is required."))
    } else if !dialog.confirm_password.is_empty() && dialog.password != dialog.confirm_password {
        Some(String::from("Passwords do not match."))
    } else {
        None
    };
    if let Some(error) = dialog.error.as_ref() {
        ui.add_space(space::ONE);
        ui.label(
            RichText::new(error)
                .size(text::META)
                .color(palette.alert_color()),
        );
    }
    let can_save = dialog.error.is_none();
    let text_focused =
        name_response.has_focus() || password_response.has_focus() || confirm_response.has_focus();
    let enter_submit = ui.input(|input| input.key_pressed(Key::Enter)) && text_focused;
    let name = dialog.name.trim().to_owned();
    let password = if dialog.password.trim().is_empty() {
        None
    } else {
        Some(dialog.password.trim().to_owned())
    };
    ui.add_space(space::FOUR);
    let mut action = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let create_clicked = button(ui, "Create", ButtonKind::Primary, palette, can_save).clicked();
        let cancel_clicked = button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked();
        if (create_clicked || enter_submit) && can_save {
            action = Some(ProjectDialogOutcome::Save { name, password });
        }
        if cancel_clicked {
            action = Some(ProjectDialogOutcome::Cancel);
        }
    });
    action
}

/// Render the connection-type picker dialog and report the user's choice.
pub(crate) fn render_connection_type_dialog(
    ctx: &egui::Context,
    palette: &Palette,
    dialog: &mut ConnectionTypeDialogState,
) -> Option<ConnectionTypeDialogOutcome> {
    let mut outcome = None;
    let modal = egui::Modal::new(Id::new(ids::CONNECTION_DIALOG))
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            ui.set_min_width(dim::DIALOG_MIN_WIDTH);
            ui.set_max_width(dim::DIALOG_MAX_WIDTH);
            outcome = connection_type_dialog_body(ui, palette, dialog);
        });
    if modal.should_close() {
        return Some(ConnectionTypeDialogOutcome::Cancel);
    }
    outcome
}

fn connection_type_dialog_body(
    ui: &mut egui::Ui,
    palette: &Palette,
    dialog: &mut ConnectionTypeDialogState,
) -> Option<ConnectionTypeDialogOutcome> {
    dialog_title(ui, "New connection", palette.text_color());
    ui.add_space(space::TWO);
    dialog_body(
        ui,
        palette,
        "Choose the kind of connection to create. Only SSH is available now; \
         Docker and SFTP are planned for future releases.",
    );
    ui.add_space(space::THREE);
    for conn_type in ConnectionType::ALL {
        let selected = dialog.selected == conn_type;
        let available = conn_type.is_available();
        let response = ui.selectable_label(
            selected,
            RichText::new(conn_type.label())
                .size(text::BODY)
                .color(if available {
                    palette.text_color()
                } else {
                    palette.text_muted_color()
                }),
        );
        if response.clicked() && available {
            dialog.selected = conn_type;
        }
        if !available {
            response.on_hover_text("Coming soon");
        }
    }
    ui.add_space(space::ONE);
    if let Some(error) = dialog.error.as_ref() {
        ui.label(
            RichText::new(error)
                .size(text::META)
                .color(palette.alert_color()),
        );
    }
    let can_select = ConnectionType::ALL
        .iter()
        .any(|t| *t == dialog.selected && t.is_available());
    ui.add_space(space::FOUR);
    let mut action = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let select_clicked =
            button(ui, "Select", ButtonKind::Primary, palette, can_select).clicked();
        let cancel_clicked = button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked();
        if select_clicked && can_select {
            action = Some(ConnectionTypeDialogOutcome::Select(dialog.selected));
        }
        if cancel_clicked {
            action = Some(ConnectionTypeDialogOutcome::Cancel);
        }
    });
    action
}

/// Render the select-project dialog shown at startup.
pub(crate) fn render_select_project_dialog(
    ctx: &egui::Context,
    palette: &Palette,
    inventory: &Inventory,
    dialog: &mut SelectProjectDialogState,
) -> Option<SelectProjectDialogOutcome> {
    let mut outcome = None;
    let modal = egui::Modal::new(Id::new(ids::PROJECT_DIALOG))
        .frame(modal_frame(palette))
        .show(ctx, |ui| {
            ui.set_min_width(dim::DIALOG_MIN_WIDTH);
            ui.set_max_width(dim::DIALOG_MAX_WIDTH);
            outcome = select_project_dialog_body(ui, palette, inventory, dialog);
        });
    if modal.should_close() {
        return Some(SelectProjectDialogOutcome::Cancel);
    }
    outcome
}

fn select_project_dialog_body(
    ui: &mut egui::Ui,
    palette: &Palette,
    inventory: &Inventory,
    dialog: &mut SelectProjectDialogState,
) -> Option<SelectProjectDialogOutcome> {
    dialog_title(ui, "Select project", palette.text_color());
    ui.add_space(space::TWO);
    dialog_body(
        ui,
        palette,
        "Choose a project to open. Locked projects require a password.",
    );
    ui.add_space(space::THREE);
    for project in inventory.projects() {
        let locked = project.password_hash.is_some();
        let selected = dialog.selected_project == Some(project.id);
        ui.horizontal(|ui| {
            let radio = ui.radio(selected, project.name.as_str());
            if radio.clicked() {
                dialog.selected_project = Some(project.id);
            }
            if locked {
                ui.label(RichText::new("🔒").size(text::BODY));
            }
        });
        if selected && locked {
            ui.add_space(space::ONE);
            let password_response = text_input_password(
                ui,
                &mut dialog.password,
                "Project password",
                ui.available_width(),
                palette,
            );
            if !dialog.focus_requested {
                password_response.request_focus();
                dialog.focus_requested = true;
            }
            if let Some(error) = dialog.error.as_ref() {
                ui.label(
                    RichText::new(error)
                        .size(text::META)
                        .color(palette.alert_color()),
                );
            }
        }
    }
    ui.add_space(space::FOUR);
    let can_open = dialog.selected_project.is_some()
        && match dialog.selected_project {
            Some(id) => {
                let locked = inventory
                    .project(id)
                    .map(|p| p.password_hash.is_some())
                    .unwrap_or(false);
                if locked {
                    !dialog.password.is_empty()
                } else {
                    true
                }
            }
            None => false,
        };
    let mut action = None;
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        let open_clicked = button(ui, "Open", ButtonKind::Primary, palette, can_open).clicked();
        let new_clicked = button(ui, "New project", ButtonKind::Secondary, palette, true).clicked();
        let cancel_clicked = button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked();
        if open_clicked && can_open {
            action = Some(SelectProjectDialogOutcome::Open(
                dialog.selected_project.expect("checked above"),
            ));
        }
        if new_clicked {
            action = Some(SelectProjectDialogOutcome::NewProject);
        }
        if cancel_clicked {
            action = Some(SelectProjectDialogOutcome::Cancel);
        }
    });
    action
}

fn dialog_title(ui: &mut egui::Ui, title: &str, color: Color32) {
    ui.label(
        RichText::new(title)
            .font(font_semibold(text::SECTION_TITLE))
            .color(color),
    );
}

/// Navigator UI state owned by the app across frames.
#[derive(Default)]
pub(crate) struct NavigatorState {
    pub(crate) quick_connect: String,
    pub(crate) auth: AuthDraft,
    /// Inline rename form; project creation uses [`Self::project_dialog`].
    pub(crate) project_form: Option<ProjectForm>,
    /// Modal new-project dialog.
    pub(crate) project_dialog: Option<ProjectDialogState>,
    /// Modal new/edit-connection dialog.
    pub(crate) connection_dialog: Option<ConnectionDialogState>,
    /// Modal connection-type picker dialog.
    pub(crate) connection_type_dialog: Option<ConnectionTypeDialogState>,
    /// Modal select-project dialog shown at startup.
    pub(crate) select_project_dialog: Option<SelectProjectDialogState>,
    pub(crate) confirm_delete_project: Option<u64>,
    pub(crate) confirm_delete_connection: Option<u64>,
    pub(crate) error: Option<String>,
}

pub(crate) struct HostsPanel<'a> {
    pub(crate) state: &'a mut NavigatorState,
    pub(crate) inventory: &'a Inventory,
    pub(crate) store_error: Option<&'a str>,
    /// True while the encrypted inventory is locked; project and connection
    /// management is disabled and an unlock action is offered instead.
    pub(crate) locked: bool,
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
        let HostsPanel {
            state,
            inventory,
            store_error,
            locked,
            aliases,
            config_error,
            pending_targets,
            active_targets,
            selected_target,
            focus_quick_connect,
            palette,
        } = self;
        let mut action = None;
        let mut reload_clicked = false;
        let mut hide_clicked = false;
        tool_window_header(ui, "Project", palette, |ui| {
            if IconButton::new(Icon::Hide, palette)
                .tooltip("Hide navigator (Ctrl+B)")
                .show(ui)
                .clicked()
            {
                hide_clicked = true;
            }
            if IconButton::new(Icon::Reload, palette)
                .tooltip("Reload SSH config")
                .show(ui)
                .clicked()
            {
                reload_clicked = true;
            }
        });
        if hide_clicked {
            return Some(HostsAction::Hide);
        }
        if reload_clicked {
            return Some(HostsAction::Reload);
        }

        Frame::NONE
            .inner_margin(margin_all(space::TWO))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ScrollArea::vertical()
                    .id_salt(ids::NAVIGATOR_SCROLL)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        show_project_section(
                            ui,
                            state,
                            inventory,
                            palette,
                            store_error,
                            locked,
                            &mut action,
                        );
                        show_quick_connect(ui, state, palette, focus_quick_connect, &mut action);
                        show_authentication_section(ui, &mut state.auth, palette);
                        show_connections_section(
                            ui,
                            state,
                            inventory,
                            palette,
                            locked,
                            pending_targets,
                            active_targets,
                            selected_target,
                            &mut action,
                        );
                        show_ssh_config_section(
                            ui,
                            aliases,
                            config_error,
                            palette,
                            pending_targets,
                            active_targets,
                            selected_target,
                            state.auth.resolve().is_ok(),
                            &mut action,
                        );
                    });
            });

        action
    }
}

fn show_project_section(
    ui: &mut egui::Ui,
    state: &mut NavigatorState,
    inventory: &Inventory,
    palette: &Palette,
    store_error: Option<&str>,
    locked: bool,
    action: &mut Option<HostsAction>,
) {
    if locked {
        ui.add_space(space::TWO);
        ui.label(
            RichText::new("Inventory locked")
                .size(text::BODY)
                .color(palette.text_secondary_color()),
        );
        ui.add_space(space::ONE);
        muted_note(
            ui,
            palette,
            "Unlock the encrypted inventory to manage projects and saved connections.",
        );
        ui.add_space(space::ONE);
        if button(ui, "Unlock inventory", ButtonKind::Primary, palette, true).clicked() {
            *action = Some(HostsAction::UnlockInventory);
        }
        ui.add_space(space::TWO);
        let width = ui.available_width();
        let (separator_rect, _) =
            ui.allocate_exact_size(Vec2::new(width, dim::HAIRLINE), Sense::hover());
        ui.painter().hline(
            separator_rect.x_range(),
            separator_rect.center().y,
            egui::Stroke::new(dim::HAIRLINE, palette.border_color()),
        );
        return;
    }

    if let Some(error) = store_error {
        ui.label(
            RichText::new(format!("Inventory error: {error}"))
                .size(text::META)
                .color(palette.alert_color()),
        );
        ui.add_space(space::ONE);
    }

    let active_project_id = inventory.active_project_id();
    let active_name = inventory
        .active_project()
        .map(|project| project.name.as_str())
        .unwrap_or("No project");
    egui::ComboBox::from_id_salt(ids::PROJECT_SELECTOR)
        .selected_text(active_name)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for project in inventory.projects() {
                if ui
                    .selectable_label(active_project_id == Some(project.id), &project.name)
                    .clicked()
                {
                    *action = Some(HostsAction::SelectProject(project.id));
                    ui.close();
                }
            }
        });
    ui.add_space(space::ONE);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(space::ONE, 0.0);
        if compact_icon_button(ui, Icon::Plus, "New project", palette).clicked() {
            state.project_dialog = Some(ProjectDialogState::create());
            state.project_form = None;
            state.connection_dialog = None;
            state.confirm_delete_project = None;
            state.confirm_delete_connection = None;
            state.error = None;
        }
        if let Some(project) = inventory.active_project() {
            if compact_icon_button(ui, Icon::Rename, "Rename project", palette).clicked() {
                state.project_form = Some(ProjectForm::rename(project));
                state.confirm_delete_project = None;
            }
            if compact_icon_button(ui, Icon::Delete, "Delete project", palette).clicked() {
                state.confirm_delete_project = Some(project.id);
                state.project_form = None;
            }
        }
    });

    if let Some(error) = &state.error {
        ui.add_space(space::ONE);
        ui.label(
            RichText::new(error)
                .size(text::META)
                .color(palette.alert_color()),
        );
    }

    let mut close_project_form = false;
    if let Some(form) = state.project_form.as_mut() {
        let editing = form.editing;
        let mut submit = false;
        let mut cancel = false;
        ui.add_space(space::ONE);
        section_caption(
            ui,
            if editing.is_some() {
                "Rename project"
            } else {
                "New project"
            },
            palette,
        );
        ui.add_space(space::ONE);
        let response = text_input(
            ui,
            &mut form.name,
            "Project name",
            ui.available_width(),
            palette,
        );
        let enter = response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if let Some(error) = &form.error {
            ui.add_space(space::ONE);
            ui.label(
                RichText::new(error)
                    .size(text::META)
                    .color(palette.alert_color()),
            );
        }
        let can_save = !form.name.trim().is_empty();
        ui.add_space(space::TWO);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if button(
                ui,
                if editing.is_some() { "Save" } else { "Create" },
                ButtonKind::Primary,
                palette,
                can_save,
            )
            .clicked()
            {
                submit = true;
            }
            if button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked() {
                cancel = true;
            }
        });
        if submit || (enter && can_save) {
            let name = form.name.trim().to_owned();
            *action = Some(match editing {
                Some(id) => HostsAction::RenameProject(id, name),
                None => HostsAction::CreateProject {
                    name,
                    password: None,
                },
            });
        }
        if cancel {
            close_project_form = true;
        }
    }
    if close_project_form {
        state.project_form = None;
    }

    if let Some(id) = state.confirm_delete_project {
        if let Some(project) = inventory.project(id) {
            let prompt = format!(
                "Delete project \"{}\" and its saved connections?",
                project.name
            );
            ui.add_space(space::ONE);
            ui.label(
                RichText::new(prompt)
                    .size(text::META)
                    .color(palette.text_secondary_color()),
            );
            ui.add_space(space::ONE);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Delete", ButtonKind::Danger, palette, true).clicked() {
                    *action = Some(HostsAction::DeleteProject(id));
                }
                if button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked() {
                    state.confirm_delete_project = None;
                }
            });
        } else {
            state.confirm_delete_project = None;
        }
    }

    ui.add_space(space::TWO);
    let width = ui.available_width();
    let (separator_rect, _) =
        ui.allocate_exact_size(Vec2::new(width, dim::HAIRLINE), Sense::hover());
    ui.painter().hline(
        separator_rect.x_range(),
        separator_rect.center().y,
        egui::Stroke::new(dim::HAIRLINE, palette.border_color()),
    );
}

fn show_quick_connect(
    ui: &mut egui::Ui,
    state: &mut NavigatorState,
    palette: &Palette,
    focus_quick_connect: bool,
    action: &mut Option<HostsAction>,
) {
    let auth_valid = state.auth.resolve().is_ok();
    ui.add_space(space::TWO);
    ui.label(
        RichText::new("Quick connect")
            .size(text::BODY)
            .color(palette.text_secondary_color()),
    );
    ui.add_space(space::ONE);
    let connect_size = button_size(ui, "Connect");
    let input_width =
        (ui.available_width() - connect_size.x - space::TWO).max(dim::BUTTON_HEIGHT * 2.0);
    let mut submit = false;
    ui.horizontal(|ui| {
        let response = text_input(
            ui,
            &mut state.quick_connect,
            "user@host[:port]",
            input_width,
            palette,
        );
        if focus_quick_connect {
            response.request_focus();
        }
        if response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
            submit = true;
        }
        let target = state.quick_connect.trim().to_owned();
        if button(
            ui,
            "Connect",
            ButtonKind::Primary,
            palette,
            !target.is_empty() && auth_valid,
        )
        .clicked()
        {
            submit = true;
        }
    });
    if submit {
        let target = state.quick_connect.trim().to_owned();
        if !target.is_empty() && auth_valid {
            state.quick_connect.clear();
            *action = Some(HostsAction::Connect(target));
        }
    }
}

fn show_authentication_section(ui: &mut egui::Ui, auth: &mut AuthDraft, palette: &Palette) {
    ui.add_space(space::THREE);
    section_caption(ui, "Authentication", palette);
    ui.add_space(space::ONE);
    let mut mode = auth.mode;
    egui::ComboBox::from_id_salt(ids::AUTH_METHOD_COMBO)
        .selected_text(mode_label(mode))
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            for option in AuthMode::ALL {
                ui.selectable_value(&mut mode, option, mode_label(option));
            }
        });
    auth.mode = mode;
    ui.add_space(space::ONE);
    match auth.mode {
        AuthMode::Auto => {
            muted_note(
                ui,
                palette,
                "Tries keys, then password and keyboard-interactive prompts.",
            );
        }
        AuthMode::PublicKey => {
            field_label(ui, "Private key path", palette);
            text_input(
                ui,
                &mut auth.key_path,
                "agent / config / default keys",
                ui.available_width(),
                palette,
            );
            ui.add_space(space::ONE);
            field_label(ui, "Certificate path (optional)", palette);
            text_input(
                ui,
                &mut auth.cert_path,
                "id_ed25519-cert.pub",
                ui.available_width(),
                palette,
            );
            ui.add_space(space::ONE);
            muted_note(
                ui,
                palette,
                "Blank key uses ssh-agent, SSH config identities, or default keys.",
            );
        }
        AuthMode::Password => {
            field_label(ui, "Password", palette);
            text_input_password(
                ui,
                &mut auth.password,
                "Prompt when blank",
                ui.available_width(),
                palette,
            );
            ui.add_space(space::ONE);
            muted_note(ui, palette, "Kept in memory only; clears after connecting.");
        }
        AuthMode::KeyboardInteractive => {
            muted_note(
                ui,
                palette,
                "Server prompts open in a dialog while connecting.",
            );
        }
    }
    if let Err(error) = auth.resolve() {
        ui.add_space(space::ONE);
        ui.label(
            RichText::new(error)
                .size(text::META)
                .color(palette.alert_color()),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn show_connections_section(
    ui: &mut egui::Ui,
    state: &mut NavigatorState,
    inventory: &Inventory,
    palette: &Palette,
    locked: bool,
    pending_targets: &[String],
    active_targets: &[String],
    selected_target: Option<&str>,
    action: &mut Option<HostsAction>,
) {
    ui.add_space(space::THREE);
    if locked {
        section_caption(ui, "Connections", palette);
        ui.add_space(space::ONE);
        muted_note(
            ui,
            palette,
            "Inventory locked — unlock to see saved connections.",
        );
        return;
    }
    ui.horizontal(|ui| {
        section_caption(ui, "Connections", palette);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let can_add = inventory.active_project_id().is_some()
                && state.connection_dialog.is_none()
                && state.connection_type_dialog.is_none();
            if compact_icon_button_enabled(ui, Icon::Plus, "New connection", palette, can_add)
                .clicked()
            {
                let dialog = ConnectionTypeDialogState::create();
                state.connection_type_dialog = Some(dialog);
                state.confirm_delete_connection = None;
                state.error = None;
            }
        });
    });

    if let Some(id) = state.confirm_delete_connection {
        if let Some(connection) = inventory.connection(id) {
            let prompt = format!("Delete saved connection \"{}\"?", connection.name);
            ui.add_space(space::ONE);
            ui.label(
                RichText::new(prompt)
                    .size(text::META)
                    .color(palette.text_secondary_color()),
            );
            ui.add_space(space::ONE);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "Delete", ButtonKind::Danger, palette, true).clicked() {
                    *action = Some(HostsAction::DeleteConnection(id));
                }
                if button(ui, "Cancel", ButtonKind::Secondary, palette, true).clicked() {
                    state.confirm_delete_connection = None;
                }
            });
        } else {
            state.confirm_delete_connection = None;
        }
    }

    if let Some(project_id) = inventory.active_project_id() {
        let connections = inventory.connections_for(project_id);
        if connections.is_empty()
            && state.connection_dialog.is_none()
            && state.connection_type_dialog.is_none()
            && state.confirm_delete_connection.is_none()
        {
            ui.add_space(space::ONE);
            muted_note(ui, palette, "No saved connections in this project.");
        } else {
            ui.add_space(space::ONE);
            for connection in connections {
                let target = connection.target.as_str();
                let active = active_targets.iter().any(|item| item == target);
                let pending = pending_targets.iter().any(|item| item == target);
                let selected = selected_target == Some(target);
                let dot_color = if active {
                    palette.ssh_accent_color()
                } else if pending {
                    palette.warn_color()
                } else {
                    palette.text_muted_color()
                };
                let state_hint = if active {
                    "Connected — click to open a new tab"
                } else if pending {
                    "Connecting — click to view"
                } else {
                    "Click to connect"
                };
                let tooltip = format!(
                    "{} · {} — {state_hint}",
                    connection.target,
                    mode_label(connection.auth.mode)
                );
                match saved_connection_row(ui, connection, selected, dot_color, &tooltip, palette) {
                    ConnectionRowAction::Connect => {
                        *action = Some(HostsAction::ConnectSaved(connection.id));
                    }
                    ConnectionRowAction::Edit => {
                        state.connection_dialog = Some(ConnectionDialogState::edit(connection));
                        state.confirm_delete_connection = None;
                        state.error = None;
                    }
                    ConnectionRowAction::Delete => {
                        state.confirm_delete_connection = Some(connection.id);
                        state.connection_dialog = None;
                    }
                    ConnectionRowAction::None => {}
                }
            }
        }
    } else {
        ui.add_space(space::ONE);
        muted_note(ui, palette, "Create a project to save connections.");
    }
}

#[allow(clippy::too_many_arguments)]
fn show_ssh_config_section(
    ui: &mut egui::Ui,
    aliases: &[String],
    config_error: Option<&str>,
    palette: &Palette,
    pending_targets: &[String],
    active_targets: &[String],
    selected_target: Option<&str>,
    auth_valid: bool,
    action: &mut Option<HostsAction>,
) {
    ui.add_space(space::THREE);
    section_caption(ui, "SSH config", palette);
    ui.add_space(space::ONE);
    if let Some(error) = config_error {
        ui.label(
            RichText::new(format!("SSH config error: {error}"))
                .size(text::BODY)
                .color(palette.alert_color()),
        );
        ui.add_space(space::ONE);
    }
    if aliases.is_empty() {
        muted_note(
            ui,
            palette,
            "No literal hosts found in SSH config. Use quick connect.",
        );
        return;
    }
    ui.spacing_mut().item_spacing.y = space::ONE;
    for alias in aliases {
        let active = active_targets.iter().any(|target| target == alias);
        let pending = pending_targets.iter().any(|target| target == alias);
        let selected = selected_target == Some(alias.as_str());
        let dot_color = if active {
            palette.ssh_accent_color()
        } else if pending {
            palette.warn_color()
        } else {
            palette.text_muted_color()
        };
        let tooltip = if active {
            "Connected tab — click to activate"
        } else if pending {
            "Connecting — click to view"
        } else {
            "Open a new terminal tab"
        };
        if host_row(ui, alias, selected, dot_color, tooltip, palette) && auth_valid {
            *action = Some(HostsAction::Connect(alias.clone()));
        }
    }
}

fn compact_icon_button(
    ui: &mut egui::Ui,
    icon: Icon,
    tooltip: &str,
    palette: &Palette,
) -> egui::Response {
    compact_icon_button_enabled(ui, icon, tooltip, palette, true)
}

fn compact_icon_button_enabled(
    ui: &mut egui::Ui,
    icon: Icon,
    tooltip: &str,
    palette: &Palette,
    enabled: bool,
) -> egui::Response {
    IconButton::new(icon, palette)
        .size(dim::COMPACT_BUTTON_HEIGHT)
        .icon_size(dim::ICON_SMALL)
        .enabled(enabled)
        .tooltip(tooltip)
        .show(ui)
}

fn field_label(ui: &mut egui::Ui, label: &str, palette: &Palette) {
    ui.label(
        RichText::new(label)
            .size(text::META)
            .color(palette.text_secondary_color()),
    );
}

fn muted_note(ui: &mut egui::Ui, palette: &Palette, note: &str) {
    ui.label(
        RichText::new(note)
            .size(text::META)
            .color(palette.text_muted_color()),
    );
}

fn dialog_body(ui: &mut egui::Ui, palette: &Palette, message: &str) {
    ui.label(
        RichText::new(message)
            .size(text::BODY)
            .color(palette.text_secondary_color()),
    );
}

enum ConnectionRowAction {
    None,
    Connect,
    Edit,
    Delete,
}

fn saved_connection_row(
    ui: &mut egui::Ui,
    connection: &Connection,
    selected: bool,
    dot_color: Color32,
    tooltip: &str,
    palette: &Palette,
) -> ConnectionRowAction {
    let width = ui.available_width();
    let (rect, row_response) =
        ui.allocate_exact_size(Vec2::new(width, dim::TREE_ROW_HEIGHT), Sense::click());
    row_response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &connection.name));
    let hovered = row_response.hovered();
    let pressed = row_response.is_pointer_button_down_on();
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
    if row_response.has_focus() {
        paint_focus_ring(ui.painter(), rect, radius, palette);
    }

    let button_size = dim::COMPACT_BUTTON_HEIGHT;
    let buttons_width = button_size * 2.0 + space::ONE;
    let buttons_left = rect.right() - dim::TREE_ROW_PADDING_H - buttons_width;
    let dot_center = Pos2::new(
        rect.left() + dim::TREE_ROW_PADDING_H + dim::STATUS_DOT_SIZE * 0.5,
        rect.center().y,
    );
    paint_dot(&painter, dot_center, dot_color);
    let text_x = rect.left() + dim::TREE_ROW_PADDING_H + dim::STATUS_DOT_SIZE + space::TWO;
    let clip = Rect::from_min_max(
        Pos2::new(text_x, rect.top()),
        Pos2::new((buttons_left - space::ONE).max(text_x), rect.bottom()),
    );
    let text_painter = ui.painter_at(clip);
    let font = FontId::new(text::BODY, FontFamily::Proportional);
    let galley = text_painter.layout_no_wrap(connection.name.clone(), font, palette.text_color());
    text_painter.galley(
        Pos2::new(text_x, rect.center().y - galley.size().y * 0.5),
        galley,
        palette.text_color(),
    );

    let buttons_rect = Rect::from_min_size(
        Pos2::new(buttons_left, rect.center().y - button_size * 0.5),
        Vec2::new(buttons_width, button_size),
    );
    let mut button_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(buttons_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    button_ui.spacing_mut().item_spacing = Vec2::new(space::ONE, 0.0);
    let edit_clicked = IconButton::new(Icon::Rename, palette)
        .size(button_size)
        .icon_size(dim::ICON_SMALL)
        .tooltip("Edit connection")
        .show(&mut button_ui)
        .clicked();
    let delete_clicked = IconButton::new(Icon::Delete, palette)
        .size(button_size)
        .icon_size(dim::ICON_SMALL)
        .tooltip("Delete connection")
        .show(&mut button_ui)
        .clicked();

    let response = row_response
        .on_hover_text(tooltip)
        .on_hover_cursor(CursorIcon::PointingHand);
    if delete_clicked {
        return ConnectionRowAction::Delete;
    }
    if edit_clicked {
        return ConnectionRowAction::Edit;
    }
    if response.clicked() {
        response.request_focus();
        ConnectionRowAction::Connect
    } else if response.has_focus()
        && ui.input(|input| input.key_pressed(Key::Enter) || input.key_pressed(Key::Space))
    {
        ConnectionRowAction::Connect
    } else {
        ConnectionRowAction::None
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_target_omits_blank_parts_and_trims() {
        assert_eq!(compose_target("", "example.com", ""), "example.com");
        assert_eq!(
            compose_target("deploy", "example.com", ""),
            "deploy@example.com"
        );
        assert_eq!(
            compose_target("", "example.com", "2222"),
            "example.com:2222"
        );
        assert_eq!(
            compose_target(" deploy ", " example.com ", " 2222 "),
            "deploy@example.com:2222"
        );
    }

    #[test]
    fn decompose_target_splits_user_host_and_port() {
        let full = decompose_target("deploy@example.com:2222");
        assert_eq!(full.user, "deploy");
        assert_eq!(full.host, "example.com");
        assert_eq!(full.port, "2222");

        let alias = decompose_target("myhost");
        assert_eq!(alias.user, "");
        assert_eq!(alias.host, "myhost");
        assert_eq!(alias.port, "");

        let host = decompose_target("example.com:22");
        assert_eq!(host.user, "");
        assert_eq!(host.host, "example.com");
        assert_eq!(host.port, "22");
    }

    #[test]
    fn decompose_target_handles_bracketed_ipv6() {
        let bare = decompose_target("[::1]");
        assert_eq!(bare.host, "[::1]");
        assert_eq!(bare.port, "");

        let ported = decompose_target("[::1]:2222");
        assert_eq!(ported.host, "[::1]");
        assert_eq!(ported.port, "2222");

        let with_user = decompose_target("deploy@[::1]:22");
        assert_eq!(with_user.user, "deploy");
        assert_eq!(with_user.host, "[::1]");
        assert_eq!(with_user.port, "22");
    }

    #[test]
    fn compose_and_decompose_round_trip() {
        for target in [
            "example.com",
            "deploy@example.com",
            "example.com:2222",
            "deploy@example.com:2222",
            "[::1]",
            "[::1]:2222",
            "deploy@[::1]:22",
            "myhost",
        ] {
            let parts = decompose_target(target);
            assert_eq!(
                compose_target(&parts.user, &parts.host, &parts.port),
                target,
                "round trip failed for {target}"
            );
        }
    }

    #[test]
    fn connection_dialog_validation_gates_save() {
        let mut dialog = ConnectionDialogState::create(&AuthDraft::default());
        assert!(connection_dialog_error(&dialog).is_some(), "name required");
        dialog.name = "web-01".into();
        assert!(connection_dialog_error(&dialog).is_some(), "host required");
        dialog.host = "example.com".into();
        assert!(connection_dialog_error(&dialog).is_none());

        dialog.port = "abc".into();
        assert!(connection_dialog_error(&dialog).is_some(), "port numeric");
        dialog.port = "0".into();
        assert!(connection_dialog_error(&dialog).is_some(), "port range");
        dialog.port = "2222".into();
        assert!(connection_dialog_error(&dialog).is_none());

        dialog.mode = AuthMode::PublicKey;
        dialog.cert_path = "id_ecdsa-cert.pub".into();
        assert!(
            connection_dialog_error(&dialog).is_some(),
            "certificate requires a key"
        );
        dialog.key_path = "id_ed25519".into();
        assert!(connection_dialog_error(&dialog).is_none());
    }
}
