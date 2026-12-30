//! Application logic: the message tree, boot, update, subscriptions, and
//! window titles.
//!
//! Every mutation flows through [`update`]. Async work (SSH connections,
//! widget-selector probes, Test Connection) is represented by the iced tasks
//! these functions return; the bridge module owns the tokio side.

use iced::widget::pane_grid::{self, Axis, Direction, DragEvent, ResizeEvent};
use iced::widget::selector;
use iced::{Element, Size, Subscription, Task, keyboard, mouse, window};
use keyboard::key::Named;
use keyboard::{Event as KeyboardEvent, Key, Modifiers};

use rovik_store::{
    AuthMode, Connection, ConnectionAuth, ConnectionDraft, Inventory, OpenOutcome, Store,
};

use crate::bridge::{self, BridgeEvent, PromptAnswer, PromptKind, PromptRequest};
use crate::state::{
    AppState, CellMetrics, ConnectTarget, ConnectionForm, ConnectionPickerState, EnvTag, InputMode,
    JobKind, LauncherMode, LauncherState, Overlay, PaletteAction, PaletteState, ProjectState,
    ProjectWindow, PromptState, SidebarSelection, Startup, TestState, WizardState, WizardStep,
};
use crate::terminal::TermStatus;
use crate::terminal::TerminalSession;
use crate::ui::{self, keys, palette, terminal as terminal_ui, theme, wizard};
use crate::workspace::{PaneContent, PaneId, PaneSlot, WorkspaceTab, layout};

// ───────────────────────────── Messages ─────────────────────────────

/// Everything the application processes.
#[derive(Clone, Debug)]
pub enum Message {
    /// Ignore; produced by fire-and-forget tasks.
    Noop,
    /// Quit the application.
    Quit,
    /// A launcher-window message.
    Launcher(LauncherMessage),
    /// The user asked to close a window.
    WindowCloseRequested(window::Id),
    /// A window changed size.
    WindowResized(window::Id, Size),
    /// A project-window message.
    Project(window::Id, ProjectMessage),
    /// An event from one terminal's bridge stream.
    Bridge(u64, BridgeEvent),
    /// A prompt request from the SSH bridge.
    PromptRequest(PromptRequest),
    /// The terminal cell-metrics probe reported its bounds.
    CellMetricsMeasured(Option<selector::Target>),
    /// A terminal pane's bounds probe reported its bounds.
    TerminalBoundsMeasured(PaneId, Option<selector::Target>),
    /// A keyboard event no widget consumed.
    Keyboard(KeyboardEvent),
}

/// Launcher-window messages.
#[derive(Clone, Debug)]
pub enum LauncherMessage {
    /// Open a project, prompting for its password first when protected.
    OpenProject(u64),
    /// Show the new-project form.
    StartNewProject,
    /// Leave the new-project form.
    CancelNewProject,
    /// The new project's name changed.
    NewProjectNameChanged(String),
    /// Create the new project and open it.
    CreateProject,
    /// Return to the project list.
    BackToProjects,
    /// The password field changed.
    PasswordChanged(String),
    /// The master-password confirmation changed.
    ConfirmChanged(String),
    /// Unlock a password-mode inventory.
    UnlockMaster,
    /// Set a master password on first run.
    SetupMaster,
    /// Unlock a protected project.
    UnlockProject,
    /// Retry resolving the store after a failure.
    StoreRetry,
}

/// Project-window messages.
#[derive(Clone, Debug)]
pub enum ProjectMessage {
    /// Expand or collapse a sidebar section.
    ToggleSection(SidebarSection),
    /// Connect a saved connection by id.
    ConnectSaved(u64),
    /// Connect an `~/.ssh/config` alias.
    ConnectAlias(String),
    /// Edit a saved connection in the wizard.
    EditConnection(u64),
    /// Delete a saved connection.
    DeleteConnection(u64),
    /// Open the wizard for a new connection.
    NewConnection,
    /// Open the command palette.
    OpenPalette,
    /// Move the active tab to a new window.
    MoveTabToWindow,
    /// Switch to a tab.
    TabSelected(usize),
    /// Close a tab.
    TabClose(usize),
    /// Open a new empty tab.
    NewTab,
    /// A pane was clicked; focus it.
    PaneClicked(pane_grid::Pane),
    /// Close a pane from its title bar.
    PaneClose(pane_grid::Pane),
    /// Split a pane along an axis.
    SplitPane { pane: pane_grid::Pane, axis: Axis },
    /// Zoom or unzoom a pane.
    ZoomPane(pane_grid::Pane),
    /// A split divider was dragged.
    PaneResized(ResizeEvent),
    /// A pane drag-and-drop interaction.
    PaneDragged(DragEvent),
    /// Close the pane owning a slot id.
    CloseSlot(PaneId),
    /// Reconnect a failed or closed terminal in a slot.
    TerminalRetry { slot: PaneId },
    /// Open the connection picker for an empty pane.
    OpenPicker(PaneId),
    /// Expand or collapse the jobs drawer.
    DrawerToggled,
    /// Clear the jobs log.
    JobsCleared,
    /// Begin dragging the sidebar resize handle.
    SidebarResizeStarted,
    /// The pointer moved to this window-relative x while dragging the handle.
    SidebarResized(f32),
    /// Finish a sidebar drag and persist the new width.
    SidebarResizeEnded,
    /// A message for the open overlay.
    Overlay(OverlayMessage),
    /// A message for the pending bridge prompt dialog.
    Prompt(PromptMessage),
    /// Close the open overlay.
    CloseOverlay,
}

/// A sidebar section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidebarSection {
    /// Saved connections.
    Connections,
    /// SSH config aliases.
    SshConfig,
    /// Workflows (placeholder).
    Workflows,
}

/// Messages for the open overlay.
#[derive(Clone, Debug)]
pub enum OverlayMessage {
    /// The connection wizard.
    Wizard(WizardMessage),
    /// The command palette.
    Palette(PaletteMessage),
    /// The empty-pane connection picker.
    Picker(PickerMessage),
}

/// Connection-wizard messages.
#[derive(Clone, Debug)]
pub enum WizardMessage {
    /// Pick SSH and show the form.
    ChooseSsh,
    /// The name field changed.
    NameChanged(String),
    /// The target field changed.
    TargetChanged(String),
    /// The authentication mode changed.
    AuthModeChanged(AuthMode),
    /// The private key path changed.
    KeyPathChanged(String),
    /// The certificate path changed.
    CertPathChanged(String),
    /// The environment tag changed; `None` clears it.
    EnvChanged(Option<EnvTag>),
    /// The session-only password changed.
    PasswordChanged(String),
    /// An SSH config alias chip was clicked.
    AliasPicked(String),
    /// Run Test Connection.
    TestConnection,
    /// The Test Connection result arrived.
    TestDone(Result<u128, String>),
    /// Save without connecting.
    Save,
    /// Save and connect.
    SaveAndConnect,
    /// Close the wizard without saving.
    Cancel,
}

/// Command-palette messages.
#[derive(Clone, Debug)]
pub enum PaletteMessage {
    /// The query text changed.
    QueryChanged(String),
    /// Move the selection by a delta.
    Move(i32),
    /// Activate the action at an index.
    Activate(usize),
}

/// Bridge-prompt dialog messages.
#[derive(Clone, Debug)]
pub enum PromptMessage {
    /// One keyboard-interactive input changed.
    InputChanged(usize, String),
    /// Submit the current answer.
    Submit,
    /// Trust an unknown host key.
    AcceptHostKey,
    /// Reject an unknown host key.
    RejectHostKey,
    /// Cancel the prompt; the connection attempt fails.
    Cancel,
}

/// Empty-pane connection-picker messages.
#[derive(Clone, Debug)]
pub enum PickerMessage {
    /// The filter text changed.
    FilterChanged(String),
    /// Move the selection by a delta.
    Move(i32),
    /// Activate the entry at an index.
    Activate(usize),
}

// ────────────────────────────── Boot ────────────────────────────────

/// Boot: resolve the store and open the first window.
pub fn boot() -> (AppState, Task<Message>) {
    let mut state = AppState::new();
    let Some(inventory_path) = Store::default_path() else {
        state.startup = Startup::Error(String::from("No platform data directory is available."));
        state.launcher = Some(LauncherState::projects());
        let task = open_launcher_window(&mut state);
        return (state, task);
    };
    state.workspace_path = inventory_path
        .parent()
        .map(|parent| parent.join("workspace.json"));
    let store = Store::new(inventory_path);
    state.store_handle = Some(store.clone());
    let task = resolve_store(&mut state, store);
    (state, task)
}

