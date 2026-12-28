//! Application state, SSH connection orchestration, tabs, and panel layout.
//!
//! The GUI is organized as the JetBrains New UI (Islands) workspace from
//! DESIGN.md section 4: a 40 px top toolbar, a fixed 56 px project rail, a
//! resizable navigator island, the central tabbed workspace, a resizable
//! inspector island, and a 24 px status bar. Panels are composed from explicit
//! component inputs; connections report back to the UI thread through a
//! standard channel polled each frame.
//!
//! Submodules own tabs (`tabs`), SSH and prompt lifecycle (`connections`),
//! chrome views (`panels`), and the central workspace (`workspace`).

mod connections;
mod panels;
mod panes;
mod tabs;
mod workspace;

use std::sync::mpsc;

use eframe::egui::{self, Key};
use rovik_ssh::SshConfig;
use rovik_store::{Inventory, OpenOutcome, Store, Unlocked, UnlockedStore};
use tokio::runtime::Runtime;

use crate::auth::ResolvedAuth;
use crate::hosts::{
    NavigatorState, SelectProjectDialogOutcome, SelectProjectDialogState,
    render_select_project_dialog,
};
use crate::prompt_dialog::{PendingPrompt, PromptDialogState, PromptQueue};
use crate::settings_panel::ResetConfirmation;
use crate::store_unlock::{StoreLock, StoreLockMode, StoreUnlockAction, show_store_unlock_dialog};
use crate::theme::{self, GuiSettings};

use connections::MESSAGE_POLL_INTERVAL;
use panes::PaneTree;
use tabs::{Tab, UiMessage};

fn apply_theme(ctx: &egui::Context, settings: &GuiSettings) {
    theme::apply_style(ctx, &settings.palette);
}

/// Top-level eframe application for the Rovik workspace.
pub(crate) struct RovikApp {
    runtime: Option<Runtime>,
    settings: GuiSettings,
    theme_dirty: bool,
    ssh_config: SshConfig,
    aliases: Vec<String>,
    config_error: Option<String>,
    navigator: NavigatorState,
    inventory: Inventory,
    /// Unlocked inventory session; `None` while the store is locked.
    store_session: Option<UnlockedStore>,
    /// What the user must do while the store is locked.
    store_lock: Option<StoreLock>,
    /// Whether the unlock/setup modal is currently on screen.
    store_dialog_open: bool,
    /// Whether the select-project dialog is currently on screen.
    show_select_project_dialog: bool,
    store_error: Option<String>,
    tabs: Vec<Tab>,
    active_tab: Option<usize>,
    next_tab_id: u64,
    show_settings: bool,
    reset_confirmation: ResetConfirmation,
    show_navigator: bool,
    show_inspector: bool,
    focus_terminal: bool,
    terminal_focused: bool,
    panes: PaneTree,
    ui_tx: mpsc::Sender<UiMessage>,
    ui_rx: mpsc::Receiver<UiMessage>,
    prompt_tx: mpsc::Sender<PendingPrompt>,
    prompt_rx: mpsc::Receiver<PendingPrompt>,
    prompt_queue: PromptQueue,
    active_prompt: Option<PromptDialogState>,
    shut_down: bool,
}

