//! SSH worker prompt bridge and FIFO prompt queue.

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc;

use eframe::egui;
use rovik_ssh::{
    HostKeyConfirmationHandler, KeyboardInteractiveChallenge, KeyboardInteractiveHandler,
    PassphrasePrompt, PasswordPrompt, UnknownHostKey,
};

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

pub(super) fn cancellation_reply(kind: &PromptKind) -> PromptReply {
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
