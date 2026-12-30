//! The tokio ↔ iced bridge for SSH terminals and authentication prompts.
//!
//! Every terminal pane owns one bridge subscription, keyed by a GUI-assigned
//! id. The subscription stream connects with [`SshSession`], opens a
//! [`ShellChannel`], and forwards shell events to the UI as [`BridgeEvent`]s
//! while forwarding [`TerminalCommand`]s back to the channel. Connection
//! options are handed to the stream through [`register_options`] before the
//! subscription becomes active.
//!
//! `rovik-ssh` runs its prompt handlers on blocking worker threads, so the
//! handlers here block on a `std` channel while the UI answers modals through
//! [`answer_prompt`]. The same mechanism serves terminal connections and
//! Test Connection, which has no subscription of its own.

use std::collections::HashMap;
use std::io;
use std::path::Path;
use std::sync::Arc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, mpsc as std_mpsc};
use std::time::Duration;

use iced::Subscription;
use iced::futures;
use iced::futures::FutureExt;
use iced::futures::SinkExt;
use iced::futures::StreamExt;
use iced::futures::channel::mpsc;
use iced::stream;

use rovik_ssh::{
    AuthMethod, ConnectOptions, HostKeyConfirmationHandler, KeyboardInteractiveChallenge,
    KeyboardInteractiveHandler, PassphrasePrompt, PasswordPrompt, ShellEvent, SshConfig,
    SshSession, UnknownHostKey,
};
use rovik_store::{AuthMode, Connection};

use crate::terminal::TERM;

/// Commands sent from the UI to one terminal's bridge stream.
#[derive(Debug)]
pub enum TerminalCommand {
    /// Bytes for the remote shell's standard input.
    Input(Vec<u8>),
    /// A PTY window change.
    Resize(u16, u16),
    /// Close the shell channel.
    Close,
}

/// Events one terminal's bridge stream sends to the UI.
#[derive(Clone, Debug)]
pub enum BridgeEvent {
    /// The command channel for this terminal, sent once before any other
    /// event. The UI stores the sender and drives input, resize, and close.
    Ready(mpsc::UnboundedSender<TerminalCommand>),
    /// The session connected and the PTY-backed shell channel opened.
    Opened,
    /// Standard output bytes from the remote shell.
    Output(Vec<u8>),
    /// Extended-data bytes, normally standard error.
    ErrorOutput(Vec<u8>),
    /// The shell channel ended, locally or remotely.
    Closed,
    /// Connecting, opening the PTY, or a channel operation failed.
    Failed(String),
}

/// One field of a keyboard-interactive challenge, as shown to the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptField {
    /// Prompt text sent by the server.
    pub text: String,
    /// Whether the response is echoed back.
    pub echo: bool,
}

/// A keyboard-interactive challenge, decoupled from `rovik-ssh` types.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KbdChallenge {
    /// Challenge name; empty when the server omits it.
    pub name: String,
    /// Server instructions; empty when absent.
    pub instructions: String,
    /// Prompts to answer, in order.
    pub prompts: Vec<PromptField>,
}

impl From<&KeyboardInteractiveChallenge> for KbdChallenge {
    fn from(challenge: &KeyboardInteractiveChallenge) -> Self {
        Self {
            name: challenge.name.clone(),
            instructions: challenge.instructions.clone(),
            prompts: challenge
                .prompts
                .iter()
                .map(|prompt| PromptField {
                    text: prompt.prompt.clone(),
                    echo: prompt.echo,
                })
                .collect(),
        }
    }
}

/// What a prompt is asking for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptKind {
    /// Account password for `user@host`.
    Password { user: String, host: String },
    /// Passphrase protecting an encrypted private key.
    Passphrase { path: String },
    /// Server-driven keyboard-interactive challenge.
    KeyboardInteractive { challenge: KbdChallenge },
    /// Approval for a server key missing from `known_hosts`.
    HostKey {
        /// Host name or address.
        host: String,
        /// TCP port.
        port: u16,
        /// Key algorithm name.
        algorithm: String,
        /// OpenSSH SHA256 fingerprint.
        fingerprint: String,
    },
}

