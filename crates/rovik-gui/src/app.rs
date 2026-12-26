//! Application state, SSH connection orchestration, tabs, and panel layout.
//!
//! `RovikApp` owns the Tokio runtime, per-tab terminal state and shell
//! channels, the prompt bridge queue, and persisted GUI settings. Panels are
//! composed from explicit component inputs; connections report back to the
//! UI thread through a standard channel polled each frame.

use std::sync::mpsc;
use std::time::Duration;

use eframe::egui::{self, RichText, ViewportCommand};
use rovik_ssh::{ConnectOptions, ShellChannel, ShellEvent, SshConfig, SshSession};
use tokio::runtime::Runtime;

use crate::hosts::{HostsAction, HostsPanel};
use crate::prompt_dialog::{
    PendingPrompt, PromptBridge, PromptDialogState, PromptOutcome, PromptQueue,
};
use crate::settings_panel::settings_panel;
use crate::terminal::{
    DEFAULT_COLS, DEFAULT_ROWS, TerminalState, TerminalViewConfig, terminal_view,
};
use crate::theme::GuiSettings;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const AUTH_TIMEOUT: Duration = Duration::from_secs(120);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
const KEEPALIVE_MAX: usize = 3;
const TERMINAL_TERM: &str = "xterm-256color";
const MESSAGE_POLL_INTERVAL: Duration = Duration::from_millis(16);

enum TabStatus {
    Connecting,
    Connected,
    Closed,
    Failed(String),
}

impl TabStatus {
    fn label(&self) -> &'static str {
        match self {
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Closed => "closed",
            Self::Failed(_) => "failed",
        }
    }

    fn is_live(&self) -> bool {
        matches!(self, Self::Connecting | Self::Connected)
    }

    fn is_connected(&self) -> bool {
        matches!(self, Self::Connected)
    }
}

struct Tab {
    id: u64,
    target: String,
    status: TabStatus,
    terminal: TerminalState,
    channel: Option<ShellChannel>,
    session: Option<SshSession>,
}

enum UiMessage {
    Connected {
        tab_id: u64,
        session: Box<SshSession>,
        channel: ShellChannel,
    },
    ConnectFailed {
        tab_id: u64,
        error: String,
    },
}

/// Active tab index after closing `closed`, where `len` is the number of tabs
/// before removal. Returns `None` when no tabs remain.
pub(crate) fn next_active_after_close(
    active: Option<usize>,
    closed: usize,
    len: usize,
) -> Option<usize> {
    if len <= 1 {
        return None;
    }
    let current = active?;
    if current < closed {
        Some(current)
    } else if current > closed {
        Some(current - 1)
    } else {
        Some(closed.min(len - 2))
    }
}

fn apply_theme(ctx: &egui::Context, settings: &GuiSettings) {
    let visuals = settings.palette.to_visuals();
    let theme = if visuals.dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    ctx.set_theme(theme);
    ctx.set_visuals(visuals);
}

