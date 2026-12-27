//! SSH connection tasks, tab lifecycle, prompts, and shell event polling.

use std::time::Duration;

use eframe::egui;
use rovik_ssh::{ConnectOptions, ShellChannel, ShellEvent, SshSession};

use crate::prompt_dialog::{PromptBridge, PromptDialogState};
use crate::terminal::{DEFAULT_COLS, DEFAULT_ROWS, TerminalState};

use super::RovikApp;
use super::tabs::{Tab, TabStatus, UiMessage, next_active_after_close};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const AUTH_TIMEOUT: Duration = Duration::from_secs(120);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
const KEEPALIVE_MAX: usize = 3;
const TERMINAL_TERM: &str = "xterm-256color";
pub(super) const MESSAGE_POLL_INTERVAL: Duration = Duration::from_millis(16);

impl RovikApp {
    pub(super) fn connect_tab(&mut self, ctx: &egui::Context, target: String) {
        let target = target.trim().to_owned();
        if target.is_empty() {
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
        let new_index = self.tabs.len() - 1;
        match &mut self.workspace_split {
            None => {
                self.active_tab = Some(new_index);
            }
            Some(split) => {
                split.left_tab = Some(new_index);
            }
        }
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

    pub(super) fn spawn_session_close(&self, session: SshSession) {
        if let Some(runtime) = &self.runtime {
            runtime.spawn(async move {
                let _ = session.close().await;
            });
        }
    }

    pub(super) fn activate_next_prompt(&mut self) {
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

    pub(super) fn close_tab(&mut self, index: usize) {
        let len = self.tabs.len();
        if index >= len {
            return;
        }
        let active = self.active_tab;
        let closed = self.tabs.remove(index);
        self.active_tab = next_active_after_close(active, index, len);
        // Keep split pane references valid: drop the pane that showed the
        // closed tab and shift pane indices that pointed past it.
        if let Some(split) = &mut self.workspace_split {
            for slot in [&mut split.left_tab, &mut split.right_tab] {
                if let Some(i) = *slot {
                    if i == index {
                        *slot = None;
                    } else if i > index {
                        *slot = Some(i - 1);
                    }
                }
            }
            // If both panes are empty, unsplit.
            if split.left_tab.is_none() && split.right_tab.is_none() {
                self.workspace_split = None;
            }
        }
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

    pub(super) fn poll_connection_messages(&mut self) {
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

    pub(super) fn poll_shell_events(&mut self) {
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

    pub(super) fn poll_prompt_requests(&mut self) {
        while let Ok(prompt) = self.prompt_rx.try_recv() {
            if self.tabs.iter().any(|tab| tab.id == prompt.connection_id) {
                self.prompt_queue.push(prompt);
            } else {
                prompt.cancel();
            }
        }
        self.activate_next_prompt();
    }

    pub(super) fn shutdown(&mut self) {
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
}