/// A prompt request delivered to the UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptRequest {
    /// Unique id; answers are matched by it.
    pub id: u64,
    /// What is being asked.
    pub kind: PromptKind,
    /// The window that started the connection and should show the dialog.
    pub route: iced::window::Id,
}

/// The UI's answer to a prompt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptAnswer {
    /// One text response (password or passphrase).
    Text(String),
    /// One response per keyboard-interactive prompt, in order.
    Lines(Vec<String>),
    /// Trust the unknown host key.
    Accept,
    /// Reject the unknown host key.
    Reject,
    /// The user cancelled; the connection attempt fails.
    Cancel,
}

struct PromptHub {
    tx: mpsc::UnboundedSender<PromptRequest>,
    receiver: Mutex<Option<mpsc::UnboundedReceiver<PromptRequest>>>,
}

static PROMPT_HUB: OnceLock<PromptHub> = OnceLock::new();
static PROMPT_REPLIES: OnceLock<Mutex<HashMap<u64, std_mpsc::Sender<PromptAnswer>>>> =
    OnceLock::new();
static NEXT_PROMPT_ID: AtomicU64 = AtomicU64::new(1);
static PENDING_OPTIONS: OnceLock<Mutex<HashMap<u64, ConnectOptions>>> = OnceLock::new();
static SSH_CONFIG: OnceLock<Result<SshConfig, String>> = OnceLock::new();

fn prompt_hub() -> &'static PromptHub {
    PROMPT_HUB.get_or_init(|| {
        let (tx, receiver) = mpsc::unbounded();
        PromptHub {
            tx,
            receiver: Mutex::new(Some(receiver)),
        }
    })
}

fn prompt_replies() -> &'static Mutex<HashMap<u64, std_mpsc::Sender<PromptAnswer>>> {
    PROMPT_REPLIES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pending_options() -> &'static Mutex<HashMap<u64, ConnectOptions>> {
    PENDING_OPTIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Register the connect options for a bridge key. The options must be
/// registered before the key's subscription becomes active; the subscription
/// takes them when it starts.
pub fn register_options(key: u64, options: ConnectOptions) {
    lock(pending_options()).insert(key, options);
}

fn take_options(key: u64) -> Option<ConnectOptions> {
    lock(pending_options()).remove(&key)
}

/// Deliver a prompt answer from the UI. Returns `false` when the id is no
/// longer pending (already answered, timed out, or cancelled).
pub fn answer_prompt(id: u64, answer: PromptAnswer) -> bool {
    match lock(prompt_replies()).remove(&id) {
        Some(sender) => sender.send(answer).is_ok(),
        None => false,
    }
}

/// Cancel every pending prompt so blocked workers wake up. Called when the
/// application exits; individual window closes rely on the timeout safety net.
pub fn cancel_all_prompts() {
    let pending: Vec<(u64, std_mpsc::Sender<PromptAnswer>)> =
        std::mem::take(&mut *lock(prompt_replies()))
            .into_iter()
            .collect();
    for (_, sender) in pending {
        let _ = sender.send(PromptAnswer::Cancel);
    }
}

fn cancelled() -> io::Error {
    io::Error::new(
        io::ErrorKind::Interrupted,
        "prompt was cancelled or timed out",
    )
}

/// Ask the UI a question and block the calling worker until it answers.
///
/// `rovik-ssh` runs handlers on dedicated blocking threads, so blocking here
/// is the contract, not a shortcut. A 10-minute ceiling guarantees a lost or
/// ignored prompt can never wedge authentication forever.
fn block_for_answer(kind: PromptKind, route: iced::window::Id) -> io::Result<PromptAnswer> {
    let id = NEXT_PROMPT_ID.fetch_add(1, Ordering::Relaxed);
    let (sender, receiver) = std_mpsc::channel();
    lock(prompt_replies()).insert(id, sender);
    let _ = prompt_hub()
        .tx
        .unbounded_send(PromptRequest { id, kind, route });
    match receiver.recv_timeout(Duration::from_secs(600)) {
        Ok(answer) => Ok(answer),
        Err(_) => {
            lock(prompt_replies()).remove(&id);
            Err(cancelled())
        }
    }
}