impl RovikApp {
    pub(crate) fn new(cc: &eframe::CreationContext<'_>, initial_target: Option<String>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let mut settings: GuiSettings = cc
            .storage
            .and_then(|storage| eframe::get_value(storage, GuiSettings::SETTINGS_KEY))
            .unwrap_or_default();
        settings.migrate_legacy_palette();
        settings.sanitize();
        theme::install_fonts(&ctx);
        egui_extras::install_image_loaders(&ctx);
        apply_theme(&ctx, &settings);

        let (ssh_config, config_error) = match SshConfig::load_default() {
            Ok(config) => (config, None),
            Err(error) => (SshConfig::default(), Some(error.to_string())),
        };
        let aliases = ssh_config.host_aliases();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .ok();
        let (ui_tx, ui_rx) = mpsc::channel();
        let (prompt_tx, prompt_rx) = mpsc::channel();

        let mut app = Self {
            runtime,
            settings,
            theme_dirty: false,
            ssh_config,
            aliases,
            config_error,
            navigator: NavigatorState::default(),
            inventory: Inventory::with_default_project(),
            store_session: None,
            store_lock: None,
            store_dialog_open: false,
            show_select_project_dialog: false,
            store_error: None,
            tabs: Vec::new(),
            active_tab: None,
            next_tab_id: 1,
            show_settings: false,
            reset_confirmation: ResetConfirmation::default(),
            show_navigator: true,
            show_inspector: true,
            focus_terminal: false,
            terminal_focused: false,
            panes: PaneTree::new(),
            ui_tx,
            ui_rx,
            prompt_tx,
            prompt_rx,
            prompt_queue: PromptQueue::default(),
            active_prompt: None,
            shut_down: false,
        };

        match Store::default_path() {
            Some(path) => {
                let store = Store::new(path);
                let outcome = store.open();
                app.apply_open_outcome(store, outcome);
            }
            None => {
                app.store_lock = Some(StoreLock::fatal(String::from(
                    "could not determine the local inventory path",
                )));
                app.store_dialog_open = true;
            }
        }

        // If the store is unlocked and auto-open is off, show the select-project
        // dialog first instead of opening the last project.
        if app.store_session.is_some() && !app.settings.open_last_project_on_startup {
            app.show_select_project_dialog = true;
            app.navigator.select_project_dialog = Some(SelectProjectDialogState::create());
        } else if app.store_session.is_some() {
            // Auto-open the last project if there is one.
            if let Some(project_id) = app.inventory.last_opened_project_id() {
                if let Err(error) = app.inventory.set_active_project(project_id) {
                    app.navigator.error = Some(error.to_string());
                } else {
                    app.persist_inventory();
                }
            }
        }

        if let Some(target) = initial_target {
            let target = target.trim();
            if !target.is_empty() {
                app.connect_tab(&ctx, target.to_owned(), ResolvedAuth::default());
            }
        }
        app
    }

    /// Apply a [`Store::open`] outcome to the app's store state.
    fn apply_open_outcome(&mut self, store: Store, outcome: OpenOutcome) {
        match outcome {
            OpenOutcome::Unlocked(unlocked) => {
                self.inventory = unlocked.inventory;
                self.store_session = Some(unlocked.session);
                self.store_lock = None;
                self.store_dialog_open = false;
            }
            OpenOutcome::NeedsPassword => {
                self.store_lock = Some(StoreLock {
                    mode: StoreLockMode::NeedsPassword,
                    store: Some(store),
                    pending: None,
                    message: String::new(),
                    password: String::new(),
                    confirm: String::new(),
                    error: None,
                    focus_requested: false,
                });
                self.store_dialog_open = true;
            }
            OpenOutcome::NeedsSetup { pending } => {
                self.inventory = pending
                    .clone()
                    .unwrap_or_else(Inventory::with_default_project);
                self.store_lock = Some(StoreLock {
                    mode: StoreLockMode::NeedsSetup,
                    store: Some(store),
                    pending,
                    message: String::new(),
                    password: String::new(),
                    confirm: String::new(),
                    error: None,
                    focus_requested: false,
                });
                self.store_dialog_open = true;
            }
            OpenOutcome::KeychainUnavailable(message) => {
                self.store_lock = Some(StoreLock {
                    mode: StoreLockMode::KeychainUnavailable,
                    store: Some(store),
                    pending: None,
                    message,
                    password: String::new(),
                    confirm: String::new(),
                    error: None,
                    focus_requested: false,
                });
                self.store_dialog_open = true;
            }
            OpenOutcome::Error(message) => {
                self.store_lock = Some(StoreLock::fatal(message));
                self.store_dialog_open = true;
            }
        }
    }

    /// Render the unlock/setup modal while the store is locked.
    fn render_store_unlock_dialog(&mut self, ctx: &egui::Context) {
        if !self.store_dialog_open || self.store_lock.is_none() {
            return;
        }
        let palette = self.settings.palette.clone();
        let action = {
            let lock = self.store_lock.as_mut().expect("lock checked above");
            show_store_unlock_dialog(ctx, &palette, lock)
        };
        if let Some(action) = action {
            self.handle_store_unlock_action(action);
        }
    }