/// Top-level eframe application for the Rovik SSH terminal workspace.
pub(crate) struct RovikApp {
    runtime: Option<Runtime>,
    settings: GuiSettings,
    theme_dirty: bool,
    ssh_config: SshConfig,
    aliases: Vec<String>,
    config_error: Option<String>,
    quick_connect: String,
    tabs: Vec<Tab>,
    active_tab: Option<usize>,
    next_tab_id: u64,
    show_settings: bool,
    focus_terminal: bool,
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
        settings.sanitize();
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
            quick_connect: String::new(),
            tabs: Vec::new(),
            active_tab: None,
            next_tab_id: 1,
            show_settings: false,
            focus_terminal: false,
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
                app.connect_tab(&ctx, target.to_owned());
            }
        }
        app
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

    fn connect_tab(&mut self, ctx: &egui::Context, target: String) {
        let target = target.trim().to_owned();
        if target.is_empty() {
            return;
        }
        if let Some(index) = self
            .tabs
            .iter()
            .position(|tab| tab.target == target && tab.status.is_live())
        {
            self.active_tab = Some(index);
            if self.tabs[index].status.is_connected() {
                self.focus_terminal = true;
            }
            return;
        }

        let tab_id = self.next_tab_id;
        self.next_tab_id += 1;
        let terminal = TerminalState::new(DEFAULT_ROWS, DEFAULT_COLS, self.settings.scrollback);
        self.tabs.push(Tab {
            id: tab_id,
            target: target.clone(),
            status: TabStatus::Connecting,
            terminal,
            channel: None,
            session: None,
        });
        self.active_tab = Some(self.tabs.len() - 1);
        self.focus_terminal = false;
        self.spawn_connection(ctx, tab_id, target);
    }

    fn spawn_connection(&mut self, ctx: &egui::Context, tab_id: u64, target: String) {
        let Some(runtime) = &self.runtime else {
            if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
                tab.status = TabStatus::Failed("async runtime is unavailable".to_owned());
            }
            return;
        };

        let bridge = PromptBridge::new(self.prompt_tx.clone(), tab_id, ctx.clone());
        let options = ConnectOptions {
            target,
            password: None,
            key_path: None,
            openssh_cert_path: None,
            authenticate_method: None,
            connect_timeout: Some(CONNECT_TIMEOUT),
            auth_timeout: Some(AUTH_TIMEOUT),
            keepalive_interval: Some(KEEPALIVE_INTERVAL),
            keepalive_max: KEEPALIVE_MAX,
            ssh_config: Some(self.ssh_config.clone()),
            password_prompt: Some(bridge.password_prompt()),
            passphrase_prompt: Some(bridge.passphrase_prompt()),
            keyboard_interactive_handler: Some(bridge.keyboard_interactive_handler(false)),
            jump_keyboard_interactive_handler: Some(bridge.keyboard_interactive_handler(true)),
            host_key_confirmation_handler: Some(bridge.host_key_confirmation_handler()),
            known_hosts_path: None,
        };
        let ui_tx = self.ui_tx.clone();
        let repaint_ctx = ctx.clone();
        runtime.spawn(async move {
            let result: Result<(SshSession, ShellChannel), String> = async {
                let session = SshSession::connect(options)
                    .await
                    .map_err(|error| error.to_string())?;
                match session
                    .open_shell_channel(TERMINAL_TERM, DEFAULT_COLS, DEFAULT_ROWS)
                    .await
                {
                    Ok(channel) => Ok((session, channel)),
                    Err(error) => {
                        let _ = session.close().await;
                        Err(error.to_string())
                    }
                }
            }
            .await;
            let message = match result {
                Ok((session, channel)) => UiMessage::Connected {
                    tab_id,
                    session: Box::new(session),
                    channel,
                },
                Err(error) => UiMessage::ConnectFailed { tab_id, error },
            };
            let _ = ui_tx.send(message);
            repaint_ctx.request_repaint();
        });
    }

    fn spawn_session_close(&self, session: SshSession) {
        if let Some(runtime) = &self.runtime {
            runtime.spawn(async move {
                let _ = session.close().await;
            });
        }
    }

    fn activate_next_prompt(&mut self) {
        if self.active_prompt.is_none() {
            if let Some(prompt) = self.prompt_queue.pop() {
                self.active_prompt = Some(PromptDialogState::new(prompt));
            }
        }
    }

    fn cancel_prompts_for(&mut self, connection_id: u64) {
        self.prompt_queue.cancel_connection(connection_id);
        let active_matches = self
            .active_prompt
            .as_ref()
            .is_some_and(|dialog| dialog.pending.belongs_to(connection_id));
        if active_matches {
            if let Some(dialog) = self.active_prompt.take() {
                dialog.pending.cancel();
            }
            self.activate_next_prompt();
        }
    }

    fn close_tab(&mut self, index: usize) {
        let len = self.tabs.len();
        if index >= len {
            return;
        }
        let active = self.active_tab;
        let closed = self.tabs.remove(index);
        self.active_tab = next_active_after_close(active, index, len);
        if let Some(channel) = &closed.channel {
            let _ = channel.close();
        }
        if let Some(session) = closed.session {
            self.spawn_session_close(session);
        }
        self.cancel_prompts_for(closed.id);
        if self.active_tab.is_some() {
            self.focus_terminal = true;
        }
    }

    fn poll_connection_messages(&mut self) {
        while let Ok(message) = self.ui_rx.try_recv() {
            match message {
                UiMessage::Connected {
                    tab_id,
                    session,
                    channel,
                } => {
                    if let Some(index) = self.tabs.iter().position(|tab| tab.id == tab_id) {
                        let (cols, rows) = {
                            let tab = &self.tabs[index];
                            (tab.terminal.cols(), tab.terminal.rows())
                        };
                        let _ = channel.resize(cols, rows);
                        let is_active = self.active_tab == Some(index);
                        let tab = &mut self.tabs[index];
                        tab.session = Some(*session);
                        tab.channel = Some(channel);
                        tab.status = TabStatus::Connected;
                        if is_active {
                            self.focus_terminal = true;
                        }
                    } else {
                        let _ = channel.close();
                        self.spawn_session_close(*session);
                    }
                }
                UiMessage::ConnectFailed { tab_id, error } => {
                    if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
                        tab.status = TabStatus::Failed(error);
                        tab.channel = None;
                        tab.session = None;
                    }
                    self.cancel_prompts_for(tab_id);
                }
            }
        }
    }

    fn poll_shell_events(&mut self) {
        let mut sessions_to_close = Vec::new();
        for tab in &mut self.tabs {
            if tab.channel.is_none() {
                continue;
            }
            let mut events = Vec::new();
            if let Some(channel) = tab.channel.as_mut() {
                while let Some(event) = channel.try_next_event() {
                    events.push(event);
                    if events.len() >= 512 {
                        break;
                    }
                }
            }
            let mut terminated = false;
            for event in events {
                match event {
                    ShellEvent::Output(bytes) | ShellEvent::ErrorOutput(bytes) => {
                        tab.terminal.process(&bytes);
                    }
                    ShellEvent::Closed => {
                        tab.status = TabStatus::Closed;
                        terminated = true;
                        break;
                    }
                    ShellEvent::Failed(error) => {
                        tab.status = TabStatus::Failed(error.to_string());
                        terminated = true;
                        break;
                    }
                }
            }
            if terminated {
                tab.channel = None;
                if let Some(session) = tab.session.take() {
                    sessions_to_close.push(session);
                }
            }
        }
        for session in sessions_to_close {
            self.spawn_session_close(session);
        }
    }

    fn poll_prompt_requests(&mut self) {
        while let Ok(prompt) = self.prompt_rx.try_recv() {
            if self.tabs.iter().any(|tab| tab.id == prompt.connection_id) {
                self.prompt_queue.push(prompt);
            } else {
                prompt.cancel();
            }
        }
        self.activate_next_prompt();
    }

    fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        self.prompt_queue.cancel_all();
        if let Some(dialog) = self.active_prompt.take() {
            dialog.pending.cancel();
        }
        for tab in &mut self.tabs {
            if let Some(channel) = &tab.channel {
                let _ = channel.close();
            }
            tab.channel = None;
            tab.session = None;
        }
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_background();
        }
    }

    fn show_toolbar(&mut self, ctx: &egui::Context) {
        let has_tab = self.active_tab.is_some();
        let can_paste = self
            .active_tab
            .and_then(|index| self.tabs.get(index))
            .is_some_and(|tab| tab.status.is_connected() && tab.channel.is_some());
        let mut copy_clicked = false;
        let mut paste_clicked = false;
        let mut toggle_settings = false;

        egui::TopBottomPanel::top("rovik_toolbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Rovik").strong().size(18.0));
                ui.separator();
                if ui
                    .add_enabled(has_tab, egui::Button::new("Copy"))
                    .on_hover_text("Copy visible terminal text")
                    .clicked()
                {
                    copy_clicked = true;
                }
                if ui
                    .add_enabled(can_paste, egui::Button::new("Paste"))
                    .on_hover_text("Paste clipboard into the active terminal")
                    .clicked()
                {
                    paste_clicked = true;
                }
                ui.separator();
                if ui
                    .add(egui::Button::selectable(self.show_settings, "Settings"))
                    .clicked()
                {
                    toggle_settings = true;
                }
            });
        });

        if toggle_settings {
            self.show_settings = !self.show_settings;
        }
        if copy_clicked {
            if let Some(index) = self.active_tab {
                if let Some(tab) = self.tabs.get(index) {
                    ctx.copy_text(tab.terminal.copy_text());
                }
            }
        }
        if paste_clicked {
            ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
            self.focus_terminal = true;
        }
    }

    fn show_hosts_panel(&mut self, ctx: &egui::Context) {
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
        let quick_connect = &mut self.quick_connect;
        let aliases = &self.aliases;
        let config_error = self.config_error.as_deref();
        let palette = &self.settings.palette;
        let mut action = None;

        egui::SidePanel::left("rovik_hosts")
            .resizable(true)
            .default_width(220.0)
            .width_range(160.0..=360.0)
            .show(ctx, |ui| {
                action = HostsPanel {
                    quick_connect,
                    aliases,
                    config_error,
                    pending_targets: &pending_targets,
                    active_targets: &active_targets,
                    palette,
                }
                .show(ui);
            });

        match action {
            Some(HostsAction::Connect(target)) => self.connect_tab(ctx, target),
            Some(HostsAction::Reload) => self.reload_config(),
            None => {}
        }
    }

    fn show_settings_panel(&mut self, ctx: &egui::Context) {
        if !self.show_settings {
            return;
        }
        let mut changed = false;
        egui::SidePanel::right("rovik_settings")
            .resizable(true)
            .default_width(280.0)
            .width_range(220.0..=420.0)
            .show(ctx, |ui| {
                changed = settings_panel(ui, &mut self.settings);
            });
        if changed {
            self.theme_dirty = true;
            ctx.request_repaint();
        }
    }

    fn show_status_bar(&self, ctx: &egui::Context) {
        let palette = &self.settings.palette;
        egui::TopBottomPanel::bottom("rovik_status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                let Some(index) = self.active_tab else {
                    ui.label("No active tab");
                    return;
                };
                let Some(tab) = self.tabs.get(index) else {
                    ui.label("No active tab");
                    return;
                };
                match &tab.status {
                    TabStatus::Connecting => {
                        ui.colored_label(
                            palette.warn_color(),
                            format!("Connecting to {}...", tab.target),
                        );
                    }
                    TabStatus::Connected => {
                        ui.colored_label(
                            palette.accent_color(),
                            format!("Connected: {}", tab.target),
                        );
                    }
                    TabStatus::Closed => {
                        ui.label(format!("Closed: {}", tab.target));
                    }
                    TabStatus::Failed(error) => {
                        ui.colored_label(
                            palette.danger_color(),
                            format!("Failed: {} — {}", tab.target, error),
                        );
                    }
                }
                ui.separator();
                ui.label(format!("{}x{}", tab.terminal.cols(), tab.terminal.rows()));
            });
        });
    }

    fn show_central_panel(
        &mut self,
        ctx: &egui::Context,
        session_to_close: &mut Option<SshSession>,
    ) {
        let mut select_index = None;
        let mut close_index = None;

        egui::CentralPanel::default().show(ctx, |ui| {
            if !self.tabs.is_empty() {
                egui::ScrollArea::horizontal()
                    .id_salt("rovik_tab_bar")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (index, tab) in self.tabs.iter().enumerate() {
                                let active = self.active_tab == Some(index);
                                let title = format!("{} · {}", tab.target, tab.status.label());
                                let hover = match &tab.status {
                                    TabStatus::Connecting => "Connecting".to_owned(),
                                    TabStatus::Connected => "Connected".to_owned(),
                                    TabStatus::Closed => "Closed".to_owned(),
                                    TabStatus::Failed(error) => format!("Failed: {error}"),
                                };
                                ui.push_id(tab.id, |ui| {
                                    if ui
                                        .add(egui::Button::selectable(active, title))
                                        .on_hover_text(hover)
                                        .clicked()
                                    {
                                        select_index = Some(index);
                                    }
                                    if ui.small_button("×").on_hover_text("Close tab").clicked() {
                                        close_index = Some(index);
                                    }
                                });
                            }
                        });
                    });
            }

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
            if let Some(index) = self.active_tab {
                if index >= self.tabs.len() {
                    self.active_tab = None;
                }
            }

            let Some(index) = self.active_tab else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("No open terminal tabs. Pick a host or use quick connect.")
                            .color(self.settings.palette.text_color().gamma_multiply(0.7)),
                    );
                });
                return;
            };

            let tab = &mut self.tabs[index];
            match &tab.status {
                TabStatus::Connecting => {
                    ui.centered_and_justified(|ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(format!("Connecting to {}...", tab.target));
                        });
                    });
                }
                _ => {
                    let accepts_input = tab.status.is_connected() && tab.channel.is_some();
                    let config = TerminalViewConfig {
                        palette: &self.settings.palette,
                        font_size: self.settings.font_size,
                        line_height: self.settings.line_height,
                        cursor_style: self.settings.cursor_style,
                        cursor_blink: self.settings.cursor_blink,
                        accepts_input,
                        request_focus: self.focus_terminal,
                    };
                    let response = terminal_view(ui, &mut tab.terminal, &config);
                    self.focus_terminal = false;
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
                                *session_to_close = tab.session.take();
                            }
                        }
                    }
                    if response.copy_requested {
                        ctx.copy_text(tab.terminal.copy_text());
                    }
                }
            }
        });
    }

    fn show_prompt_dialog(&mut self, ctx: &egui::Context) {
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

impl eframe::App for RovikApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_connection_messages();
        self.poll_shell_events();
        self.poll_prompt_requests();
        if self.theme_dirty {
            apply_theme(ctx, &self.settings);
            self.theme_dirty = false;
        }

        self.show_toolbar(ctx);
        self.show_hosts_panel(ctx);
        self.show_settings_panel(ctx);
        self.show_status_bar(ctx);

        let mut session_to_close = None;
        self.show_central_panel(ctx, &mut session_to_close);
        if let Some(session) = session_to_close {
            self.spawn_session_close(session);
        }
        self.show_prompt_dialog(ctx);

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_last_tab_leaves_no_active_tab() {
        assert_eq!(next_active_after_close(Some(0), 0, 1), None);
        assert_eq!(next_active_after_close(None, 0, 1), None);
    }

    #[test]
    fn closing_before_active_shifts_active_left() {
        assert_eq!(next_active_after_close(Some(2), 0, 3), Some(1));
        assert_eq!(next_active_after_close(Some(1), 0, 2), Some(0));
        assert_eq!(next_active_after_close(Some(3), 1, 5), Some(2));
    }

    #[test]
    fn closing_after_active_keeps_active_index() {
        assert_eq!(next_active_after_close(Some(0), 2, 3), Some(0));
        assert_eq!(next_active_after_close(Some(1), 3, 5), Some(1));
    }

    #[test]
    fn closing_active_tab_prefers_same_slot_then_previous() {
        assert_eq!(next_active_after_close(Some(1), 1, 3), Some(1));
        assert_eq!(next_active_after_close(Some(2), 2, 3), Some(1));
        assert_eq!(next_active_after_close(Some(0), 0, 2), Some(0));
        assert_eq!(next_active_after_close(Some(1), 1, 2), Some(0));
    }

    #[test]
    fn closing_background_tab_without_active_keeps_none() {
        assert_eq!(next_active_after_close(None, 1, 4), None);
    }
}