/// Act on a [`Store::open`] outcome; shared by boot and Retry.
fn resolve_store(state: &mut AppState, store: Store) -> Task<Message> {
    match store.open() {
        OpenOutcome::Unlocked(unlocked) => {
            state.store = Some(unlocked);
            state.startup = Startup::Ready;
            state.store_handle = None;
            match last_opened_project(state) {
                Some(project_id) => open_project(state, project_id),
                None => open_launcher_window(state),
            }
        }
        OpenOutcome::NeedsPassword => {
            state.startup = Startup::NeedsMasterPassword;
            state.launcher = Some(LauncherState::projects());
            open_launcher_window(state)
        }
        OpenOutcome::NeedsSetup { pending } => {
            state.pending_inventory = pending;
            state.startup = Startup::NeedsSetup {
                legacy: state.pending_inventory.is_some(),
            };
            state.launcher = Some(LauncherState::projects());
            open_launcher_window(state)
        }
        OpenOutcome::KeychainUnavailable(message) => {
            state.startup = Startup::KeychainUnavailable(message);
            state.launcher = Some(LauncherState::projects());
            open_launcher_window(state)
        }
        OpenOutcome::Error(message) => {
            state.startup = Startup::Error(message);
            state.launcher = Some(LauncherState::projects());
            open_launcher_window(state)
        }
    }
}

/// The project to auto-open on startup, when enabled and still existing.
fn last_opened_project(state: &AppState) -> Option<u64> {
    let store = state.store.as_ref()?;
    if !store.inventory.open_last_project_on_startup() {
        return None;
    }
    store
        .inventory
        .last_opened_project_id()
        .filter(|id| state.projects().iter().any(|project| project.id == *id))
}

fn open_launcher_window(state: &mut AppState) -> Task<Message> {
    let settings = window::Settings {
        size: Size::new(560.0, 640.0),
        min_size: Some(Size::new(480.0, 520.0)),
        resizable: false,
        ..window::Settings::default()
    };
    let (id, task) = window::open(settings);
    state.launcher_window = Some(id);
    if state.launcher.is_none() {
        state.launcher = Some(LauncherState::projects());
    }
    task.map(|_| Message::Noop)
}

/// Open a project window. `tabs` replaces the restored layout (used when
/// moving a tab to a new window); `None` restores the saved layout.
fn open_project_window(
    state: &mut AppState,
    project_id: u64,
    tabs: Option<Vec<WorkspaceTab>>,
) -> Task<Message> {
    let Some(project) = state
        .projects()
        .iter()
        .find(|project| project.id == project_id)
        .cloned()
    else {
        return Task::none();
    };
    let saved_window = if tabs.is_none() {
        state
            .workspace_path
            .as_ref()
            .and_then(|path| layout::load(path))
            .and_then(|workspace| {
                workspace
                    .windows
                    .into_iter()
                    .find(|window| window.project_id == project_id)
            })
    } else {
        None
    };

    let settings = window::Settings {
        size: Size::new(1280.0, 800.0),
        min_size: Some(Size::new(900.0, 560.0)),
        ..window::Settings::default()
    };
    let (id, task) = window::open(settings);
    let mut project_state = ProjectState::new(&project, saved_window);
    project_state.ssh_aliases = bridge::ssh_aliases();
    if let Some(tabs) = tabs {
        project_state.tabs = tabs;
        project_state.active_tab = 0;
    }
    state.windows.push(ProjectWindow {
        id,
        state: project_state,
    });
    state.focused_window = Some(id);
    if let Some(window) = state.windows.last_mut() {
        window
            .state
            .push_job(format!("Opened project {}", project.name), JobKind::Info);
    }
    state.save_workspace();
    task.map(|_| Message::Noop)
}

/// Open a project and close the launcher window.
fn open_project(state: &mut AppState, project_id: u64) -> Task<Message> {
    let task = open_project_window(state, project_id, None);
    match state.launcher_window.take() {
        Some(launcher_id) => {
            state.launcher = None;
            Task::batch(vec![
                task,
                window::close::<Message>(launcher_id).map(|_| Message::Noop),
            ])
        }
        None => task,
    }
}

// ───────────────────────────── Update ───────────────────────────────

/// Process one message.
pub fn update(state: &mut AppState, message: Message) -> Task<Message> {
    match message {
        Message::Noop => Task::none(),
        Message::Quit => quit(state),
        Message::Launcher(message) => update_launcher(state, message),
        Message::WindowCloseRequested(id) => on_close_requested(state, id),
        Message::WindowResized(id, _size) => request_terminal_sizes(state, id),
        Message::Project(id, message) => update_project(state, id, message),
        Message::Bridge(key, event) => on_bridge_event(state, key, event),
        Message::PromptRequest(request) => on_prompt_request(state, request),
        Message::CellMetricsMeasured(target) => on_cell_metrics(state, target),
        Message::TerminalBoundsMeasured(slot, target) => on_terminal_bounds(state, slot, target),
        Message::Keyboard(event) => on_keyboard(state, event),
    }
}

fn quit(state: &mut AppState) -> Task<Message> {
    bridge::cancel_all_prompts();
    state.save_workspace();
    iced::exit()
}

fn on_close_requested(state: &mut AppState, id: window::Id) -> Task<Message> {
    if state.launcher_window == Some(id) {
        return quit(state);
    }
    let Some(index) = state.windows.iter().position(|window| window.id == id) else {
        return Task::none();
    };
    {
        let window = &mut state.windows[index];
        for prompt in &window.state.prompts {
            bridge::answer_prompt(prompt.request.id, PromptAnswer::Cancel);
        }
        window.state.prompts.clear();
        for (_, _, session) in window.state.terminals() {
            session.close();
        }
    }
    state.windows.remove(index);
    if state.focused_window == Some(id) {
        state.focused_window = state.windows.first().map(|window| window.id);
    }
    state.save_workspace();
    if state.windows.is_empty() && state.launcher_window.is_none() {
        return quit(state);
    }
    window::close::<Message>(id).map(|_| Message::Noop)
}