    /// Render the select-project dialog when the store is unlocked and
    /// auto-open is off.
    fn render_select_project_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_select_project_dialog || self.navigator.select_project_dialog.is_none() {
            return;
        }
        let palette = self.settings.palette.clone();
        let inventory = &self.inventory;
        let action = {
            let dialog = self
                .navigator
                .select_project_dialog
                .as_mut()
                .expect("dialog checked above");
            render_select_project_dialog(ctx, &palette, inventory, dialog)
        };
        if let Some(action) = action {
            let password = self
                .navigator
                .select_project_dialog
                .as_ref()
                .map(|d| d.password.clone());
            self.navigator.select_project_dialog = None;
            self.handle_select_project_action(action, password.as_deref());
        }
    }

    /// Handle an outcome from the select-project dialog.
    fn handle_select_project_action(
        &mut self,
        action: SelectProjectDialogOutcome,
        password: Option<&str>,
    ) {
        match action {
            SelectProjectDialogOutcome::Open(id) => {
                if let Err(error) = self
                    .inventory
                    .verify_project_password(id, password.unwrap_or(""))
                {
                    self.navigator.error = Some(error.to_string());
                    // Re-show the dialog with the error.
                    self.show_select_project_dialog = true;
                    self.navigator.select_project_dialog = Some(SelectProjectDialogState::create());
                    return;
                }
                if let Err(error) = self.inventory.set_active_project(id) {
                    self.navigator.error = Some(error.to_string());
                } else {
                    self.persist_inventory();
                }
            }
            SelectProjectDialogOutcome::Cancel => {
                self.show_select_project_dialog = false;
            }
            SelectProjectDialogOutcome::NewProject { name, password } => {
                if let Err(error) = self
                    .inventory
                    .create_project_with_password(&name, password.as_deref())
                {
                    self.navigator.error = Some(error.to_string());
                    // Re-show the dialog with the error.
                    self.show_select_project_dialog = true;
                    self.navigator.select_project_dialog = Some(SelectProjectDialogState::create());
                    return;
                }
                // Select the newly created project and open it.
                if let Some(project) = self.inventory.projects().iter().find(|p| p.name == name) {
                    if let Err(error) = self.inventory.set_active_project(project.id) {
                        self.navigator.error = Some(error.to_string());
                    } else {
                        self.persist_inventory();
                    }
                }
            }
            SelectProjectDialogOutcome::RenameProject { id, name } => {
                if let Err(error) = self.inventory.rename_project(id, &name) {
                    self.navigator.error = Some(error.to_string());
                } else {
                    self.persist_inventory();
                }
            }
            SelectProjectDialogOutcome::DeleteProject(id) => {
                if let Err(error) = self.inventory.delete_project(id) {
                    self.navigator.error = Some(error.to_string());
                } else {
                    // If the deleted project was active, select another one
                    if self.inventory.active_project_id() != Some(id) {
                        // Active project unchanged
                    } else {
                        let first_project = self.inventory.projects().first().map(|p| p.id);
                        if let Some(pid) = first_project {
                            if let Err(error) = self.inventory.set_active_project(pid) {
                                self.navigator.error = Some(error.to_string());
                            }
                        }
                    }
                    self.persist_inventory();
                }
            }
        }
    }

    /// Complete an unlock/setup/retry request from the modal dialog.
    fn handle_store_unlock_action(&mut self, action: StoreUnlockAction) {
        match action {
            StoreUnlockAction::Unlock(password) => {
                let Some(store) = self.store_lock.as_ref().and_then(|lock| lock.store.clone())
                else {
                    return;
                };
                match store.unlock_with_password(&password) {
                    Ok(unlocked) => self.unlock_success(unlocked),
                    Err(error) => {
                        if let Some(lock) = self.store_lock.as_mut() {
                            lock.fail(error.to_string());
                        }
                    }
                }
            }
            StoreUnlockAction::Setup(password) => {
                let Some(store) = self.store_lock.as_ref().and_then(|lock| lock.store.clone())
                else {
                    return;
                };
                let pending = self
                    .store_lock
                    .as_ref()
                    .and_then(|lock| lock.pending.clone());
                let inventory = pending.unwrap_or_else(Inventory::with_default_project);
                match store.create_with_password(&inventory, &password) {
                    Ok(unlocked) => self.unlock_success(unlocked),
                    Err(error) => {
                        if let Some(lock) = self.store_lock.as_mut() {
                            lock.fail(error.to_string());
                        }
                    }
                }
            }
            StoreUnlockAction::Retry => {
                let Some(store) = self.store_lock.as_ref().and_then(|lock| lock.store.clone())
                else {
                    return;
                };
                let outcome = store.open();
                self.apply_open_outcome(store, outcome);
            }
            StoreUnlockAction::Dismiss => {
                self.store_dialog_open = false;
            }
        }
    }

    /// Transition to the unlocked state after a successful unlock or setup.
    fn unlock_success(&mut self, unlocked: Unlocked) {
        self.inventory = unlocked.inventory;
        self.store_session = Some(unlocked.session);
        self.store_lock = None;
        self.store_dialog_open = false;
        self.navigator.error = None;
    }

    /// Persist the current inventory and surface any write error in the UI.
    fn persist_inventory(&mut self) {
        let Some(session) = &self.store_session else {
            return;
        };
        match session.save(&self.inventory) {
            Ok(()) => self.store_error = None,
            Err(error) => self.store_error = Some(error.to_string()),
        }
    }

    fn open_settings(&mut self) {
        self.show_settings = true;
        self.reset_confirmation.reset();
    }

    #[allow(dead_code)]
    fn reload_config(&mut self) {
        match SshConfig::load_default() {
            Ok(config) => {
                self.aliases = config.host_aliases();
                self.ssh_config = config;
                self.config_error = None;
            }
            Err(error) => {
                self.ssh_config = SshConfig::default();
                self.aliases.clear();
                self.config_error = Some(error.to_string());
            }
        }
    }

    /// Handle global keyboard shortcuts (DESIGN.md section 5.2).
    ///
    /// Shortcuts are gated on the terminal not having focus so editing
    /// shortcuts such as Ctrl+W (erase word in a shell) are not intercepted
    /// while typing. The terminal focus state is from the previous frame,
    /// which is sufficient because shortcuts and typing never legitimately
    /// compete in the same frame.
    fn handle_keyboard(&mut self, ctx: &egui::Context) {
        let input = ctx.input(|input| input.clone());
        if !(input.modifiers.mac_cmd || input.modifiers.ctrl) {
            return;
        }
        if self.terminal_focused {
            return;
        }
        if input.key_pressed(Key::B) {
            self.show_navigator = !self.show_navigator;
        }
        if input.key_pressed(Key::I) {
            self.show_inspector = !self.show_inspector;
        }
        if input.key_pressed(Key::W) {
            if let Some(index) = self.active_tab {
                self.close_tab(index);
            }
        }
        if input.key_pressed(Key::D) {
            if input.modifiers.shift {
                self.split_workspace(true);
            } else {
                self.split_workspace(false);
            }
        }
    }

    /// Re-derive `active_tab` from the focused pane so the status bar,
    /// inspector, and tab strip agree with what the workspace shows.
    fn sync_active_tab(&mut self) {
        self.active_tab = self.panes.focused_tab();
    }
}