/// The subscription that delivers prompt requests to the UI.
///
/// It is created once: the builder takes the hub receiver on first run. Keep
/// it in the application's subscription batch for the whole session.
pub fn prompt_subscription() -> Subscription<PromptRequest> {
    Subscription::run(|| {
        let receiver = lock(&prompt_hub().receiver).take();
        let boxed: futures::stream::BoxStream<'static, PromptRequest> = match receiver {
            Some(receiver) => Box::pin(receiver),
            None => Box::pin(futures::stream::empty()),
        };
        boxed
    })
}

/// Build the prompt handler set for one connection attempt. Every prompt is
/// routed to `route`, the window that started the connection.
fn prompt_handlers(
    route: iced::window::Id,
) -> (
    PasswordPrompt,
    PassphrasePrompt,
    KeyboardInteractiveHandler,
    HostKeyConfirmationHandler,
) {
    let password: PasswordPrompt = Arc::new(move |user, host| {
        Ok(
            match block_for_answer(
                PromptKind::Password {
                    user: user.to_owned(),
                    host: host.to_owned(),
                },
                route,
            )? {
                PromptAnswer::Text(text) => text,
                _ => return Err(cancelled()),
            },
        )
    });
    let passphrase: PassphrasePrompt = Arc::new(move |path: &Path| {
        Ok(
            match block_for_answer(
                PromptKind::Passphrase {
                    path: path.display().to_string(),
                },
                route,
            )? {
                PromptAnswer::Text(text) => text,
                _ => return Err(cancelled()),
            },
        )
    });
    let keyboard_interactive: KeyboardInteractiveHandler = Arc::new(move |challenge| {
        Ok(
            match block_for_answer(
                PromptKind::KeyboardInteractive {
                    challenge: KbdChallenge::from(challenge),
                },
                route,
            )? {
                PromptAnswer::Lines(lines) => lines,
                _ => return Err(cancelled()),
            },
        )
    });
    let host_key: HostKeyConfirmationHandler = Arc::new(move |key: &UnknownHostKey| {
        Ok(
            match block_for_answer(
                PromptKind::HostKey {
                    host: key.host.clone(),
                    port: key.port,
                    algorithm: key.algorithm.clone(),
                    fingerprint: key.fingerprint.clone(),
                },
                route,
            )? {
                PromptAnswer::Accept => true,
                PromptAnswer::Reject => false,
                _ => return Err(cancelled()),
            },
        )
    });
    (password, passphrase, keyboard_interactive.clone(), host_key)
}

/// The process-wide SSH config snapshot, loaded once. A missing or unparsable
/// config disables config lookup (`None`) instead of failing connections.
fn ssh_config_snapshot() -> Option<SshConfig> {
    SSH_CONFIG
        .get_or_init(|| SshConfig::load_default().map_err(|error| error.to_string()))
        .as_ref()
        .ok()
        .cloned()
}

/// The literal `Host` aliases from `~/.ssh/config`, for the sidebar.
pub fn ssh_aliases() -> Vec<String> {
    ssh_config_snapshot()
        .map(|config| config.host_aliases())
        .unwrap_or_default()
}

/// Connect options for a saved connection, with in-memory password and UI
/// prompt handlers attached. Passwords and passphrases never persist.
/// Prompts are routed to `route`, the window showing the connection.
pub fn ssh_options(
    connection: &Connection,
    password: Option<String>,
    route: iced::window::Id,
) -> ConnectOptions {
    let (password_prompt, passphrase_prompt, keyboard_interactive, host_key) =
        prompt_handlers(route);
    ConnectOptions {
        target: connection.target.clone(),
        password,
        key_path: connection.auth.key_path.clone(),
        openssh_cert_path: connection.auth.openssh_cert_path.clone(),
        authenticate_method: match connection.auth.mode {
            AuthMode::Auto => None,
            AuthMode::PublicKey => Some(AuthMethod::PublicKey),
            AuthMode::Password => Some(AuthMethod::Password),
            AuthMode::KeyboardInteractive => Some(AuthMethod::KeyboardInteractive),
        },
        connect_timeout: Some(Duration::from_secs(30)),
        auth_timeout: Some(Duration::from_secs(120)),
        keepalive_interval: Some(Duration::from_secs(30)),
        keepalive_max: 3,
        ssh_config: ssh_config_snapshot(),
        password_prompt: Some(password_prompt),
        passphrase_prompt: Some(passphrase_prompt),
        keyboard_interactive_handler: Some(keyboard_interactive.clone()),
        jump_keyboard_interactive_handler: Some(keyboard_interactive),
        host_key_confirmation_handler: Some(host_key),
        known_hosts_path: None,
    }
}