fn update_launcher(state: &mut AppState, message: LauncherMessage) -> Task<Message> {
    match message {
        LauncherMessage::OpenProject(id) => {
            let protected = state
                .projects()
                .iter()
                .find(|project| project.id == id)
                .is_some_and(|project| project.password_hash.is_some());
            if protected {
                if let Some(launcher) = state.launcher_mut() {
                    launcher.mode = LauncherMode::ProjectPassword { project_id: id };
                    launcher.password.clear();
                    launcher.error = None;
                }
                Task::none()
            } else {
                open_project(state, id)
            }
        }
        LauncherMessage::UnlockProject => {
            let project_id = match state.launcher.as_ref().map(|launcher| &launcher.mode) {
                Some(LauncherMode::ProjectPassword { project_id }) => *project_id,
                _ => return Task::none(),
            };
            let password = state
                .launcher
                .as_ref()
                .map(|launcher| launcher.password.clone())
                .unwrap_or_default();
            match state
                .inventory_mut()
                .map(|inventory| inventory.verify_project_password(project_id, &password))
            {
                Some(Ok(true)) => open_project(state, project_id),
                Some(Ok(false)) => {
                    set_launcher_error(state, "Wrong password.");
                    Task::none()
                }
                Some(Err(error)) => {
                    set_launcher_error(state, error.to_string());
                    Task::none()
                }
                None => {
                    set_launcher_error(state, "The store is locked.");
                    Task::none()
                }
            }
        }
        LauncherMessage::StartNewProject => {
            if let Some(launcher) = state.launcher_mut() {
                launcher.mode = LauncherMode::NewProject;
                launcher.new_project_name.clear();
                launcher.error = None;
            }
            Task::none()
        }
        LauncherMessage::CancelNewProject => {
            if let Some(launcher) = state.launcher_mut() {
                launcher.mode = LauncherMode::Projects;
                launcher.error = None;
            }
            Task::none()
        }
        LauncherMessage::NewProjectNameChanged(value) => {
            if let Some(launcher) = state.launcher_mut() {
                launcher.new_project_name = value;
            }
            Task::none()
        }
        LauncherMessage::CreateProject => {
            let name = state
                .launcher
                .as_ref()
                .map(|launcher| launcher.new_project_name.trim().to_owned())
                .unwrap_or_default();
            if name.is_empty() {
                set_launcher_error(state, "Project name is required.");
                return Task::none();
            }
            match state
                .inventory_mut()
                .map(|inventory| inventory.create_project_with_password(&name, None))
            {
                Some(Ok(project)) => match persist(state) {
                    Ok(()) => open_project(state, project.id),
                    Err(error) => {
                        set_launcher_error(state, error);
                        Task::none()
                    }
                },
                Some(Err(error)) => {
                    set_launcher_error(state, error.to_string());
                    Task::none()
                }
                None => {
                    set_launcher_error(state, "The store is locked.");
                    Task::none()
                }
            }
        }
        LauncherMessage::BackToProjects => {
            if let Some(launcher) = state.launcher_mut() {
                launcher.mode = LauncherMode::Projects;
                launcher.password.clear();
                launcher.confirm.clear();
                launcher.error = None;
            }
            Task::none()
        }
        LauncherMessage::PasswordChanged(value) => {
            if let Some(launcher) = state.launcher_mut() {
                launcher.password = value;
            }
            Task::none()
        }
        LauncherMessage::ConfirmChanged(value) => {
            if let Some(launcher) = state.launcher_mut() {
                launcher.confirm = value;
            }
            Task::none()
        }
        LauncherMessage::UnlockMaster | LauncherMessage::SetupMaster => {
            let setup = matches!(message, LauncherMessage::SetupMaster);
            let (password, confirm) = state
                .launcher
                .as_ref()
                .map(|launcher| (launcher.password.clone(), launcher.confirm.clone()))
                .unwrap_or_default();
            if password.is_empty() {
                set_launcher_error(state, "Password is required.");
                return Task::none();
            }
            if setup && password != confirm {
                set_launcher_error(state, "Passwords do not match.");
                return Task::none();
            }
            let Some(handle) = state.store_handle.clone() else {
                set_launcher_error(state, "No store handle.");
                return Task::none();
            };
            let unlocked = if setup {
                let inventory = state
                    .pending_inventory
                    .take()
                    .unwrap_or_else(Inventory::with_default_project);
                handle.create_with_password(&inventory, &password)
            } else {
                handle.unlock_with_password(&password)
            };
            match unlocked {
                Ok(unlocked) => {
                    state.store = Some(unlocked);
                    state.startup = Startup::Ready;
                    state.store_handle = None;
                    match last_opened_project(state) {
                        Some(project_id) => open_project(state, project_id),
                        None => {
                            if let Some(launcher) = state.launcher_mut() {
                                launcher.mode = LauncherMode::Projects;
                                launcher.password.clear();
                                launcher.confirm.clear();
                                launcher.error = None;
                            }
                            Task::none()
                        }
                    }
                }
                Err(error) => {
                    set_launcher_error(state, error.to_string());
                    Task::none()
                }
            }
        }
        LauncherMessage::StoreRetry => {
            let Some(handle) = state.store_handle.clone() else {
                state.startup = Startup::Error(String::from("No store handle."));
                return Task::none();
            };
            if let Some(launcher) = state.launcher_mut() {
                launcher.error = None;
                launcher.password.clear();
                launcher.confirm.clear();
            }
            resolve_store(state, handle)
        }
    }
}

fn set_launcher_error(state: &mut AppState, error: impl Into<String>) {
    if let Some(launcher) = state.launcher_mut() {
        launcher.error = Some(error.into());
    }
}

fn update_project(
    state: &mut AppState,
    window_id: window::Id,
    message: ProjectMessage,
) -> Task<Message> {
    let Some(window_index) = state
        .windows
        .iter()
        .position(|window| window.id == window_id)
    else {
        return Task::none();
    };
    state.focused_window = Some(window_id);

    match message {
        ProjectMessage::ToggleSection(section) => {
            let sections = &mut state.windows[window_index].state.sections;
            match section {
                SidebarSection::Connections => sections.connections = !sections.connections,
                SidebarSection::SshConfig => sections.ssh_config = !sections.ssh_config,
                SidebarSection::Workflows => sections.workflows = !sections.workflows,
            }
            Task::none()
        }
        ProjectMessage::ConnectSaved(id) => {
            connect(state, window_index, ConnectTarget::Saved(id), None)
        }
        ProjectMessage::ConnectAlias(alias) => {
            connect(state, window_index, ConnectTarget::Alias(alias), None)
        }
        ProjectMessage::EditConnection(id) => {
            let connection = state
                .store
                .as_ref()
                .and_then(|store| store.inventory.connection(id))
                .cloned();
            let Some(connection) = connection else {
                push_job(
                    state,
                    window_index,
                    format!("Connection {id} no longer exists."),
                    JobKind::Error,
                );
                return Task::none();
            };
            let p = &mut state.windows[window_index].state;
            let form = ConnectionForm {
                name: connection.name.clone(),
                target: connection.target.clone(),
                auth_mode: connection.auth.mode,
                key_path: connection.auth.key_path.clone().unwrap_or_default(),
                cert_path: connection
                    .auth
                    .openssh_cert_path
                    .clone()
                    .unwrap_or_default(),
                env: p.tags.get(&id).copied(),
                password: String::new(),
                test: TestState::Idle,
            };
            p.overlay = Some(Overlay::Wizard(WizardState {
                step: WizardStep::Form,
                editing: Some(id),
                form,
                error: None,
            }));
            p.input_mode = InputMode::Ui;
            Task::none()
        }
        ProjectMessage::DeleteConnection(id) => {
            let deleted = state
                .inventory_mut()
                .map(|inventory| inventory.delete_connection(id).is_ok());
            match deleted {
                Some(true) => {
                    if let Err(error) = persist(state) {
                        push_job(
                            state,
                            window_index,
                            format!("Could not save inventory: {error}"),
                            JobKind::Error,
                        );
                    }
                    let p = &mut state.windows[window_index].state;
                    p.tags.remove(&id);
                    if p.selection == SidebarSelection::Connection(id) {
                        p.selection = SidebarSelection::None;
                    }
                    p.push_job(format!("Deleted connection {id}"), JobKind::Info);
                    state.save_workspace();
                }
                _ => push_job(
                    state,
                    window_index,
                    String::from("Connection not found."),
                    JobKind::Error,
                ),
            }
            Task::none()
        }
        ProjectMessage::NewConnection => {
            let p = &mut state.windows[window_index].state;
            p.overlay = Some(Overlay::Wizard(WizardState {
                step: WizardStep::Type,
                editing: None,
                form: ConnectionForm::default(),
                error: None,
            }));
            p.input_mode = InputMode::Ui;
            Task::none()
        }
        ProjectMessage::OpenPalette => {
            let p = &mut state.windows[window_index].state;
            if p.overlay.is_none() {
                p.overlay = Some(Overlay::Palette(PaletteState::default()));
                p.input_mode = InputMode::Ui;
            }
            Task::none()
        }
        ProjectMessage::MoveTabToWindow => move_tab_to_new_window(state, window_index),
        ProjectMessage::TabSelected(index) => {
            let p = &mut state.windows[window_index].state;
            if index < p.tabs.len() {
                p.active_tab = index;
                restore_input_mode(p);
            }
            request_terminal_sizes(state, window_id)
        }
        ProjectMessage::TabClose(index) => close_tab(state, window_index, index),
        ProjectMessage::NewTab => add_tab(state, window_index),
        ProjectMessage::PaneClicked(pane) => {
            let p = &mut state.windows[window_index].state;
            if let Some(tab) = p.tab_mut() {
                tab.focused = Some(pane);
            }
            restore_input_mode(p);
            Task::none()
        }
        ProjectMessage::PaneClose(pane) => close_pane(state, window_index, pane),
        ProjectMessage::SplitPane { pane, axis } => split_pane(state, window_index, pane, axis),
        ProjectMessage::ZoomPane(pane) => {
            let p = &mut state.windows[window_index].state;
            if let Some(tab) = p.tab_mut() {
                tab.focused = Some(pane);
                tab.toggle_zoom();
            }
            state.save_workspace();
            request_terminal_sizes(state, window_id)
        }
        ProjectMessage::PaneResized(event) => {
            let p = &mut state.windows[window_index].state;
            if let Some(tab) = p.tab_mut() {
                tab.set_split_ratio(event.split, event.ratio);
            }
            request_terminal_sizes(state, window_id)
        }
        ProjectMessage::PaneDragged(event) => match event {
            DragEvent::Picked { pane } => {
                let p = &mut state.windows[window_index].state;
                if let Some(tab) = p.tab_mut() {
                    tab.focused = Some(pane);
                }
                Task::none()
            }
            DragEvent::Dropped { pane, target } => {
                {
                    let p = &mut state.windows[window_index].state;
                    if let Some(tab) = p.tab_mut() {
                        tab.panes.drop(pane, target);
                        tab.focused = Some(pane);
                    }
                }
                state.save_workspace();
                request_terminal_sizes(state, window_id)
            }
            DragEvent::Canceled { .. } => Task::none(),
        },
        ProjectMessage::CloseSlot(slot) => close_slot(state, window_index, slot),
        ProjectMessage::TerminalRetry { slot } => retry_terminal(state, window_index, slot),
        ProjectMessage::OpenPicker(slot) => {
            let p = &mut state.windows[window_index].state;
            p.picker_slot = Some(slot);
            p.overlay = Some(Overlay::Picker(ConnectionPickerState::default()));
            p.input_mode = InputMode::Ui;
            Task::none()
        }
        ProjectMessage::DrawerToggled => {
            let p = &mut state.windows[window_index].state;
            p.drawer_open = !p.drawer_open;
            state.save_workspace();
            request_terminal_sizes(state, window_id)
        }
        ProjectMessage::JobsCleared => {
            state.windows[window_index].state.jobs.clear();
            Task::none()
        }
        ProjectMessage::SidebarResizeStarted => {
            state.windows[window_index].state.sidebar_resizing = true;
            Task::none()
        }
        ProjectMessage::SidebarResized(x) => {
            let p = &mut state.windows[window_index].state;
            if p.sidebar_resizing {
                p.sidebar_width = theme::sidebar_width_from_pointer(x);
            }
            Task::none()
        }
        ProjectMessage::SidebarResizeEnded => {
            let p = &mut state.windows[window_index].state;
            if !p.sidebar_resizing {
                return Task::none();
            }
            p.sidebar_resizing = false;
            state.save_workspace();
            request_terminal_sizes(state, window_id)
        }
        ProjectMessage::Overlay(message) => update_overlay(state, window_index, message),
        ProjectMessage::Prompt(message) => update_prompt(state, window_index, message),
        ProjectMessage::CloseOverlay => {
            let p = &mut state.windows[window_index].state;
            p.overlay = None;
            restore_input_mode(p);
            Task::none()
        }
    }
}