impl eframe::App for RovikApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_connection_messages();
        self.poll_shell_events();
        self.poll_prompt_requests();
        if self.theme_dirty {
            apply_theme(ctx, &self.settings);
            self.theme_dirty = false;
        }

        self.handle_keyboard(ctx);

        self.show_toolbar(ctx);
        self.show_status_bar(ctx);
        self.show_rail_panel(ctx);
        if self.show_navigator {
            self.show_navigator_panel(ctx);
        }
        if self.show_inspector {
            self.show_inspector_panel(ctx);
        }
        let sessions_to_close = self.show_central_panel(ctx);
        for session in sessions_to_close {
            self.spawn_session_close(session);
        }
        self.show_settings_window(ctx);
        self.show_prompt_dialog(ctx);
        self.render_store_unlock_dialog(ctx);
        self.render_select_project_dialog(ctx);
        #[cfg(not(target_os = "macos"))]
        workspace::show_window_resize_grips(ctx);

        if self.tabs.iter().any(|tab| tab.channel.is_some()) {
            ctx.request_repaint_after(MESSAGE_POLL_INTERVAL);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, GuiSettings::SETTINGS_KEY, &self.settings);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.shutdown();
    }
}

impl Drop for RovikApp {
    fn drop(&mut self) {
        self.shutdown();
    }
}