/// Connect and immediately disconnect, reporting the handshake latency in
/// milliseconds. Used by the wizard's Test Connection button.
pub async fn test_connection(options: ConnectOptions) -> Result<u128, String> {
    let started = std::time::Instant::now();
    let session = SshSession::connect(options)
        .await
        .map_err(|error| error.to_string())?;
    let elapsed = started.elapsed().as_millis();
    let _ = session.close().await;
    Ok(elapsed)
}

/// The bridge subscription for one terminal: connects, opens the shell
/// channel, and shuttles events and commands until the channel ends or the
/// UI drops the subscription.
pub fn terminal_subscription(key: u64) -> Subscription<BridgeEvent> {
    Subscription::run_with(key, |&key| {
        stream::channel(128, async move |mut output| {
            let (command_tx, command_rx) = mpsc::unbounded::<TerminalCommand>();
            if output.send(BridgeEvent::Ready(command_tx)).await.is_err() {
                return;
            }
            let Some(options) = take_options(key) else {
                let _ = output
                    .send(BridgeEvent::Failed(String::from(
                        "connection options were not registered",
                    )))
                    .await;
                return;
            };
            run_terminal(options, output, command_rx).await;
        })
    })
}

async fn run_terminal(
    options: ConnectOptions,
    mut output: mpsc::Sender<BridgeEvent>,
    mut command_rx: mpsc::UnboundedReceiver<TerminalCommand>,
) {
    let session = match SshSession::connect(options).await {
        Ok(session) => session,
        Err(error) => {
            let _ = output.send(BridgeEvent::Failed(error.to_string())).await;
            return;
        }
    };

    let mut channel = match session.open_shell_channel(TERM, 80, 24).await {
        Ok(channel) => channel,
        Err(error) => {
            let _ = output.send(BridgeEvent::Failed(error.to_string())).await;
            let _ = session.close().await;
            return;
        }
    };
    if output.send(BridgeEvent::Opened).await.is_err() {
        let _ = channel.close();
        let _ = session.close().await;
        return;
    }

    let mut done = false;
    while !done {
        futures::select! {
            event = channel.next_event().fuse() => match event {
                Some(ShellEvent::Output(bytes)) => {
                    if output.send(BridgeEvent::Output(bytes)).await.is_err() {
                        done = true;
                    }
                }
                Some(ShellEvent::ErrorOutput(bytes)) => {
                    if output.send(BridgeEvent::ErrorOutput(bytes)).await.is_err() {
                        done = true;
                    }
                }
                Some(ShellEvent::Closed) | None => done = true,
                Some(ShellEvent::Failed(error)) => {
                    let _ = output.send(BridgeEvent::Failed(error.to_string())).await;
                    done = true;
                }
            },
            command = command_rx.next() => match command {
                Some(TerminalCommand::Input(bytes)) => {
                    if let Err(error) = channel.write(&bytes) {
                        let _ = output.send(BridgeEvent::Failed(error.to_string())).await;
                        done = true;
                    }
                }
                Some(TerminalCommand::Resize(cols, rows)) => {
                    let _ = channel.resize(cols, rows);
                }
                Some(TerminalCommand::Close) | None => {
                    let _ = channel.close();
                    done = true;
                }
            },
        }
    }

    let _ = session.close().await;
    let _ = output.send(BridgeEvent::Closed).await;
}