fn update_overlay(
    state: &mut AppState,
    window_index: usize,
    message: OverlayMessage,
) -> Task<Message> {
    match message {
        OverlayMessage::Wizard(message) => update_wizard(state, window_index, message),
        OverlayMessage::Palette(message) => update_palette(state, window_index, message),
        OverlayMessage::Picker(message) => update_picker(state, window_index, message),
    }
}

fn update_wizard(
    state: &mut AppState,
    window_index: usize,
    message: WizardMessage,
) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    match message {
        WizardMessage::ChooseSsh => {
            if let Some(Overlay::Wizard(wizard_state)) =
                &mut state.windows[window_index].state.overlay
            {
                wizard_state.step = WizardStep::Form;
                wizard_state.error = None;
            }
            Task::none()
        }
        WizardMessage::NameChanged(value) => {
            wizard_field(state, window_index, move |form| form.name = value);
            Task::none()
        }
        WizardMessage::TargetChanged(value) => {
            wizard_field(state, window_index, move |form| {
                form.target = value.clone();
                form.test = TestState::Idle;
            });
            Task::none()
        }
        WizardMessage::AuthModeChanged(mode) => {
            wizard_field(state, window_index, move |form| {
                form.auth_mode = mode;
                form.test = TestState::Idle;
            });
            Task::none()
        }
        WizardMessage::KeyPathChanged(value) => {
            wizard_field(state, window_index, move |form| form.key_path = value);
            Task::none()
        }
        WizardMessage::CertPathChanged(value) => {
            wizard_field(state, window_index, move |form| form.cert_path = value);
            Task::none()
        }
        WizardMessage::EnvChanged(tag) => {
            wizard_field(state, window_index, move |form| form.env = tag);
            Task::none()
        }
        WizardMessage::PasswordChanged(value) => {
            wizard_field(state, window_index, move |form| form.password = value);
            Task::none()
        }
        WizardMessage::AliasPicked(alias) => {
            wizard_field(state, window_index, move |form| {
                form.target = alias.clone();
                form.test = TestState::Idle;
            });
            Task::none()
        }
        WizardMessage::TestConnection => {
            {
                let p = &mut state.windows[window_index].state;
                let Some(Overlay::Wizard(wizard_state)) = &mut p.overlay else {
                    return Task::none();
                };
                if wizard_state.form.target.trim().is_empty() {
                    wizard_state.error = Some(String::from("Target is required."));
                    return Task::none();
                }
                wizard_state.error = None;
                wizard_state.form.test = TestState::Testing;
            }
            let p = &state.windows[window_index].state;
            let Some(Overlay::Wizard(wizard_state)) = &p.overlay else {
                return Task::none();
            };
            let connection = wizard::form_connection(p, &wizard_state.form);
            let password = (!wizard_state.form.password.is_empty())
                .then(|| wizard_state.form.password.clone());
            let options = bridge::ssh_options(&connection, password, window_id);
            Task::perform(bridge::test_connection(options), move |result| {
                Message::Project(
                    window_id,
                    ProjectMessage::Overlay(OverlayMessage::Wizard(WizardMessage::TestDone(
                        result,
                    ))),
                )
            })
        }
        WizardMessage::TestDone(result) => {
            if let Some(Overlay::Wizard(wizard_state)) =
                &mut state.windows[window_index].state.overlay
            {
                wizard_state.form.test = match result {
                    Ok(millis) => TestState::Ok(millis),
                    Err(message) => TestState::Failed(message),
                };
            }
            Task::none()
        }
        WizardMessage::Save | WizardMessage::SaveAndConnect => {
            let connect_after = matches!(message, WizardMessage::SaveAndConnect);
            let saved_id = {
                let p = &mut state.windows[window_index].state;
                let Some(Overlay::Wizard(wizard_state)) = &mut p.overlay else {
                    return Task::none();
                };
                let name = wizard_state.form.name.trim().to_owned();
                let target = wizard_state.form.target.trim().to_owned();
                if name.is_empty() || target.is_empty() {
                    wizard_state.error = Some(String::from("Name and target are required."));
                    return Task::none();
                }
                let draft = ConnectionDraft {
                    name,
                    target,
                    auth: ConnectionAuth {
                        mode: wizard_state.form.auth_mode,
                        key_path: trimmed(&wizard_state.form.key_path),
                        openssh_cert_path: trimmed(&wizard_state.form.cert_path),
                    },
                };
                let env = wizard_state.form.env;
                let editing = wizard_state.editing;
                let project_id = p.project_id;
                let result = match editing {
                    Some(id) => state
                        .store
                        .as_mut()
                        .map(|store| store.inventory.update_connection(id, draft)),
                    None => state
                        .store
                        .as_mut()
                        .map(|store| store.inventory.create_connection(project_id, draft)),
                };
                match result {
                    Some(Ok(connection)) => {
                        match env {
                            Some(tag) => {
                                p.tags.insert(connection.id, tag);
                            }
                            None => {
                                p.tags.remove(&connection.id);
                            }
                        }
                        Some(connection.id)
                    }
                    Some(Err(error)) => {
                        wizard_state.error = Some(error.to_string());
                        return Task::none();
                    }
                    None => {
                        wizard_state.error = Some(String::from("The store is locked."));
                        return Task::none();
                    }
                }
            };
            let Some(saved_id) = saved_id else {
                return Task::none();
            };
            if let Err(error) = persist(state) {
                push_job(
                    state,
                    window_index,
                    format!("Could not save inventory: {error}"),
                    JobKind::Error,
                );
                return Task::none();
            }
            {
                let p = &mut state.windows[window_index].state;
                p.overlay = None;
                restore_input_mode(p);
                p.push_job(format!("Saved connection {saved_id}"), JobKind::Success);
            }
            state.save_workspace();
            if connect_after {
                connect(state, window_index, ConnectTarget::Saved(saved_id), None)
            } else {
                Task::none()
            }
        }
        WizardMessage::Cancel => {
            let p = &mut state.windows[window_index].state;
            p.overlay = None;
            restore_input_mode(p);
            Task::none()
        }
    }
}

/// Apply a mutation to the open wizard's form.
fn wizard_field(
    state: &mut AppState,
    window_index: usize,
    mutate: impl FnOnce(&mut ConnectionForm),
) {
    if let Some(Overlay::Wizard(wizard_state)) = &mut state.windows[window_index].state.overlay {
        mutate(&mut wizard_state.form);
    }
}

