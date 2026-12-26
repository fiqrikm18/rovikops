//! Modal prompt dialogs and the bridge between SSH worker callbacks and the UI.
//!
//! `PromptBridge` is handed to `rovik-ssh` prompt callbacks. Each callback
//! sends a [`PendingPrompt`] with a reply channel to the UI thread and blocks
//! until the modal dialog or a cancellation path answers it. The queue and
//! ownership helpers are pure state so they can be tested without a window.

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc;

use eframe::egui::{self, Align, Id, Key, Layout, Modal, RichText, TextEdit};
use rovik_ssh::{
    HostKeyConfirmationHandler, KeyboardInteractiveChallenge, KeyboardInteractiveHandler,
    PassphrasePrompt, PasswordPrompt, UnknownHostKey,
};

use crate::theme::Palette;

/// What the UI needs to ask the user.
#[derive(Clone, Debug)]
pub(crate) enum PromptKind {
    Password {
        user: String,
        host: String,
    },
    Passphrase {
        path: PathBuf,
    },
    HostKey(UnknownHostKey),
    KeyboardInteractive {
        challenge: KeyboardInteractiveChallenge,
        jump: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PromptReply {
    Password(String),
    Answers(Vec<String>),
    HostKeyDecision(bool),
    Cancelled,
}

/// A prompt waiting for the dialog, tagged with the connection that asked.
pub(crate) struct PendingPrompt {
    pub(crate) connection_id: u64,
    pub(crate) kind: PromptKind,
    pub(crate) reply_sender: mpsc::Sender<PromptReply>,
}

fn cancellation_reply(kind: &PromptKind) -> PromptReply {
    match kind {
        PromptKind::HostKey(_) => PromptReply::HostKeyDecision(false),
        _ => PromptReply::Cancelled,
    }
}

impl PendingPrompt {
    pub(crate) fn belongs_to(&self, connection_id: u64) -> bool {
        self.connection_id == connection_id
    }

    pub(crate) fn reply(self, reply: PromptReply) {
        let _ = self.reply_sender.send(reply);
    }

    pub(crate) fn cancel(self) {
        let reply = cancellation_reply(&self.kind);
        let _ = self.reply_sender.send(reply);
    }
}

fn interrupted(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::Interrupted, message)
}

fn unexpected_reply(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Cloneable prompt handler factory bound to one connection.
#[derive(Clone)]
pub(crate) struct PromptBridge {
    sender: mpsc::Sender<PendingPrompt>,
    connection_id: u64,
    ctx: egui::Context,
}

impl PromptBridge {
    pub(crate) fn new(
        sender: mpsc::Sender<PendingPrompt>,
        connection_id: u64,
        ctx: egui::Context,
    ) -> Self {
        Self {
            sender,
            connection_id,
            ctx,
        }
    }

    fn request(&self, kind: PromptKind) -> io::Result<PromptReply> {
        let (reply_sender, reply_receiver) = mpsc::channel();
        self.sender
            .send(PendingPrompt {
                connection_id: self.connection_id,
                kind,
                reply_sender,
            })
            .map_err(|_| interrupted("prompt channel disconnected"))?;
        self.ctx.request_repaint();
        reply_receiver
            .recv()
            .map_err(|_| interrupted("prompt was cancelled"))
    }

    pub(crate) fn password_prompt(&self) -> PasswordPrompt {
        let bridge = self.clone();
        Arc::new(move |user: &str, host: &str| {
            let reply = bridge.request(PromptKind::Password {
                user: user.to_owned(),
                host: host.to_owned(),
            })?;
            match reply {
                PromptReply::Password(password) => Ok(password),
                PromptReply::Cancelled => Err(interrupted("password prompt cancelled")),
                _ => Err(unexpected_reply("unexpected reply to password prompt")),
            }
        })
    }

    pub(crate) fn passphrase_prompt(&self) -> PassphrasePrompt {
        let bridge = self.clone();
        Arc::new(move |path: &Path| {
            let reply = bridge.request(PromptKind::Passphrase {
                path: path.to_path_buf(),
            })?;
            match reply {
                PromptReply::Password(passphrase) => Ok(passphrase),
                PromptReply::Cancelled => Err(interrupted("passphrase prompt cancelled")),
                _ => Err(unexpected_reply("unexpected reply to passphrase prompt")),
            }
        })
    }

    pub(crate) fn keyboard_interactive_handler(&self, jump: bool) -> KeyboardInteractiveHandler {
        let bridge = self.clone();
        Arc::new(move |challenge: &KeyboardInteractiveChallenge| {
            let reply = bridge.request(PromptKind::KeyboardInteractive {
                challenge: challenge.clone(),
                jump,
            })?;
            match reply {
                PromptReply::Answers(answers) => Ok(answers),
                PromptReply::Cancelled => Err(interrupted("keyboard-interactive prompt cancelled")),
                _ => Err(unexpected_reply(
                    "unexpected reply to keyboard-interactive prompt",
                )),
            }
        })
    }

    pub(crate) fn host_key_confirmation_handler(&self) -> HostKeyConfirmationHandler {
        let bridge = self.clone();
        Arc::new(move |key: &UnknownHostKey| {
            match bridge.request(PromptKind::HostKey(key.clone())) {
                Ok(PromptReply::HostKeyDecision(trusted)) => Ok(trusted),
                Ok(PromptReply::Cancelled) | Err(_) => Ok(false),
                Ok(_) => Err(unexpected_reply("unexpected reply to host-key prompt")),
            }
        })
    }
}

/// FIFO queue of prompts waiting for the single active dialog.
#[derive(Default)]
pub(crate) struct PromptQueue {
    pending: VecDeque<PendingPrompt>,
}

impl PromptQueue {
    pub(crate) fn push(&mut self, prompt: PendingPrompt) {
        self.pending.push_back(prompt);
    }

    pub(crate) fn pop(&mut self) -> Option<PendingPrompt> {
        self.pending.pop_front()
    }

    /// Cancel every queued prompt owned by `connection_id`, keeping the rest.
    pub(crate) fn cancel_connection(&mut self, connection_id: u64) {
        let mut kept = VecDeque::new();
        while let Some(prompt) = self.pending.pop_front() {
            if prompt.belongs_to(connection_id) {
                prompt.cancel();
            } else {
                kept.push_back(prompt);
            }
        }
        self.pending = kept;
    }

    pub(crate) fn cancel_all(&mut self) {
        while let Some(prompt) = self.pending.pop_front() {
            prompt.cancel();
        }
    }
}

/// Result of showing the active prompt dialog for one frame.
pub(crate) enum PromptOutcome {
    Pending,
    Reply(PromptReply),
}

/// UI state owned while a prompt dialog is on screen.
pub(crate) struct PromptDialogState {
    pub(crate) pending: PendingPrompt,
    pub(crate) secret: String,
    pub(crate) answers: Vec<String>,
    pub(crate) focus_requested: bool,
}

impl PromptDialogState {
    pub(crate) fn new(pending: PendingPrompt) -> Self {
        let answer_count = match &pending.kind {
            PromptKind::KeyboardInteractive { challenge, .. } => challenge.prompts.len(),
            _ => 0,
        };
        Self {
            pending,
            secret: String::new(),
            answers: vec![String::new(); answer_count],
            focus_requested: false,
        }
    }

    /// Render the modal dialog and report a reply once the user commits or cancels.
    ///
    /// The caller is responsible for forwarding a returned [`PromptReply`] to
    /// `pending.reply(...)` or `pending.cancel()`. Backdrop clicks and Escape
    /// produce a cancellation reply for the prompt kind.
    pub(crate) fn show(&mut self, ctx: &egui::Context, palette: &Palette) -> PromptOutcome {
        let PromptDialogState {
            pending,
            secret,
            answers,
            focus_requested,
        } = self;
        if let PromptKind::KeyboardInteractive { challenge, .. } = &pending.kind {
            if answers.len() != challenge.prompts.len() {
                answers.resize(challenge.prompts.len(), String::new());
            }
        }

        let mut submitted: Option<PromptReply> = None;
        let mut cancelled = false;
        let accent = palette.accent_color();
        let warn = palette.warn_color();
        let danger = palette.danger_color();
        let modal = Modal::new(Id::new("rovik_prompt_dialog")).show(ctx, |ui| {
            ui.set_min_width(380.0);
            ui.set_max_width(520.0);
            match &pending.kind {
                PromptKind::Password { user, host } => {
                    ui.heading("Password required");
                    ui.label(format!("Enter the password for {user}@{host}."));
                    ui.add_space(6.0);
                    let response = ui.add(
                        TextEdit::singleline(secret)
                            .password(true)
                            .hint_text("Password")
                            .desired_width(f32::INFINITY),
                    );
                    if !*focus_requested {
                        response.request_focus();
                        *focus_requested = true;
                    }
                    let enter = ui.input(|input| input.key_pressed(Key::Enter));
                    let enter_submit =
                        enter && (response.has_focus() || response.lost_focus());
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new("Connect").fill(accent))
                            .clicked()
                            || enter_submit
                        {
                            submitted = Some(PromptReply::Password(secret.clone()));
                        }
                        if ui.button("Cancel").clicked() {
                            cancelled = true;
                        }
                    });
                }
                PromptKind::Passphrase { path } => {
                    ui.heading("Passphrase required");
                    ui.label(format!(
                        "Enter the passphrase for {}.",
                        path.display()
                    ));
                    ui.add_space(6.0);
                    let response = ui.add(
                        TextEdit::singleline(secret)
                            .password(true)
                            .hint_text("Passphrase")
                            .desired_width(f32::INFINITY),
                    );
                    if !*focus_requested {
                        response.request_focus();
                        *focus_requested = true;
                    }
                    let enter = ui.input(|input| input.key_pressed(Key::Enter));
                    let enter_submit =
                        enter && (response.has_focus() || response.lost_focus());
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new("Unlock").fill(accent))
                            .clicked()
                            || enter_submit
                        {
                            submitted = Some(PromptReply::Password(secret.clone()));
                        }
                        if ui.button("Cancel").clicked() {
                            cancelled = true;
                        }
                    });
                }
                PromptKind::HostKey(key) => {
                    ui.heading(RichText::new("Unknown host key").color(warn));
                    ui.label(format!("Host: {}:{}", key.host, key.port));
                    ui.label(format!("Algorithm: {}", key.algorithm));
                    ui.label(
                        RichText::new(format!("Fingerprint: {}", key.fingerprint)).monospace(),
                    );
                    ui.add_space(6.0);
                    ui.colored_label(
                        danger,
                        "This host is not recorded in known_hosts. Verify the fingerprint before trusting it.",
                    );
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Trust and connect").clicked() {
                            submitted = Some(PromptReply::HostKeyDecision(true));
                        }
                        if ui.button("Reject").clicked() {
                            submitted = Some(PromptReply::HostKeyDecision(false));
                        }
                    });
                }
                PromptKind::KeyboardInteractive { challenge, jump } => {
                    let title = if *jump {
                        "Keyboard-interactive authentication (jump host)"
                    } else {
                        "Keyboard-interactive authentication"
                    };
                    ui.heading(title);
                    if !challenge.name.is_empty() {
                        ui.label(RichText::new(&challenge.name).strong());
                    }
                    if !challenge.instructions.is_empty() {
                        ui.label(&challenge.instructions);
                    }
                    ui.add_space(6.0);
                    let prompt_count = challenge.prompts.len();
                    let mut enter_submit = false;
                    for (index, prompt) in challenge.prompts.iter().enumerate() {
                        let label = if prompt.prompt.is_empty() {
                            format!("Response {}", index + 1)
                        } else {
                            prompt.prompt.clone()
                        };
                        ui.label(label);
                        let response = ui.add(
                            TextEdit::singleline(&mut answers[index])
                                .password(!prompt.echo)
                                .hint_text("Response")
                                .desired_width(f32::INFINITY),
                        );
                        if index == 0 && !*focus_requested {
                            response.request_focus();
                            *focus_requested = true;
                        }
                        if index + 1 == prompt_count {
                            let enter = ui.input(|input| input.key_pressed(Key::Enter));
                            enter_submit =
                                enter && (response.has_focus() || response.lost_focus());
                        }
                    }
                    if prompt_count == 0 {
                        enter_submit = ui.input(|input| input.key_pressed(Key::Enter));
                    }
                    ui.add_space(8.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new("Continue").fill(accent))
                            .clicked()
                            || enter_submit
                        {
                            submitted = Some(PromptReply::Answers(answers.clone()));
                        }
                        if ui.button("Cancel").clicked() {
                            cancelled = true;
                        }
                    });
                }
            }
        });

        if let Some(reply) = submitted {
            return PromptOutcome::Reply(reply);
        }
        if cancelled || modal.should_close() {
            return PromptOutcome::Reply(cancellation_reply(&pending.kind));
        }
        PromptOutcome::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rovik_ssh::AuthPrompt;
    use std::time::Duration;

    fn auth_prompt(prompt: &str, echo: bool) -> AuthPrompt {
        AuthPrompt {
            prompt: prompt.to_owned(),
            echo,
        }
    }

    fn password_kind() -> PromptKind {
        PromptKind::Password {
            user: "alice".to_owned(),
            host: "example.test".to_owned(),
        }
    }

    fn passphrase_kind() -> PromptKind {
        PromptKind::Passphrase {
            path: PathBuf::from("/home/alice/.ssh/id_ed25519"),
        }
    }

    fn host_key_kind() -> PromptKind {
        PromptKind::HostKey(UnknownHostKey {
            host: "example.test".to_owned(),
            port: 2222,
            algorithm: "ssh-ed25519".to_owned(),
            fingerprint: "SHA256:abcdef".to_owned(),
        })
    }

    fn kbi_kind(jump: bool) -> PromptKind {
        PromptKind::KeyboardInteractive {
            challenge: KeyboardInteractiveChallenge {
                name: "OTP".to_owned(),
                instructions: "Enter the one-time code".to_owned(),
                prompts: vec![auth_prompt("Code: ", false)],
            },
            jump,
        }
    }

    fn raw_pending(
        connection_id: u64,
        kind: PromptKind,
    ) -> (PendingPrompt, mpsc::Receiver<PromptReply>) {
        let (sender, receiver) = mpsc::channel();
        (
            PendingPrompt {
                connection_id,
                kind,
                reply_sender: sender,
            },
            receiver,
        )
    }

    #[test]
    fn bridge_password_prompt_round_trips_through_ui_channel() {
        let (sender, receiver) = mpsc::channel();
        let bridge = PromptBridge::new(sender, 7, egui::Context::default());
        let prompt = bridge.password_prompt();
        let worker = std::thread::spawn(move || prompt("alice", "example.test"));
        let pending = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("prompt delivered");
        assert_eq!(pending.connection_id, 7);
        match &pending.kind {
            PromptKind::Password { user, host } => {
                assert_eq!(user, "alice");
                assert_eq!(host, "example.test");
            }
            _ => panic!("expected password prompt"),
        }
        pending.reply(PromptReply::Password("hunter2".to_owned()));
        assert_eq!(worker.join().expect("worker").expect("reply"), "hunter2");
    }

    #[test]
    fn bridge_passphrase_and_keyboard_interactive_round_trip() {
        let (sender, receiver) = mpsc::channel();
        let bridge = PromptBridge::new(sender, 3, egui::Context::default());

        let passphrase = bridge.passphrase_prompt();
        let worker =
            std::thread::spawn(move || passphrase(Path::new("/home/alice/.ssh/id_ed25519")));
        let pending = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("prompt");
        match &pending.kind {
            PromptKind::Passphrase { path } => {
                assert_eq!(path, Path::new("/home/alice/.ssh/id_ed25519"));
            }
            _ => panic!("expected passphrase prompt"),
        }
        pending.reply(PromptReply::Password("key-secret".to_owned()));
        assert_eq!(worker.join().expect("worker").expect("reply"), "key-secret");

        let kbi = bridge.keyboard_interactive_handler(true);
        let challenge = KeyboardInteractiveChallenge {
            name: "OTP".to_owned(),
            instructions: String::new(),
            prompts: vec![auth_prompt("Code: ", false)],
        };
        let worker = std::thread::spawn(move || kbi(&challenge));
        let pending = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("prompt");
        match &pending.kind {
            PromptKind::KeyboardInteractive {
                challenge, jump, ..
            } => {
                assert!(*jump);
                assert_eq!(challenge.prompts.len(), 1);
            }
            _ => panic!("expected keyboard-interactive prompt"),
        }
        pending.reply(PromptReply::Answers(vec!["123456".to_owned()]));
        assert_eq!(
            worker.join().expect("worker").expect("reply"),
            vec!["123456".to_owned()]
        );
    }

    #[test]
    fn cancelled_text_prompts_fail_with_interrupted_and_host_keys_reject() {
        let (sender, receiver) = mpsc::channel();
        let bridge = PromptBridge::new(sender, 1, egui::Context::default());

        let prompt = bridge.password_prompt();
        let worker = std::thread::spawn(move || prompt("alice", "example.test"));
        let pending = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("prompt");
        pending.cancel();
        let error = worker.join().expect("worker").expect_err("cancelled");
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);

        let handler = bridge.host_key_confirmation_handler();
        let key = UnknownHostKey {
            host: "example.test".to_owned(),
            port: 22,
            algorithm: "ssh-ed25519".to_owned(),
            fingerprint: "SHA256:abcdef".to_owned(),
        };
        let worker = std::thread::spawn(move || handler(&key));
        let pending = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("prompt");
        assert!(matches!(pending.kind, PromptKind::HostKey(_)));
        pending.cancel();
        assert!(!worker.join().expect("worker").expect("reply"));
    }

    #[test]
    fn host_key_confirmation_accepts_trust_and_rejects_disconnect() {
        let (sender, receiver) = mpsc::channel();
        let bridge = PromptBridge::new(sender, 1, egui::Context::default());
        let key = UnknownHostKey {
            host: "example.test".to_owned(),
            port: 22,
            algorithm: "ssh-ed25519".to_owned(),
            fingerprint: "SHA256:abcdef".to_owned(),
        };

        let handler = bridge.host_key_confirmation_handler();
        let key_for_worker = key.clone();
        let worker = std::thread::spawn(move || handler(&key_for_worker));
        let pending = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("prompt");
        pending.reply(PromptReply::HostKeyDecision(true));
        assert!(worker.join().expect("worker").expect("reply"));

        let handler = bridge.host_key_confirmation_handler();
        let worker = std::thread::spawn(move || handler(&key));
        let pending = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("prompt");
        drop(pending);
        assert!(!worker.join().expect("worker").expect("reply"));
    }

    #[test]
    fn disconnected_prompt_channel_fails_text_prompts() {
        let (sender, receiver) = mpsc::channel();
        let bridge = PromptBridge::new(sender, 1, egui::Context::default());
        let prompt = bridge.password_prompt();
        let worker = std::thread::spawn(move || prompt("alice", "example.test"));
        let pending = receiver
            .recv_timeout(Duration::from_secs(2))
            .expect("prompt");
        drop(pending);
        let error = worker.join().expect("worker").expect_err("disconnected");
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);

        drop(receiver);
        let prompt = bridge.password_prompt();
        let error = prompt("alice", "example.test").expect_err("closed channel");
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn prompt_queue_cancels_only_prompts_owned_by_connection() {
        let (first, first_rx) = raw_pending(1, password_kind());
        let (second, second_rx) = raw_pending(2, host_key_kind());
        let (third, third_rx) = raw_pending(1, passphrase_kind());
        let mut queue = PromptQueue::default();
        queue.push(first);
        queue.push(second);
        queue.push(third);

        queue.cancel_connection(1);
        assert_eq!(
            first_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("first"),
            PromptReply::Cancelled
        );
        assert_eq!(
            third_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("third"),
            PromptReply::Cancelled
        );
        assert!(second_rx.try_recv().is_err());

        let kept = queue.pop().expect("second prompt kept");
        assert!(kept.belongs_to(2));
        kept.reply(PromptReply::HostKeyDecision(true));
        assert_eq!(
            second_rx
                .recv_timeout(Duration::from_secs(2))
                .expect("second"),
            PromptReply::HostKeyDecision(true)
        );
        assert!(queue.pop().is_none());
    }

    #[test]
    fn prompt_queue_cancel_all_clears_queue_and_cancels_by_kind() {
        let (text, text_rx) = raw_pending(5, password_kind());
        let (host, host_rx) = raw_pending(5, host_key_kind());
        let mut queue = PromptQueue::default();
        queue.push(text);
        queue.push(host);
        queue.cancel_all();
        assert_eq!(
            text_rx.recv_timeout(Duration::from_secs(2)).expect("text"),
            PromptReply::Cancelled
        );
        assert_eq!(
            host_rx.recv_timeout(Duration::from_secs(2)).expect("host"),
            PromptReply::HostKeyDecision(false)
        );
        assert!(queue.pop().is_none());
    }

    #[test]
    fn dialog_state_initializes_secret_answers_and_focus() {
        let (pending, _rx) = raw_pending(1, kbi_kind(false));
        let state = PromptDialogState::new(pending);
        assert_eq!(state.answers.len(), 1);
        assert!(state.secret.is_empty());
        assert!(!state.focus_requested);

        let (pending, _rx) = raw_pending(2, password_kind());
        let state = PromptDialogState::new(pending);
        assert!(state.answers.is_empty());
    }
}
