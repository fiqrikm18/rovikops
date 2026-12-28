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
use rovik_store::{Inventory, Store};
use tokio::runtime::Runtime;

use crate::auth::ResolvedAuth;
use crate::hosts::NavigatorState;
use crate::prompt_dialog::{PendingPrompt, PromptDialogState, PromptQueue};
use crate::settings_panel::ResetConfirmation;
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
    store: Option<Store>,
    store_error: Option<String>,
    focus_quick_connect: bool,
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
        let (inventory, store, store_error) = match Store::default_path() {
            Some(path) => {
                let store = Store::new(path);
                match store.load() {
                    Ok(inventory) => (inventory, Some(store), None),
                    Err(error) => (
                        Inventory::with_default_project(),
                        Some(store),
                        Some(error.to_string()),
                    ),
                }
            }
            None => (
                Inventory::with_default_project(),
                None,
                Some(String::from("could not determine the local inventory path")),
            ),
        };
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
            inventory,
            store,
            store_error,
            focus_quick_connect: false,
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

        if let Some(target) = initial_target {
            let target = target.trim();
            if !target.is_empty() {
                app.connect_tab(&ctx, target.to_owned(), ResolvedAuth::default());
            }
        }
        app
    }

    /// Persist the current inventory and surface any write error in the UI.
    fn persist_inventory(&mut self) {
        let Some(store) = &self.store else {
            return;
        };
        match store.save(&self.inventory) {
            Ok(()) => self.store_error = None,
            Err(error) => self.store_error = Some(error.to_string()),
        }
    }

    fn open_settings(&mut self) {
        self.show_settings = true;
        self.reset_confirmation.reset();
    }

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