fn update_palette(
    state: &mut AppState,
    window_index: usize,
    message: PaletteMessage,
) -> Task<Message> {
    match message {
        PaletteMessage::QueryChanged(query) => {
            if let Some(Overlay::Palette(palette_state)) =
                &mut state.windows[window_index].state.overlay
            {
                palette_state.query = query;
                palette_state.selected = 0;
            }
            Task::none()
        }
        PaletteMessage::Move(delta) => {
            let len = {
                let p = &state.windows[window_index].state;
                match &p.overlay {
                    Some(Overlay::Palette(palette_state)) => {
                        palette::action_list(state, p, &palette_state.query).len()
                    }
                    _ => return Task::none(),
                }
            };
            if let Some(Overlay::Palette(palette_state)) =
                &mut state.windows[window_index].state.overlay
            {
                let limit = len.saturating_sub(1) as i64;
                let next = palette_state.selected as i64 + i64::from(delta);
                palette_state.selected = next.clamp(0, limit) as usize;
            }
            Task::none()
        }
        PaletteMessage::Activate(index) => {
            let action = {
                let p = &state.windows[window_index].state;
                let Some(Overlay::Palette(palette_state)) = &p.overlay else {
                    return Task::none();
                };
                let actions = palette::action_list(state, p, &palette_state.query);
                actions.get(index).map(|(_, action)| action.clone())
            };
            let Some(action) = action else {
                return Task::none();
            };
            {
                let p = &mut state.windows[window_index].state;
                p.overlay = None;
                restore_input_mode(p);
            }
            run_palette_action(state, window_index, action)
        }
    }
}

fn run_palette_action(
    state: &mut AppState,
    window_index: usize,
    action: PaletteAction,
) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    match action {
        PaletteAction::NewConnection => {
            update_project(state, window_id, ProjectMessage::NewConnection)
        }
        PaletteAction::NewTab => add_tab(state, window_index),
        PaletteAction::CloseTab => {
            let index = state.windows[window_index].state.active_tab;
            close_tab(state, window_index, index)
        }
        PaletteAction::SplitRight => split_focused(state, window_index, Axis::Vertical),
        PaletteAction::SplitBottom => split_focused(state, window_index, Axis::Horizontal),
        PaletteAction::Zoom => {
            let Some(pane) = focused_pane(state, window_index) else {
                return Task::none();
            };
            update_project(state, window_id, ProjectMessage::ZoomPane(pane))
        }
        PaletteAction::ClosePane => {
            let Some(pane) = focused_pane(state, window_index) else {
                return Task::none();
            };
            close_pane(state, window_index, pane)
        }
        PaletteAction::ToggleDrawer => {
            update_project(state, window_id, ProjectMessage::DrawerToggled)
        }
        PaletteAction::MoveTabToWindow => move_tab_to_new_window(state, window_index),
        PaletteAction::Connect(target) => connect(state, window_index, target, None),
    }
}

fn update_picker(
    state: &mut AppState,
    window_index: usize,
    message: PickerMessage,
) -> Task<Message> {
    match message {
        PickerMessage::FilterChanged(filter) => {
            if let Some(Overlay::Picker(picker)) = &mut state.windows[window_index].state.overlay {
                picker.filter = filter;
                picker.selected = 0;
            }
            Task::none()
        }
        PickerMessage::Move(delta) => {
            let len = {
                let p = &state.windows[window_index].state;
                match &p.overlay {
                    Some(Overlay::Picker(picker)) => picker_entries(state, p, &picker.filter).len(),
                    _ => return Task::none(),
                }
            };
            if let Some(Overlay::Picker(picker)) = &mut state.windows[window_index].state.overlay {
                let limit = len.saturating_sub(1) as i64;
                let next = picker.selected as i64 + i64::from(delta);
                picker.selected = next.clamp(0, limit) as usize;
            }
            Task::none()
        }
        PickerMessage::Activate(index) => {
            let target = {
                let p = &state.windows[window_index].state;
                let Some(Overlay::Picker(picker)) = &p.overlay else {
                    return Task::none();
                };
                picker_entries(state, p, &picker.filter)
                    .get(index)
                    .map(|(_, _, target)| target.clone())
            };
            let Some(target) = target else {
                return Task::none();
            };
            let slot = state.windows[window_index].state.picker_slot.take();
            {
                let p = &mut state.windows[window_index].state;
                p.overlay = None;
                restore_input_mode(p);
            }
            connect(state, window_index, target, slot)
        }
    }
}

/// Connections and aliases matching a filter, for the empty-pane picker.
pub fn picker_entries(
    state: &AppState,
    p: &ProjectState,
    filter: &str,
) -> Vec<(String, String, ConnectTarget)> {
    let mut entries: Vec<(String, String, ConnectTarget)> = Vec::new();
    if let Some(store) = &state.store {
        for connection in store.inventory.connections_for(p.project_id) {
            entries.push((
                connection.name.clone(),
                connection.target.clone(),
                ConnectTarget::Saved(connection.id),
            ));
        }
    }
    for alias in &p.ssh_aliases {
        entries.push((
            alias.clone(),
            String::from("~/.ssh/config"),
            ConnectTarget::Alias(alias.clone()),
        ));
    }
    let filter = filter.trim().to_lowercase();
    if filter.is_empty() {
        return entries;
    }
    entries
        .into_iter()
        .filter(|(label, sub, _)| {
            label.to_lowercase().contains(&filter) || sub.to_lowercase().contains(&filter)
        })
        .collect()
}

// ────────────────────── Connection lifecycle ────────────────────────

/// Connect a target into the hinted slot, the focused empty pane, or a new
/// tab.
fn connect(
    state: &mut AppState,
    window_index: usize,
    target: ConnectTarget,
    slot_hint: Option<PaneId>,
) -> Task<Message> {
    let window_id = state.windows[window_index].id;

    let (saved, options, display) = match &target {
        ConnectTarget::Saved(id) => {
            let Some(connection) = state
                .store
                .as_ref()
                .and_then(|store| store.inventory.connection(*id))
                .cloned()
            else {
                push_job(
                    state,
                    window_index,
                    format!("Connection {id} no longer exists."),
                    JobKind::Error,
                );
                return Task::none();
            };
            let options = bridge::ssh_options(&connection, None, window_id);
            let display = connection.target.clone();
            (Some(connection), options, display)
        }
        ConnectTarget::Alias(alias) => {
            let connection = Connection {
                id: 0,
                project_id: 0,
                name: alias.clone(),
                target: alias.clone(),
                auth: ConnectionAuth::default(),
            };
            let options = bridge::ssh_options(&connection, None, window_id);
            (Some(connection), options, alias.clone())
        }
    };

    {
        let p = &mut state.windows[window_index].state;
        p.selection = match &target {
            ConnectTarget::Saved(id) => SidebarSelection::Connection(*id),
            ConnectTarget::Alias(alias) => SidebarSelection::Alias(alias.clone()),
        };
        p.push_job(format!("Connecting to {display}..."), JobKind::Info);
    }

    let key = state.next_bridge_key();
    bridge::register_options(key, options);

    {
        let p = &mut state.windows[window_index].state;
        let mut placed = slot_hint
            .map(|slot| set_session_in_slot(p, slot, key, &display, saved.clone()))
            .unwrap_or(false);

        if !placed
            && let Some(tab) = p.tab_mut()
            && let Some(pane) = tab.focused
            && tab.slot(pane).is_some_and(PaneSlot::is_empty)
            && let Some(slot) = tab.slot_mut(pane)
        {
            slot.content = PaneContent::SshTerminal(Box::new(TerminalSession::new(
                key,
                display.clone(),
                80,
                24,
                saved.clone(),
            )));
            placed = true;
        }

        if !placed {
            let slot = p.alloc_slot();
            let title = next_tab_title(p);
            p.tabs.push(WorkspaceTab::new(title, slot));
            let last = p.tabs.len() - 1;
            if let Some(tab) = p.tabs.get_mut(last)
                && let Some(pane) = tab.focused
                && let Some(slot) = tab.slot_mut(pane)
            {
                slot.content = PaneContent::SshTerminal(Box::new(TerminalSession::new(
                    key, display, 80, 24, saved,
                )));
            }
            p.active_tab = last;
        }

        p.input_mode = InputMode::Terminal;
    }

    state.save_workspace();
    request_terminal_sizes(state, window_id)
}

/// Replace the content of the pane owning `slot` with a fresh terminal.
fn set_session_in_slot(
    p: &mut ProjectState,
    slot: PaneId,
    key: u64,
    display: &str,
    saved: Option<Connection>,
) -> bool {
    for tab in &mut p.tabs {
        for (_, pane_slot) in tab.slots_mut() {
            if pane_slot.id == slot {
                pane_slot.content = PaneContent::SshTerminal(Box::new(TerminalSession::new(
                    key, display, 80, 24, saved,
                )));
                return true;
            }
        }
    }
    false
}

fn retry_terminal(state: &mut AppState, window_index: usize, slot: PaneId) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    let saved = find_session(state, window_index, slot).and_then(|session| session.saved.clone());
    let Some(saved) = saved else {
        return Task::none();
    };
    let display = saved.target.clone();
    let options = bridge::ssh_options(&saved, None, window_id);
    let key = state.next_bridge_key();
    bridge::register_options(key, options);
    {
        let p = &mut state.windows[window_index].state;
        if !set_session_in_slot(p, slot, key, &display, Some(saved)) {
            return Task::none();
        }
        p.input_mode = InputMode::Terminal;
        p.push_job(format!("Reconnecting to {display}..."), JobKind::Info);
    }
    request_terminal_sizes(state, window_id)
}

fn find_session(state: &AppState, window_index: usize, slot: PaneId) -> Option<&TerminalSession> {
    let p = &state.windows[window_index].state;
    for tab in &p.tabs {
        for (_, pane_slot) in tab.slots() {
            if pane_slot.id == slot {
                return pane_slot.terminal();
            }
        }
    }
    None
}

fn find_terminal_mut(state: &mut AppState, key: u64) -> Option<(usize, &mut TerminalSession)> {
    for (window_index, window) in state.windows.iter_mut().enumerate() {
        for tab in &mut window.state.tabs {
            for (_, pane_slot) in tab.slots_mut() {
                if let PaneContent::SshTerminal(session) = &mut pane_slot.content
                    && session.bridge_key == key
                {
                    return Some((window_index, session));
                }
            }
        }
    }
    None
}

// ───────────────────────── Tab and pane ops ─────────────────────────

fn next_tab_title(p: &ProjectState) -> String {
    format!("Terminal {}", p.tabs.len() + 1)
}

fn restore_input_mode(p: &mut ProjectState) {
    p.input_mode = if p.focused_pane_is_terminal() {
        InputMode::Terminal
    } else {
        InputMode::Ui
    };
}

fn add_tab(state: &mut AppState, window_index: usize) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    {
        let p = &mut state.windows[window_index].state;
        let slot = p.alloc_slot();
        let title = next_tab_title(p);
        p.tabs.push(WorkspaceTab::new(title, slot));
        p.active_tab = p.tabs.len() - 1;
        restore_input_mode(p);
    }
    state.save_workspace();
    request_terminal_sizes(state, window_id)
}

fn close_tab(state: &mut AppState, window_index: usize, index: usize) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    {
        let p = &mut state.windows[window_index].state;
        if index >= p.tabs.len() {
            return Task::none();
        }
        let tab = p.tabs.remove(index);
        for (_, pane_slot) in tab.slots() {
            if let Some(session) = pane_slot.terminal() {
                session.close();
            }
        }
        if p.tabs.is_empty() {
            let slot = p.alloc_slot();
            p.tabs.push(WorkspaceTab::new(next_tab_title(p), slot));
        }
        p.active_tab = p.active_tab.min(p.tabs.len() - 1);
        restore_input_mode(p);
    }
    state.save_workspace();
    request_terminal_sizes(state, window_id)
}

fn split_pane(
    state: &mut AppState,
    window_index: usize,
    pane: pane_grid::Pane,
    axis: Axis,
) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    {
        let p = &mut state.windows[window_index].state;
        let slot = p.alloc_slot();
        let new_pane = p
            .tab_mut()
            .and_then(|tab| tab.split(pane, axis, PaneContent::Empty { target: None }, slot));
        if let Some(new_pane) = new_pane
            && let Some(tab) = p.tab_mut()
        {
            tab.focused = Some(new_pane);
        }
    }
    state.save_workspace();
    request_terminal_sizes(state, window_id)
}

fn close_pane(state: &mut AppState, window_index: usize, pane: pane_grid::Pane) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    let exists = state.windows[window_index]
        .state
        .tab()
        .is_some_and(|tab| tab.slot(pane).is_some());
    if !exists {
        return Task::none();
    }
    {
        let p = &mut state.windows[window_index].state;
        let is_last = p.tab().is_some_and(|tab| tab.pane_count() == 1);
        if is_last {
            // The tab always keeps one pane: replace it with a fresh empty tab.
            let index = p.active_tab;
            let tab = p.tabs.remove(index);
            for (_, pane_slot) in tab.slots() {
                if let Some(session) = pane_slot.terminal() {
                    session.close();
                }
            }
            let slot = p.alloc_slot();
            p.tabs.push(WorkspaceTab::new(next_tab_title(p), slot));
            p.active_tab = p.active_tab.min(p.tabs.len() - 1);
        } else if let Some((slot, sibling)) = p.tab_mut().and_then(|tab| tab.close(pane)) {
            if let Some(session) = slot.terminal() {
                session.close();
            }
            if let Some(tab) = p.tab_mut() {
                tab.focused = sibling;
            }
        }
        restore_input_mode(p);
    }
    state.save_workspace();
    request_terminal_sizes(state, window_id)
}

fn close_slot(state: &mut AppState, window_index: usize, slot: PaneId) -> Task<Message> {
    let found = state.windows[window_index]
        .state
        .tabs
        .iter()
        .enumerate()
        .find_map(|(tab_index, tab)| {
            tab.slots()
                .find(|(_, pane_slot)| pane_slot.id == slot)
                .map(|(pane, _)| (tab_index, pane))
        });
    let Some((tab_index, pane)) = found else {
        return Task::none();
    };
    state.windows[window_index].state.active_tab = tab_index;
    close_pane(state, window_index, pane)
}

fn move_tab_to_new_window(state: &mut AppState, window_index: usize) -> Task<Message> {
    if state.windows[window_index].state.tabs.len() <= 1 {
        return Task::none();
    }
    let project_id = state.windows[window_index].state.project_id;
    let tab = {
        let p = &mut state.windows[window_index].state;
        let index = p.active_tab;
        let tab = p.tabs.remove(index);
        p.active_tab = p.active_tab.min(p.tabs.len() - 1);
        tab
    };
    state.save_workspace();
    open_project_window(state, project_id, Some(vec![tab]))
}

fn focused_pane(state: &AppState, window_index: usize) -> Option<pane_grid::Pane> {
    state.windows[window_index].state.tab()?.focused
}

fn split_focused(state: &mut AppState, window_index: usize, axis: Axis) -> Task<Message> {
    let Some(pane) = focused_pane(state, window_index) else {
        return Task::none();
    };
    split_pane(state, window_index, pane, axis)
}

fn resize_focused(state: &mut AppState, window_index: usize, direction: Direction, delta: f32) {
    let p = &mut state.windows[window_index].state;
    let Some(tab) = p.tab_mut() else {
        return;
    };
    let Some(pane) = tab.focused else {
        return;
    };
    let Some(neighbor) = tab.panes.adjacent(pane, direction) else {
        return;
    };
    tab.resize_between(pane, neighbor, delta);
}

// ─────────────────────────── Bridge events ──────────────────────────

fn on_bridge_event(state: &mut AppState, key: u64, event: BridgeEvent) -> Task<Message> {
    match event {
        BridgeEvent::Ready(command_tx) => {
            if let Some((window_index, session)) = find_terminal_mut(state, key) {
                session.command_tx = Some(command_tx);
                let window_id = state.windows[window_index].id;
                return request_terminal_sizes(state, window_id);
            }
            Task::none()
        }
        BridgeEvent::Opened => {
            if let Some((window_index, session)) = find_terminal_mut(state, key) {
                let target = session.target.clone();
                session.set_status(TermStatus::Connected);
                terminal_ui::rebuild_render(session);
                let window_id = state.windows[window_index].id;
                push_job(
                    state,
                    window_index,
                    format!("Connected to {target}"),
                    JobKind::Success,
                );
                return request_terminal_sizes(state, window_id);
            }
            Task::none()
        }
        BridgeEvent::Output(bytes) => {
            if let Some((_, session)) = find_terminal_mut(state, key) {
                session.feed(&bytes);
                terminal_ui::rebuild_render(session);
            }
            Task::none()
        }
        BridgeEvent::ErrorOutput(bytes) => {
            if let Some((_, session)) = find_terminal_mut(state, key) {
                session.feed(&bytes);
                terminal_ui::rebuild_render(session);
            }
            Task::none()
        }
        BridgeEvent::Closed => {
            if let Some((window_index, session)) = find_terminal_mut(state, key) {
                session.command_tx = None;
                session.set_status(TermStatus::Closed);
                terminal_ui::rebuild_render(session);
                push_job(state, window_index, "Session closed", JobKind::Info);
            }
            Task::none()
        }
        BridgeEvent::Failed(message) => {
            if let Some((window_index, session)) = find_terminal_mut(state, key) {
                session.command_tx = None;
                session.set_status(TermStatus::Failed(message.clone()));
                terminal_ui::rebuild_render(session);
                push_job(
                    state,
                    window_index,
                    format!("Connection failed: {message}"),
                    JobKind::Error,
                );
            }
            Task::none()
        }
    }
}

fn on_prompt_request(state: &mut AppState, request: PromptRequest) -> Task<Message> {
    let Some(window) = state
        .windows
        .iter_mut()
        .find(|window| window.id == request.route)
    else {
        // The window is gone; unblock the waiting worker.
        bridge::answer_prompt(request.id, PromptAnswer::Cancel);
        return Task::none();
    };
    let inputs = match &request.kind {
        PromptKind::KeyboardInteractive { challenge } => {
            vec![String::new(); challenge.prompts.len()]
        }
        PromptKind::HostKey { .. } => Vec::new(),
        PromptKind::Password { .. } | PromptKind::Passphrase { .. } => vec![String::new()],
    };
    window.state.prompts.push(PromptState { request, inputs });
    Task::none()
}

fn update_prompt(
    state: &mut AppState,
    window_index: usize,
    message: PromptMessage,
) -> Task<Message> {
    let p = &mut state.windows[window_index].state;
    if p.prompts.is_empty() {
        return Task::none();
    }
    let answer = {
        let prompt = &mut p.prompts[0];
        match message {
            PromptMessage::InputChanged(index, value) => {
                if let Some(input) = prompt.inputs.get_mut(index) {
                    *input = value;
                }
                return Task::none();
            }
            PromptMessage::Submit => match &prompt.request.kind {
                PromptKind::Password { .. } | PromptKind::Passphrase { .. } => {
                    PromptAnswer::Text(prompt.inputs.first().cloned().unwrap_or_default())
                }
                PromptKind::KeyboardInteractive { .. } => {
                    PromptAnswer::Lines(prompt.inputs.clone())
                }
                PromptKind::HostKey { .. } => PromptAnswer::Cancel,
            },
            PromptMessage::AcceptHostKey => PromptAnswer::Accept,
            PromptMessage::RejectHostKey => PromptAnswer::Reject,
            PromptMessage::Cancel => PromptAnswer::Cancel,
        }
    };
    let id = p.prompts[0].request.id;
    p.prompts.remove(0);
    bridge::answer_prompt(id, answer);
    Task::none()
}

// ───────────────────────── Terminal sizing ──────────────────────────

/// Query the cell-metrics probe and every live terminal's bounds so the UI
/// can size PTYs to their panes.
fn request_terminal_sizes(state: &AppState, window_id: window::Id) -> Task<Message> {
    let mut tasks: Vec<Task<Message>> = Vec::new();
    if state.cell_metrics.is_none() {
        tasks.push(
            selector::find(selector::id(theme::cell_probe_id())).map(Message::CellMetricsMeasured),
        );
    }
    if let Some(window) = state.window(window_id) {
        for (_, slot, session) in window.state.terminals() {
            if session.status.is_live() {
                tasks.push(
                    selector::find(selector::id(theme::term_container_id(slot)))
                        .map(move |target| Message::TerminalBoundsMeasured(slot, target)),
                );
            }
        }
    }
    Task::batch(tasks)
}

fn on_cell_metrics(state: &mut AppState, target: Option<selector::Target>) -> Task<Message> {
    let Some(target) = target else {
        return Task::none();
    };
    let bounds = target.bounds();
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return Task::none();
    }
    state.cell_metrics = Some(CellMetrics {
        width: bounds.width,
        height: bounds.height,
    });
    let ids: Vec<window::Id> = state.windows.iter().map(|window| window.id).collect();
    Task::batch(
        ids.into_iter()
            .map(|id| request_terminal_sizes(state, id))
            .collect::<Vec<_>>(),
    )
}

fn on_terminal_bounds(
    state: &mut AppState,
    slot: PaneId,
    target: Option<selector::Target>,
) -> Task<Message> {
    let (Some(target), Some(metrics)) = (target, state.cell_metrics) else {
        return Task::none();
    };
    let bounds = target.bounds();
    let cols = cell_count(bounds.width, metrics.width);
    let rows = cell_count(bounds.height, metrics.height);
    for window in &mut state.windows {
        for tab in &mut window.state.tabs {
            for (_, pane_slot) in tab.slots_mut() {
                if pane_slot.id == slot
                    && let Some(session) = pane_slot.terminal_mut()
                {
                    session.set_size(cols, rows);
                    terminal_ui::rebuild_render(session);
                }
            }
        }
    }
    Task::none()
}

fn cell_count(extent: f32, cell: f32) -> u16 {
    if cell <= 0.0 {
        return 1;
    }
    let count = (extent / cell).floor().max(1.0);
    (count as u16).clamp(1, 512)
}

// ───────────────────────────── Keyboard ─────────────────────────────

fn on_keyboard(state: &mut AppState, event: KeyboardEvent) -> Task<Message> {
    let KeyboardEvent::KeyPressed { key, modifiers, .. } = &event else {
        return Task::none();
    };

    // The launcher takes Enter while it is the only window.
    if state.launcher.is_some()
        && state.windows.is_empty()
        && matches!(key, Key::Named(Named::Enter))
    {
        let action = match state.launcher.as_ref().map(|launcher| &launcher.mode) {
            Some(LauncherMode::NewProject) => Some(LauncherMessage::CreateProject),
            Some(LauncherMode::ProjectPassword { .. }) => Some(LauncherMessage::UnlockProject),
            _ => None,
        };
        if let Some(action) = action {
            return update_launcher(state, action);
        }
    }

    // Escape cancels the oldest prompt, then closes a dismissable overlay.
    if matches!(key, Key::Named(Named::Escape)) {
        if let Some(index) = state
            .windows
            .iter()
            .position(|window| !window.state.prompts.is_empty())
        {
            let id = state.windows[index].state.prompts[0].request.id;
            state.windows[index].state.prompts.remove(0);
            bridge::answer_prompt(id, PromptAnswer::Cancel);
            return Task::none();
        }
        if let Some(window_id) = state.focused_window
            && state
                .window(window_id)
                .is_some_and(|window| window.state.overlay.is_some())
        {
            return update_project(state, window_id, ProjectMessage::CloseOverlay);
        }
    }

    // Ctrl/Cmd+K toggles the command palette.
    if modifiers.command()
        && !modifiers.shift()
        && !modifiers.alt()
        && is_char(key, 'k')
        && let Some(window_id) = palette_target(state)
    {
        let is_palette = state
            .window(window_id)
            .is_some_and(|window| matches!(window.state.overlay, Some(Overlay::Palette(_))));
        if is_palette {
            return update_project(state, window_id, ProjectMessage::CloseOverlay);
        }
        if state
            .window(window_id)
            .is_some_and(|window| window.state.overlay.is_none())
        {
            return update_project(state, window_id, ProjectMessage::OpenPalette);
        }
    }

    let Some(window_id) = palette_target(state) else {
        return Task::none();
    };
    let Some(window_index) = state
        .windows
        .iter()
        .position(|window| window.id == window_id)
    else {
        return Task::none();
    };

    // Overlay navigation: arrows and Enter drive the palette and picker.
    if state.windows[window_index].state.overlay.is_some() {
        return overlay_navigation(state, window_index, key);
    }
    if !state.windows[window_index].state.prompts.is_empty() {
        return Task::none();
    }

    if state.windows[window_index].state.input_mode == InputMode::Terminal {
        if let Some(task) = pane_shortcuts(state, window_index, key, modifiers) {
            return task;
        }
        if let Some(bytes) = keys::terminal_bytes(&event)
            && let Some(session) = focused_terminal_mut(state, window_index)
        {
            session.write(&bytes);
        }
    }
    Task::none()
}

/// The window global shortcuts act on: the focused one, else the first.
fn palette_target(state: &AppState) -> Option<window::Id> {
    state
        .focused_window
        .filter(|id| state.window(*id).is_some())
        .or_else(|| state.windows.first().map(|window| window.id))
}

fn overlay_navigation(state: &mut AppState, window_index: usize, key: &Key) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    let palette_open = matches!(
        state.windows[window_index].state.overlay,
        Some(Overlay::Palette(_))
    );
    let picker_open = matches!(
        state.windows[window_index].state.overlay,
        Some(Overlay::Picker(_))
    );

    if palette_open || picker_open {
        match key {
            Key::Named(Named::ArrowUp) => {
                return overlay_move(state, window_index, -1, palette_open);
            }
            Key::Named(Named::ArrowDown) => {
                return overlay_move(state, window_index, 1, palette_open);
            }
            Key::Named(Named::Enter) => {
                let Some(index) = selected_overlay_index(state, window_index) else {
                    return Task::none();
                };
                return if palette_open {
                    update_project(
                        state,
                        window_id,
                        ProjectMessage::Overlay(OverlayMessage::Palette(PaletteMessage::Activate(
                            index,
                        ))),
                    )
                } else {
                    update_project(
                        state,
                        window_id,
                        ProjectMessage::Overlay(OverlayMessage::Picker(PickerMessage::Activate(
                            index,
                        ))),
                    )
                };
            }
            _ => {}
        }
    }
    Task::none()
}

/// The highlighted index in the palette or picker, when one is open.
fn selected_overlay_index(state: &AppState, window_index: usize) -> Option<usize> {
    match &state.windows[window_index].state.overlay {
        Some(Overlay::Palette(palette_state)) => Some(palette_state.selected),
        Some(Overlay::Picker(picker)) => Some(picker.selected),
        _ => None,
    }
}

fn overlay_move(
    state: &mut AppState,
    window_index: usize,
    delta: i32,
    palette_open: bool,
) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    if palette_open {
        update_project(
            state,
            window_id,
            ProjectMessage::Overlay(OverlayMessage::Palette(PaletteMessage::Move(delta))),
        )
    } else {
        update_project(
            state,
            window_id,
            ProjectMessage::Overlay(OverlayMessage::Picker(PickerMessage::Move(delta))),
        )
    }
}

/// tmux-style pane shortcuts; `Some` means the key was consumed.
fn pane_shortcuts(
    state: &mut AppState,
    window_index: usize,
    key: &Key,
    modifiers: &Modifiers,
) -> Option<Task<Message>> {
    let window_id = state.windows[window_index].id;
    let primary = modifiers.command();
    let shift = modifiers.shift();
    let alt = modifiers.alt();
    let ctrl = modifiers.control();

    // Focus movement: primary+alt+arrows.
    if primary
        && alt
        && let Some(direction) = arrow_direction(key)
    {
        let p = &mut state.windows[window_index].state;
        if let Some(tab) = p.tab_mut() {
            tab.focus_direction(direction);
        }
        return Some(Task::none());
    }

    // Split resize: macOS primary+control+arrows, elsewhere primary+shift+arrows.
    let resize_keys = if cfg!(target_os = "macos") {
        primary && ctrl && arrow_direction(key).is_some()
    } else {
        primary && shift && !alt && arrow_direction(key).is_some()
    };
    if resize_keys && let Some(direction) = arrow_direction(key) {
        let delta = match direction {
            Direction::Left | Direction::Up => -0.05,
            Direction::Right | Direction::Down => 0.05,
        };
        resize_focused(state, window_index, direction, delta);
        return Some(request_terminal_sizes(state, window_id));
    }

    if !primary || alt {
        return None;
    }

    if cfg!(target_os = "macos") {
        if !shift && is_char(key, 'd') {
            return Some(split_focused(state, window_index, Axis::Vertical));
        }
        if shift && is_char(key, 'd') {
            return Some(split_focused(state, window_index, Axis::Horizontal));
        }
        if shift && matches!(key, Key::Named(Named::Enter)) {
            return Some(zoom_focused(state, window_index));
        }
        if !shift && is_char(key, 'w') {
            return Some(close_focused_pane(state, window_index));
        }
    } else if shift {
        if is_char(key, 'd') {
            return Some(split_focused(state, window_index, Axis::Vertical));
        }
        if is_char(key, 'e') {
            return Some(split_focused(state, window_index, Axis::Horizontal));
        }
        if is_char(key, 'z') {
            return Some(zoom_focused(state, window_index));
        }
        if is_char(key, 'w') {
            return Some(close_focused_pane(state, window_index));
        }
    }
    None
}

fn zoom_focused(state: &mut AppState, window_index: usize) -> Task<Message> {
    let window_id = state.windows[window_index].id;
    let Some(pane) = focused_pane(state, window_index) else {
        return Task::none();
    };
    update_project(state, window_id, ProjectMessage::ZoomPane(pane))
}

fn close_focused_pane(state: &mut AppState, window_index: usize) -> Task<Message> {
    let Some(pane) = focused_pane(state, window_index) else {
        return Task::none();
    };
    close_pane(state, window_index, pane)
}

fn arrow_direction(key: &Key) -> Option<Direction> {
    match key {
        Key::Named(Named::ArrowUp) => Some(Direction::Up),
        Key::Named(Named::ArrowDown) => Some(Direction::Down),
        Key::Named(Named::ArrowLeft) => Some(Direction::Left),
        Key::Named(Named::ArrowRight) => Some(Direction::Right),
        _ => None,
    }
}

/// Whether `key` is the single character `ch`, ignoring case (shifted keys
/// arrive uppercase).
fn is_char(key: &Key, ch: char) -> bool {
    match key {
        Key::Character(string) => {
            let mut chars = string.chars();
            matches!(chars.next(), Some(c) if c == ch || c == ch.to_ascii_uppercase())
                && chars.next().is_none()
        }
        Key::Named(_) | Key::Unidentified => false,
    }
}

fn focused_terminal_mut(state: &mut AppState, window_index: usize) -> Option<&mut TerminalSession> {
    let p = &mut state.windows[window_index].state;
    let tab = p.tabs.get_mut(p.active_tab)?;
    let pane = tab.focused?;
    let slot = tab.panes.get_mut(pane)?;
    slot.terminal_mut()
}

// ──────────────────────────── Helpers ───────────────────────────────

fn push_job(state: &mut AppState, window_index: usize, text: impl Into<String>, kind: JobKind) {
    if let Some(window) = state.windows.get_mut(window_index) {
        window.state.push_job(text, kind);
    }
}

fn persist(state: &AppState) -> Result<(), String> {
    let Some(store) = &state.store else {
        return Ok(());
    };
    store
        .session
        .save(&store.inventory)
        .map_err(|error| error.to_string())
}

fn trimmed(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

// ─────────────────────── View & subscriptions ───────────────────────

/// Route a window to its view.
pub fn view(state: &AppState, window_id: window::Id) -> Element<'_, Message> {
    ui::view(state, window_id)
}

/// The window title.
pub fn title(state: &AppState, window_id: window::Id) -> String {
    if state.launcher_window == Some(window_id) {
        return String::from("Rovik");
    }
    state
        .window(window_id)
        .map(|window| format!("{} - Rovik", window.state.project_name))
        .unwrap_or_else(|| String::from("Rovik"))
}

/// The application's subscriptions: keyboard, prompts, window lifecycle,
/// and one bridge subscription per live terminal.
pub fn subscription(state: &AppState) -> Subscription<Message> {
    let mut subscriptions = vec![
        keyboard::listen().map(Message::Keyboard),
        bridge::prompt_subscription().map(Message::PromptRequest),
        window::close_requests().map(Message::WindowCloseRequested),
        window::resize_events().map(|(id, size)| Message::WindowResized(id, size)),
    ];
    // Pointer motion and release only matter while a sidebar drag is active,
    // so the raw event listener exists only for the duration of a drag.
    if state
        .windows
        .iter()
        .any(|window| window.state.sidebar_resizing)
    {
        subscriptions.push(iced::event::listen_with(sidebar_resize_event));
    }
    for window in &state.windows {
        for (_, _, session) in window.state.terminals() {
            if session.status.is_live() {
                let key = session.bridge_key;
                // `with` carries the key as subscription context: `map`
                // closures must stay non-capturing.
                subscriptions.push(
                    bridge::terminal_subscription(key)
                        .with(key)
                        .map(|(key, event)| Message::Bridge(key, event)),
                );
            }
        }
    }
    Subscription::batch(subscriptions)
}

/// Maps raw pointer events to sidebar-drag messages while a resize handle is
/// held. `listen_with` reports captured events too, so a widget under the
/// cursor cannot swallow the release that ends the drag.
fn sidebar_resize_event(
    event: iced::Event,
    _status: iced::event::Status,
    window_id: window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Mouse(mouse::Event::CursorMoved { position }) => Some(Message::Project(
            window_id,
            ProjectMessage::SidebarResized(position.x),
        )),
        iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
        | iced::Event::Window(window::Event::Unfocused) => Some(Message::Project(
            window_id,
            ProjectMessage::SidebarResizeEnded,
        )),
        _ => None,
    }
}
