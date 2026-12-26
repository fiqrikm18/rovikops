use crate::auth;
use crate::client::SSHClient;
use crate::config::Config;
use crate::error::{Error, Result, TimeoutPhase};
use crate::ssh_config::ResolvedDestination;
use crate::target::parse_target;
use crate::{ConnectOptions, KeyboardInteractiveHandler, Prompts};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use home::home_dir;
use russh::ChannelMsg;
use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;

/// Captured output and remote exit status from a non-interactive command.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandOutput {
    /// Bytes written to the remote command's standard output.
    pub stdout: Vec<u8>,
    /// Bytes written to the remote command's standard error.
    pub stderr: Vec<u8>,
    /// Remote exit status when the server reported one.
    pub exit_status: Option<u32>,
}

/// One event from a PTY-backed shell channel.
#[derive(Debug)]
pub enum ShellEvent {
    /// Standard output bytes from the remote shell.
    Output(Vec<u8>),
    /// Extended-data bytes, normally standard error, from the remote shell.
    ErrorOutput(Vec<u8>),
    /// The shell channel ended normally or after a local close request.
    Closed,
    /// A shell channel operation failed.
    Failed(Error),
}

/// A PTY-backed shell channel that does not assume a local terminal.
///
/// Write input and resize requests are queued without blocking the caller.
/// Channel I/O failures arrive as [`ShellEvent::Failed`]. The remote shell's
/// output and terminal events arrive in order through [`next_event`](Self::next_event)
/// or [`try_next_event`](Self::try_next_event). Dropping the handle stops its
/// driver task and closes the channel.
pub struct ShellChannel {
    commands: mpsc::UnboundedSender<ShellCommand>,
    events: mpsc::UnboundedReceiver<ShellEvent>,
}

enum ShellCommand {
    Data(Vec<u8>),
    Resize(u16, u16),
    Close,
}

impl ShellChannel {
    /// Queue bytes for the remote shell.
    ///
    /// Returns once the bytes are queued. An empty slice is ignored. Fails
    /// with a `BrokenPipe` remote error after the driver has stopped.
    pub fn write(&self, data: &[u8]) -> Result<()> {
        if data.is_empty() {
            return Ok(());
        }
        self.commands
            .send(ShellCommand::Data(data.to_vec()))
            .map_err(|_| shell_channel_closed("send shell input"))
    }

    /// Queue a PTY window change to the given dimensions.
    ///
    /// Returns once the resize is queued. Fails with a `BrokenPipe` remote
    /// error after the driver has stopped.
    pub fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        self.commands
            .send(ShellCommand::Resize(cols, rows))
            .map_err(|_| shell_channel_closed("resize shell pty"))
    }

    /// Ask the driver to close the shell channel.
    ///
    /// The driver sends EOF and close, then emits [`ShellEvent::Closed`].
    /// Fails with a `BrokenPipe` remote error after the driver has stopped.
    pub fn close(&self) -> Result<()> {
        self.commands
            .send(ShellCommand::Close)
            .map_err(|_| shell_channel_closed("close shell channel"))
    }

    /// Return the next queued event without waiting.
    ///
    /// Returns `None` when no event is queued or after the driver has stopped.
    pub fn try_next_event(&mut self) -> Option<ShellEvent> {
        self.events.try_recv().ok()
    }

    /// Wait for the next event from the shell channel.
    ///
    /// Returns `None` after the driver has stopped and queued events are
    /// drained.
    pub async fn next_event(&mut self) -> Option<ShellEvent> {
        self.events.recv().await
    }
}

fn shell_channel_closed(context: &str) -> Error {
    Error::remote(
        context,
        io::Error::new(io::ErrorKind::BrokenPipe, "shell channel is closed"),
    )
}

/// An authenticated SSH connection, possibly tunneled through jump hosts.
///
/// Creating a session owns config resolution, host-key verification, and
/// authentication. Use [`execute`](Self::execute) to run a command,
/// [`open_shell`](Self::open_shell) to run an interactive terminal session, and
/// [`close`](Self::close) to disconnect. Call [`reconnect`](Self::reconnect) to
/// build a fresh connection from the retained settings; operations never retry
/// on their own. The handle can be shared for additional channels on the same
/// connection.
pub struct SshSession {
    session: russh::client::Handle<SSHClient>,
    jumps: Vec<russh::client::Handle<SSHClient>>,
    settings: SessionSettings,
}

impl SshSession {
    /// Connect to the configured target, verify its host key, and authenticate.
    ///
    /// `options` supplies the target, credentials, limits, and any prompts.
    /// Config and target resolution failures surface before any network I/O.
    /// Prompt callbacks run on blocking worker threads. The lowered settings
    /// are retained for [`reconnect`](Self::reconnect).
    pub async fn connect(options: ConnectOptions) -> Result<Self> {
        let settings = lower_options(options)?;
        let (session, jumps) = settings.open_connection().await?;

        Ok(Self {
            session,
            jumps,
            settings,
        })
    }

    /// Run a command without a PTY, capture its output, and return its exit
    /// status.
    ///
    /// The command string is sent to the server verbatim with a channel EOF
    /// and no stdin. Output is buffered without a size limit. A reported
    /// nonzero status is returned normally; a rejected command request or a
    /// channel that ends without a close message is an error.
    pub async fn execute(&self, command: &str) -> Result<CommandOutput> {
        let mut channel = self
            .session
            .channel_open_session()
            .await
            .map_err(|err| Error::remote("open command channel", err))?;
        channel
            .exec(true, command.as_bytes())
            .await
            .map_err(|err| Error::remote("request command execution", err))?;
        channel
            .eof()
            .await
            .map_err(|err| Error::remote("send command eof", err))?;

        let mut output = CommandOutput::default();
        loop {
            match handle_command_message(&mut output, channel.wait().await)? {
                CommandProgress::Continue => {}
                CommandProgress::Closed => return Ok(output),
            }
        }
    }

    /// Open and authenticate a new connection chain using the retained
    /// settings.
    ///
    /// On success the old target and jump connections are disconnected best
    /// effort and replaced. On failure the old handles stay in place, though
    /// they may already be dead.
    pub async fn reconnect(&mut self) -> Result<()> {
        let (session, jumps) = self.settings.open_connection().await?;
        let previous_session = std::mem::replace(&mut self.session, session);
        let previous_jumps = std::mem::replace(&mut self.jumps, jumps);
        disconnect_chain(&previous_session, &previous_jumps).await;

        Ok(())
    }

    /// Open a PTY-backed shell channel and run it on the local terminal until
    /// the remote shell closes.
    ///
    /// The local terminal enters raw mode for the duration of this call and is
    /// restored on return or error.
    pub async fn open_shell(&self) -> Result<()> {
        #[cfg(windows)]
        let _ = crossterm::ansi_support::supports_ansi();

        let _raw_mode = RawModeGuard::enable()?;
        let (cols, rows) = terminal_size();
        let term = std::env::var("TERM").unwrap_or_else(|_| String::from("xterm-256color"));

        let mut channel = self.request_shell_channel(&term, cols, rows).await?;

        let (mut local_events, _terminal_input) = spawn_input_thread()?;
        let mut stdout = tokio::io::stdout();
        let mut stderr = tokio::io::stderr();

        run_shell_loop(&mut channel, &mut local_events, &mut stdout, &mut stderr).await
    }

    /// Open a PTY-backed shell channel whose input, output, resize, and close
    /// events are driven by the caller.
    ///
    /// Requests the given terminal type and initial grid size, then spawns a
    /// driver task on the current Tokio runtime. The caller owns terminal setup
    /// and rendering. Channel protocol failures are delivered as
    /// [`ShellEvent::Failed`]; failures while requesting the PTY or shell are
    /// returned immediately.
    pub async fn open_shell_channel(
        &self,
        term: &str,
        cols: u16,
        rows: u16,
    ) -> Result<ShellChannel> {
        let channel = self.request_shell_channel(term, cols, rows).await?;
        let (commands, command_receiver) = mpsc::unbounded_channel();
        let (event_sender, events) = mpsc::unbounded_channel();
        tokio::spawn(run_shell_channel(channel, command_receiver, event_sender));

        Ok(ShellChannel { commands, events })
    }

    /// Open a session channel, request a PTY, and request a shell.
    ///
    /// Returns the raw channel ready for a local shell loop. The caller owns
    /// terminal setup and teardown.
    async fn request_shell_channel(
        &self,
        term: &str,
        cols: u16,
        rows: u16,
    ) -> Result<russh::Channel<russh::client::Msg>> {
        let channel = self
            .session
            .channel_open_session()
            .await
            .map_err(|err| Error::remote("open shell channel", err))?;
        channel
            .request_pty(false, term, u32::from(cols), u32::from(rows), 0, 0, &[])
            .await
            .map_err(|err| Error::remote("request pty", err))?;
        channel
            .request_shell(true)
            .await
            .map_err(|err| Error::remote("request shell", err))?;
        Ok(channel)
    }

    /// Disconnect from the server.
    ///
    /// The target is disconnected first, then every jump connection in reverse
    /// order on a best-effort basis. Returns an error if the target disconnect
    /// request cannot be sent.
    pub async fn close(&self) -> Result<()> {
        let result = self
            .session
            .disconnect(russh::Disconnect::ByApplication, "", "English")
            .await
            .map_err(|err| Error::remote("disconnect", err));
        disconnect_jumps(&self.jumps).await;
        result?;

        Ok(())
    }
}

async fn run_shell_channel(
    mut channel: russh::Channel<russh::client::Msg>,
    mut commands: mpsc::UnboundedReceiver<ShellCommand>,
    events: mpsc::UnboundedSender<ShellEvent>,
) {
    let terminal_event = loop {
        tokio::select! {
            command = commands.recv() => match command {
                Some(ShellCommand::Data(bytes)) => {
                    if let Err(err) = channel.data(&bytes[..]).await {
                        break Some(ShellEvent::Failed(Error::remote(
                            "send shell input",
                            err,
                        )));
                    }
                }
                Some(ShellCommand::Resize(cols, rows)) => {
                    if let Err(err) = channel
                        .window_change(u32::from(cols), u32::from(rows), 0, 0)
                        .await
                    {
                        break Some(ShellEvent::Failed(Error::remote(
                            "resize shell pty",
                            err,
                        )));
                    }
                }
                Some(ShellCommand::Close) => {
                    let _ = channel.eof().await;
                    let _ = channel.close().await;
                    break Some(ShellEvent::Closed);
                }
                None => {
                    let _ = channel.close().await;
                    break None;
                }
            },
            msg = channel.wait() => match msg {
                Some(ChannelMsg::Data { data }) => {
                    if events.send(ShellEvent::Output(data.to_vec())).is_err() {
                        break None;
                    }
                }
                Some(ChannelMsg::ExtendedData { data, .. }) => {
                    if events
                        .send(ShellEvent::ErrorOutput(data.to_vec()))
                        .is_err()
                    {
                        break None;
                    }
                }
                Some(ChannelMsg::Failure) => {
                    break Some(ShellEvent::Failed(Error::remote(
                        "request shell",
                        io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "server rejected shell request",
                        ),
                    )));
                }
                Some(ChannelMsg::Close) | None => break Some(ShellEvent::Closed),
                Some(_) => {}
            },
        }
    };

    if let Some(event) = terminal_event {
        let _ = events.send(event);
    }
}

async fn run_shell_loop<O, E>(
    channel: &mut russh::Channel<russh::client::Msg>,
    local_events: &mut mpsc::UnboundedReceiver<LocalEvent>,
    stdout: &mut O,
    stderr: &mut E,
) -> Result<()>
where
    O: AsyncWrite + Unpin,
    E: AsyncWrite + Unpin,
{
    loop {
        tokio::select! {
            event = local_events.recv() => match event {
                Some(LocalEvent::Input(bytes)) => {
                    channel
                        .data(&bytes[..])
                        .await
                        .map_err(|err| Error::remote("send shell input", err))?;
                }
                Some(LocalEvent::Resize(cols, rows)) => {
                    channel
                        .window_change(u32::from(cols), u32::from(rows), 0, 0)
                        .await
                        .map_err(|err| Error::remote("resize shell pty", err))?;
                }
                Some(LocalEvent::Error(err)) => {
                    return Err(Error::remote("read terminal input", err));
                }
                None => {
                    return Err(Error::remote(
                        "read terminal input",
                        io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "terminal input thread stopped",
                        ),
                    ));
                }
            },
            msg = channel.wait() => match msg {
                Some(ChannelMsg::Data { data }) => {
                    stdout
                        .write_all(&data)
                        .await
                        .map_err(|err| Error::remote("write shell output", err))?;
                    stdout
                        .flush()
                        .await
                        .map_err(|err| Error::remote("flush shell output", err))?;
                }
                Some(ChannelMsg::ExtendedData { data, .. }) => {
                    stderr
                        .write_all(&data)
                        .await
                        .map_err(|err| Error::remote("write shell error output", err))?;
                    stderr
                        .flush()
                        .await
                        .map_err(|err| Error::remote("flush shell error output", err))?;
                }
                Some(ChannelMsg::Failure) => {
                    return Err(Error::remote(
                        "request shell",
                        io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "server rejected shell request",
                        ),
                    ));
                }
                Some(ChannelMsg::Close) | None => break,
                Some(_) => {}
            },
        }
    }
    Ok(())
}

async fn disconnect_jumps(jumps: &[russh::client::Handle<SSHClient>]) {
    for jump in jumps.iter().rev() {
        let _ = jump
            .disconnect(russh::Disconnect::ByApplication, "", "English")
            .await;
    }
}

async fn disconnect_chain(
    target: &russh::client::Handle<SSHClient>,
    jumps: &[russh::client::Handle<SSHClient>],
) {
    let _ = target
        .disconnect(russh::Disconnect::ByApplication, "", "English")
        .await;
    disconnect_jumps(jumps).await;
}

struct SessionSettings {
    target: Config,
    jumps: Vec<Config>,
    prompts: Prompts,
    jump_keyboard_interactive: Option<KeyboardInteractiveHandler>,
    connect_timeout: Option<Duration>,
    auth_timeout: Option<Duration>,
    keepalive_interval: Option<Duration>,
    keepalive_max: usize,
    known_hosts_path: PathBuf,
}

impl SessionSettings {
    fn russh_config(&self) -> russh::client::Config {
        russh::client::Config {
            keepalive_interval: self.keepalive_interval,
            keepalive_max: self.keepalive_max,
            ..Default::default()
        }
    }

    fn jump_prompts(&self) -> Prompts {
        Prompts {
            password: self.prompts.password.clone(),
            passphrase: self.prompts.passphrase.clone(),
            keyboard_interactive: self.jump_keyboard_interactive.clone(),
            host_key_confirmation: self.prompts.host_key_confirmation.clone(),
        }
    }

    async fn open_connection(
        &self,
    ) -> Result<(
        russh::client::Handle<SSHClient>,
        Vec<russh::client::Handle<SSHClient>>,
    )> {
        let mut jumps = Vec::with_capacity(self.jumps.len());
        for jump in &self.jumps {
            let connected = match self
                .connect_hop(jump, jumps.last(), self.jump_prompts())
                .await
            {
                Ok(handle) => handle,
                Err(error) => {
                    disconnect_jumps(&jumps).await;
                    return Err(error);
                }
            };
            jumps.push(connected);
        }

        let target = match self
            .connect_hop(&self.target, jumps.last(), self.prompts.clone())
            .await
        {
            Ok(handle) => handle,
            Err(error) => {
                disconnect_jumps(&jumps).await;
                return Err(error);
            }
        };

        Ok((target, jumps))
    }

    async fn connect_hop(
        &self,
        config: &Config,
        via: Option<&russh::client::Handle<SSHClient>>,
        prompts: Prompts,
    ) -> Result<russh::client::Handle<SSHClient>> {
        let handler = SSHClient::new(
            config.host().to_string(),
            config.port(),
            prompts.host_key_confirmation.clone(),
            self.known_hosts_path.clone(),
        )?;
        let russh_config = Arc::new(self.russh_config());
        let host = config.host().to_string();
        let host_str = host.as_str();
        let port = config.port();

        let mut session = if let Some(via) = via {
            run_with_timeout(
                self.connect_timeout,
                TimeoutPhase::Connect,
                host_str,
                port,
                async move {
                    let channel = via
                        .channel_open_direct_tcpip(host_str, u32::from(port), "127.0.0.1", 0)
                        .await
                        .map_err(|err| Error::remote("open jump channel", err))?;
                    russh::client::connect_stream(russh_config, channel.into_stream(), handler)
                        .await
                        .map_err(Error::from)
                },
            )
            .await?
        } else {
            run_with_timeout(
                self.connect_timeout,
                TimeoutPhase::Connect,
                host_str,
                port,
                async move {
                    russh::client::connect(russh_config, (host_str, port), handler)
                        .await
                        .map_err(Error::from)
                },
            )
            .await?
        };

        if let Err(error) = run_with_timeout(
            self.auth_timeout,
            TimeoutPhase::Authenticate,
            host_str,
            port,
            auth::authenticate(&mut session, config, &prompts),
        )
        .await
        {
            let _ = session
                .disconnect(russh::Disconnect::ByApplication, "", "English")
                .await;
            return Err(error);
        }

        Ok(session)
    }
}

enum CommandProgress {
    Continue,
    Closed,
}

fn handle_command_message(
    output: &mut CommandOutput,
    message: Option<ChannelMsg>,
) -> Result<CommandProgress> {
    let Some(message) = message else {
        return Err(Error::remote(
            "execute command",
            io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "command channel closed without close message",
            ),
        ));
    };

    match message {
        ChannelMsg::Data { data } => output.stdout.extend_from_slice(&data),
        ChannelMsg::ExtendedData { data, ext: 1 } => {
            output.stderr.extend_from_slice(&data);
        }
        ChannelMsg::ExitStatus { exit_status } => output.exit_status = Some(exit_status),
        ChannelMsg::Failure => {
            return Err(Error::remote(
                "request command execution",
                io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    "server rejected exec request",
                ),
            ));
        }
        ChannelMsg::Close => return Ok(CommandProgress::Closed),
        _ => {}
    }

    Ok(CommandProgress::Continue)
}

async fn run_with_timeout<T, F>(
    timeout: Option<Duration>,
    phase: TimeoutPhase,
    host: &str,
    port: u16,
    future: F,
) -> Result<T>
where
    F: Future<Output = Result<T>>,
{
    let Some(timeout) = timeout else {
        return future.await;
    };

    match tokio::time::timeout(timeout, future).await {
        Ok(result) => result,
        Err(_) => Err(Error::Timeout {
            phase,
            host: host.to_string(),
            port,
            timeout,
        }),
    }
}

fn lower_options(options: ConnectOptions) -> Result<SessionSettings> {
    let ConnectOptions {
        target,
        password,
        key_path,
        openssh_cert_path,
        authenticate_method,
        connect_timeout,
        auth_timeout,
        keepalive_interval,
        keepalive_max,
        ssh_config,
        password_prompt,
        passphrase_prompt,
        keyboard_interactive_handler,
        jump_keyboard_interactive_handler,
        host_key_confirmation_handler,
        known_hosts_path,
    } = options;

    let ssh_config = ssh_config.unwrap_or_default();
    let parsed = parse_target(&target).map_err(|reason| Error::InvalidTarget {
        target: target.clone(),
        reason,
    })?;
    let resolved = match parsed {
        None => ResolvedDestination::local_default(),
        Some(parsed) => ssh_config.resolve_target(&parsed),
    };
    let jumps = resolved
        .proxy_jump
        .iter()
        .map(|entry| Config::from_resolved(ssh_config.resolve_jump(entry)))
        .collect();

    let mut config = Config::from_resolved(resolved);
    if let Some(password) = password {
        config.set_password(password);
    }
    config.set_key_path(key_path);
    config.set_openssh_cert_path(openssh_cert_path);
    if let Some(method) = authenticate_method {
        config.set_authenticate_method(Some(method.into()));
    }

    let prompts = Prompts {
        password: password_prompt,
        passphrase: passphrase_prompt,
        keyboard_interactive: keyboard_interactive_handler,
        host_key_confirmation: host_key_confirmation_handler,
    };

    let known_hosts_path = match known_hosts_path {
        Some(path) => path,
        None => home_dir()
            .map(|home| home.join(".ssh").join("known_hosts"))
            .ok_or_else(|| {
                Error::remote(
                    "resolve home directory",
                    io::Error::new(io::ErrorKind::NotFound, "home directory is not set"),
                )
            })?,
    };

    Ok(SessionSettings {
        target: config,
        jumps,
        prompts,
        jump_keyboard_interactive: jump_keyboard_interactive_handler,
        connect_timeout,
        auth_timeout,
        keepalive_interval,
        keepalive_max,
        known_hosts_path,
    })
}

struct RawModeGuard;

impl RawModeGuard {
    fn enable() -> Result<Self> {
        crossterm::terminal::enable_raw_mode()
            .map_err(|err| Error::remote("enable terminal raw mode", err))?;
        Ok(Self)
    }
}

impl Drop for RawModeGuard {
    fn drop(&mut self) {
        let _ = crossterm::terminal::disable_raw_mode();
    }
}

struct TerminalInputGuard {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Drop for TerminalInputGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

enum LocalEvent {
    Input(Vec<u8>),
    Resize(u16, u16),
    Error(io::Error),
}

fn terminal_size() -> (u16, u16) {
    crossterm::terminal::size().unwrap_or((80, 24))
}

fn spawn_input_thread() -> Result<(mpsc::UnboundedReceiver<LocalEvent>, TerminalInputGuard)> {
    let (sender, receiver) = mpsc::unbounded_channel();
    let stop = Arc::new(AtomicBool::new(false));
    let thread_stop = Arc::clone(&stop);

    let thread = std::thread::Builder::new()
        .name(String::from("rovik-terminal-input"))
        .spawn(move || {
            while !thread_stop.load(Ordering::Relaxed) {
                match crossterm::event::poll(Duration::from_millis(50)) {
                    Ok(true) => match crossterm::event::read() {
                        Ok(event) => {
                            if let Some(local) = local_event_from_terminal(event) {
                                if sender.send(local).is_err() {
                                    break;
                                }
                            }
                        }
                        Err(err) => {
                            let _ = sender.send(LocalEvent::Error(err));
                            break;
                        }
                    },
                    Ok(false) => {}
                    Err(err) => {
                        let _ = sender.send(LocalEvent::Error(err));
                        break;
                    }
                }
            }
        })
        .map_err(|err| Error::remote("start terminal input thread", err))?;

    Ok((
        receiver,
        TerminalInputGuard {
            stop,
            thread: Some(thread),
        },
    ))
}

fn local_event_from_terminal(event: Event) -> Option<LocalEvent> {
    match event {
        Event::Key(key) => key_event_to_bytes(key).map(LocalEvent::Input),
        Event::Resize(cols, rows) => Some(LocalEvent::Resize(cols, rows)),
        Event::Paste(data) => Some(LocalEvent::Input(data.into_bytes())),
        _ => None,
    }
}

fn key_event_to_bytes(event: KeyEvent) -> Option<Vec<u8>> {
    if event.kind == KeyEventKind::Release {
        return None;
    }

    let mut bytes = Vec::new();
    if event.modifiers.contains(KeyModifiers::ALT) {
        bytes.push(0x1b);
    }

    match event.code {
        KeyCode::Char(character) => {
            if event.modifiers.contains(KeyModifiers::CONTROL) {
                bytes.push(control_byte(character)?);
            } else {
                let mut buffer = [0_u8; 4];
                bytes.extend_from_slice(character.encode_utf8(&mut buffer).as_bytes());
            }
        }
        KeyCode::Enter => bytes.push(b'\r'),
        KeyCode::Tab => bytes.push(b'\t'),
        KeyCode::BackTab => bytes.extend_from_slice(b"\x1b[Z"),
        KeyCode::Backspace => bytes.push(0x7f),
        KeyCode::Esc => bytes.push(0x1b),
        KeyCode::Up => bytes.extend_from_slice(b"\x1b[A"),
        KeyCode::Down => bytes.extend_from_slice(b"\x1b[B"),
        KeyCode::Right => bytes.extend_from_slice(b"\x1b[C"),
        KeyCode::Left => bytes.extend_from_slice(b"\x1b[D"),
        KeyCode::Home => bytes.extend_from_slice(b"\x1b[H"),
        KeyCode::End => bytes.extend_from_slice(b"\x1b[F"),
        KeyCode::PageUp => bytes.extend_from_slice(b"\x1b[5~"),
        KeyCode::PageDown => bytes.extend_from_slice(b"\x1b[6~"),
        KeyCode::Insert => bytes.extend_from_slice(b"\x1b[2~"),
        KeyCode::Delete => bytes.extend_from_slice(b"\x1b[3~"),
        KeyCode::F(number) => bytes.extend_from_slice(f_key_sequence(number)?),
        KeyCode::Null => bytes.push(0),
        _ => return None,
    }

    Some(bytes)
}

fn control_byte(character: char) -> Option<u8> {
    match character {
        'a'..='z' => Some((character as u8) - b'a' + 1),
        'A'..='Z' => Some((character as u8) - b'A' + 1),
        '@' | ' ' | '2' => Some(0x00),
        '[' | '3' => Some(0x1b),
        '\\' | '4' => Some(0x1c),
        ']' | '5' => Some(0x1d),
        '^' | '6' => Some(0x1e),
        '_' | '7' | '/' => Some(0x1f),
        '?' => Some(0x7f),
        _ => None,
    }
}

fn f_key_sequence(number: u8) -> Option<&'static [u8]> {
    match number {
        1 => Some(b"\x1bOP"),
        2 => Some(b"\x1bOQ"),
        3 => Some(b"\x1bOR"),
        4 => Some(b"\x1bOS"),
        5 => Some(b"\x1b[15~"),
        6 => Some(b"\x1b[17~"),
        7 => Some(b"\x1b[18~"),
        8 => Some(b"\x1b[19~"),
        9 => Some(b"\x1b[20~"),
        10 => Some(b"\x1b[21~"),
        11 => Some(b"\x1b[23~"),
        12 => Some(b"\x1b[24~"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_server::{ServerConfig, TestServer, known_hosts_line};
    use russh::keys::key::safe_rng;
    use russh::keys::ssh_key::LineEnding;
    use russh::keys::{Algorithm, PrivateKey};
    use std::pin::Pin;
    use std::task::{Context, Poll};
    use tempfile::TempDir;

    fn key(code: KeyCode, modifiers: KeyModifiers) -> KeyEvent {
        KeyEvent::new(code, modifiers)
    }

    #[test]
    fn maps_plain_and_control_keys_to_terminal_bytes() {
        assert_eq!(
            key_event_to_bytes(key(KeyCode::Char('a'), KeyModifiers::NONE)),
            Some(vec![b'a'])
        );
        assert_eq!(
            key_event_to_bytes(key(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(vec![0x03])
        );
        assert_eq!(
            key_event_to_bytes(key(KeyCode::Enter, KeyModifiers::NONE)),
            Some(vec![b'\r'])
        );
        assert_eq!(
            key_event_to_bytes(key(KeyCode::Backspace, KeyModifiers::NONE)),
            Some(vec![0x7f])
        );
    }

    #[test]
    fn maps_escape_sequences_and_utf8() {
        assert_eq!(
            key_event_to_bytes(key(KeyCode::Up, KeyModifiers::NONE)),
            Some(b"\x1b[A".to_vec())
        );
        assert_eq!(
            key_event_to_bytes(key(KeyCode::F(5), KeyModifiers::NONE)),
            Some(b"\x1b[15~".to_vec())
        );
        assert_eq!(
            key_event_to_bytes(key(KeyCode::Char('é'), KeyModifiers::NONE)),
            Some("é".as_bytes().to_vec())
        );
        assert_eq!(
            key_event_to_bytes(key(KeyCode::Char('x'), KeyModifiers::ALT)),
            Some(vec![0x1b, b'x'])
        );
    }

    #[test]
    fn ignores_key_release_events() {
        let mut event = key(KeyCode::Char('a'), KeyModifiers::NONE);
        event.kind = KeyEventKind::Release;

        assert_eq!(key_event_to_bytes(event), None);
    }

    fn options_for_test() -> ConnectOptions {
        ConnectOptions {
            target: String::from("alice@example.com"),
            password: None,
            key_path: None,
            openssh_cert_path: None,
            authenticate_method: None,
            connect_timeout: None,
            auth_timeout: None,
            keepalive_interval: None,
            keepalive_max: 3,
            ssh_config: None,
            password_prompt: None,
            passphrase_prompt: None,
            keyboard_interactive_handler: None,
            jump_keyboard_interactive_handler: None,
            host_key_confirmation_handler: None,
            known_hosts_path: Some(PathBuf::from("test_known_hosts_not_used")),
        }
    }

    #[test]
    fn lower_options_preserves_config_timeouts_and_keepalives() {
        let settings = lower_options(ConnectOptions {
            target: String::from("deploy@example.com:2222"),
            password: Some(String::from("secret")),
            key_path: Some(String::from("id_ed25519")),
            openssh_cert_path: Some(String::from("id_ed25519-cert.pub")),
            authenticate_method: Some(crate::AuthMethod::Password),
            connect_timeout: Some(Duration::from_secs(5)),
            auth_timeout: Some(Duration::from_secs(10)),
            keepalive_interval: Some(Duration::from_secs(15)),
            keepalive_max: 4,
            ssh_config: None,
            password_prompt: None,
            passphrase_prompt: None,
            keyboard_interactive_handler: None,
            jump_keyboard_interactive_handler: None,
            host_key_confirmation_handler: None,
            known_hosts_path: Some(PathBuf::from("explicit_known_hosts")),
        })
        .expect("options lower");

        assert_eq!(settings.target.user(), "deploy");
        assert_eq!(
            settings.known_hosts_path,
            PathBuf::from("explicit_known_hosts")
        );
        assert_eq!(settings.target.host(), "example.com");
        assert_eq!(settings.target.port(), 2222);
        assert_eq!(settings.target.password(), Some("secret"));
        assert_eq!(settings.target.key_path(), Some("id_ed25519"));
        assert_eq!(
            settings.target.openssh_cert_path(),
            Some("id_ed25519-cert.pub")
        );
        assert_eq!(
            settings.target.authenticate_method(),
            Some(russh::MethodKind::Password)
        );
        assert!(settings.jumps.is_empty());
        assert_eq!(settings.connect_timeout, Some(Duration::from_secs(5)));
        assert_eq!(settings.auth_timeout, Some(Duration::from_secs(10)));
        assert_eq!(settings.keepalive_interval, Some(Duration::from_secs(15)));
        assert_eq!(settings.keepalive_max, 4);
        let russh_config = settings.russh_config();
        assert_eq!(
            russh_config.keepalive_interval,
            Some(Duration::from_secs(15))
        );
        assert_eq!(russh_config.keepalive_max, 4);
        assert!(settings.prompts.password.is_none());
        assert!(settings.prompts.passphrase.is_none());
        assert!(settings.prompts.keyboard_interactive.is_none());
        assert!(settings.prompts.host_key_confirmation.is_none());
        assert!(settings.jump_keyboard_interactive.is_none());
    }

    #[test]
    fn lower_options_moves_prompt_callbacks() {
        let settings = lower_options(ConnectOptions {
            target: String::from("alice@example.com"),
            password: None,
            key_path: None,
            openssh_cert_path: None,
            authenticate_method: None,
            connect_timeout: None,
            auth_timeout: None,
            keepalive_interval: None,
            keepalive_max: 3,
            ssh_config: None,
            password_prompt: Some(Arc::new(|_, _| Ok(String::from("password")))),
            passphrase_prompt: Some(Arc::new(|_| Ok(String::from("passphrase")))),
            keyboard_interactive_handler: Some(Arc::new(|_| Ok(Vec::new()))),
            jump_keyboard_interactive_handler: Some(Arc::new(|_| Ok(Vec::new()))),
            host_key_confirmation_handler: Some(Arc::new(|_| Ok(true))),
            known_hosts_path: Some(PathBuf::from("test_known_hosts")),
        })
        .expect("options lower");

        assert!(settings.prompts.password.is_some());
        assert!(settings.prompts.passphrase.is_some());
        assert!(settings.prompts.keyboard_interactive.is_some());
        assert!(settings.prompts.host_key_confirmation.is_some());
        assert!(settings.jump_keyboard_interactive.is_some());
    }

    #[test]
    fn lower_options_rejects_invalid_target() {
        let mut options = options_for_test();
        options.target = String::from("127.0.0.1:notaport");

        let error = lower_options(options)
            .err()
            .expect("invalid target must fail");

        match error {
            Error::InvalidTarget { target, reason } => {
                assert_eq!(target, "127.0.0.1:notaport");
                assert!(reason.contains("port"), "unexpected reason: {reason}");
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn lower_options_resolves_ssh_config_and_isolates_jump_options() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("config");
        std::fs::write(
            &path,
            "Host web\n\
             \tHostName 10.0.0.5\n\
             \tUser deploy\n\
             \tPort 2222\n\
             \tIdentityFile ~/.ssh/target_key\n\
             \tProxyJump ops@bastion\n\
             Host bastion\n\
             \tHostName 10.0.0.2\n\
             \tUser jump-user\n\
             \tPort 2200\n\
             \tIdentityFile ~/.ssh/jump_key\n\
             \tProxyJump ignored\n",
        )
        .expect("config writes");
        let ssh_config = crate::SshConfig::from_file(&path).expect("config parses");

        let mut options = options_for_test();
        options.target = String::from("web");
        options.ssh_config = Some(ssh_config);
        options.password = Some(String::from("target-secret"));
        options.key_path = Some(String::from("explicit_key"));
        options.openssh_cert_path = Some(String::from("explicit_cert"));
        options.authenticate_method = Some(crate::AuthMethod::Password);
        let settings = lower_options(options).expect("options lower");

        let home = home::home_dir().expect("home directory");
        assert_eq!(settings.target.host(), "10.0.0.5");
        assert_eq!(settings.target.user(), "deploy");
        assert_eq!(settings.target.port(), 2222);
        assert_eq!(
            settings.target.identity_files(),
            &[home.join(".ssh").join("target_key")]
        );
        assert_eq!(settings.target.password(), Some("target-secret"));
        assert_eq!(settings.target.key_path(), Some("explicit_key"));
        assert_eq!(settings.target.openssh_cert_path(), Some("explicit_cert"));
        assert_eq!(
            settings.target.authenticate_method(),
            Some(russh::MethodKind::Password)
        );

        assert_eq!(settings.jumps.len(), 1);
        let jump = &settings.jumps[0];
        assert_eq!(jump.host(), "10.0.0.2");
        assert_eq!(jump.user(), "ops");
        assert_eq!(jump.port(), 2200);
        assert_eq!(jump.identity_files(), &[home.join(".ssh").join("jump_key")]);
        assert_eq!(jump.password(), None);
        assert_eq!(jump.key_path(), None);
        assert_eq!(jump.openssh_cert_path(), None);
        assert_eq!(jump.authenticate_method(), None);
    }

    #[test]
    fn lower_options_explicit_target_values_override_config() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("config");
        std::fs::write(
            &path,
            "Host web\n\
             \tHostName 10.0.0.5\n\
             \tUser deploy\n\
             \tPort 2222\n",
        )
        .expect("config writes");
        let ssh_config = crate::SshConfig::from_file(&path).expect("config parses");
        let mut options = options_for_test();
        options.target = String::from("explicit@web:2323");
        options.ssh_config = Some(ssh_config);

        let settings = lower_options(options).expect("options lower");

        assert_eq!(settings.target.host(), "10.0.0.5");
        assert_eq!(settings.target.user(), "explicit");
        assert_eq!(settings.target.port(), 2323);
    }

    #[test]
    fn lower_options_empty_target_skips_config_lookup() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("config");
        std::fs::write(
            &path,
            "Host *\n\
             \tHostName 10.0.0.5\n\
             \tUser other\n\
             \tPort 2222\n\
             \tIdentityFile ~/.ssh/ignored\n\
             \tProxyJump bastion\n",
        )
        .expect("config writes");
        let ssh_config = crate::SshConfig::from_file(&path).expect("config parses");
        let mut options = options_for_test();
        options.target = String::from("  \t");
        options.ssh_config = Some(ssh_config);

        let settings = lower_options(options).expect("options lower");

        assert_eq!(settings.target.host(), "127.0.0.1");
        assert_eq!(settings.target.user(), "root");
        assert_eq!(settings.target.port(), 22);
        assert!(settings.target.identity_files().is_empty());
        assert!(settings.jumps.is_empty());
    }

    #[test]
    fn jump_prompts_use_only_the_jump_keyboard_interactive_handler() {
        let target_handler: KeyboardInteractiveHandler =
            Arc::new(|_| Ok(vec![String::from("target")]));
        let jump_handler: KeyboardInteractiveHandler = Arc::new(|_| Ok(vec![String::from("jump")]));
        let password_prompt: crate::PasswordPrompt = Arc::new(|_, _| Ok(String::from("password")));
        let passphrase_prompt: crate::PassphrasePrompt =
            Arc::new(|_| Ok(String::from("passphrase")));
        let host_key_confirmation: crate::HostKeyConfirmationHandler = Arc::new(|_| Ok(false));
        let mut options = options_for_test();
        options.password_prompt = Some(password_prompt.clone());
        options.passphrase_prompt = Some(passphrase_prompt.clone());
        options.keyboard_interactive_handler = Some(target_handler.clone());
        options.jump_keyboard_interactive_handler = Some(jump_handler.clone());
        options.host_key_confirmation_handler = Some(host_key_confirmation.clone());

        let settings = lower_options(options).expect("options lower");
        let target_prompts = settings.prompts.clone();
        let jump_prompts = settings.jump_prompts();

        assert!(Arc::ptr_eq(
            target_prompts
                .keyboard_interactive
                .as_ref()
                .expect("target handler"),
            &target_handler
        ));
        assert!(Arc::ptr_eq(
            jump_prompts
                .keyboard_interactive
                .as_ref()
                .expect("jump handler"),
            &jump_handler
        ));
        assert!(Arc::ptr_eq(
            target_prompts
                .password
                .as_ref()
                .expect("target password prompt"),
            &password_prompt
        ));
        assert!(Arc::ptr_eq(
            jump_prompts
                .password
                .as_ref()
                .expect("jump password prompt"),
            &password_prompt
        ));
        assert!(Arc::ptr_eq(
            jump_prompts
                .passphrase
                .as_ref()
                .expect("jump passphrase prompt"),
            &passphrase_prompt
        ));
        assert!(Arc::ptr_eq(
            jump_prompts
                .host_key_confirmation
                .as_ref()
                .expect("jump host key handler"),
            &host_key_confirmation
        ));
    }

    #[test]
    fn retained_settings_build_the_same_reconnect_client_config() {
        let mut options = options_for_test();
        options.keepalive_interval = Some(Duration::from_secs(12));
        options.keepalive_max = 5;
        options.connect_timeout = Some(Duration::from_secs(3));
        options.auth_timeout = Some(Duration::from_secs(7));

        let settings = lower_options(options).expect("options lower");
        let first = settings.russh_config();
        let second = settings.russh_config();

        assert_eq!(first.keepalive_interval, Some(Duration::from_secs(12)));
        assert_eq!(first.keepalive_max, 5);
        assert_eq!(second.keepalive_interval, first.keepalive_interval);
        assert_eq!(second.keepalive_max, first.keepalive_max);
        assert_eq!(settings.connect_timeout, Some(Duration::from_secs(3)));
        assert_eq!(settings.auth_timeout, Some(Duration::from_secs(7)));
    }

    #[test]
    fn command_messages_collect_stdout_and_stderr_type_one() {
        let mut output = CommandOutput::default();

        for message in [
            Some(ChannelMsg::Data {
                data: (&b"hello "[..]).into(),
            }),
            Some(ChannelMsg::ExtendedData {
                data: (&b"warn"[..]).into(),
                ext: 1,
            }),
            Some(ChannelMsg::ExtendedData {
                data: (&b"ignored"[..]).into(),
                ext: 2,
            }),
            Some(ChannelMsg::Data {
                data: (&b"world"[..]).into(),
            }),
        ] {
            let progress =
                handle_command_message(&mut output, message).expect("channel message is handled");
            assert!(matches!(progress, CommandProgress::Continue));
        }

        assert_eq!(output.stdout, b"hello world");
        assert_eq!(output.stderr, b"warn");
        assert_eq!(output.exit_status, None);
    }

    #[test]
    fn command_messages_record_last_exit_status_and_close() {
        let mut output = CommandOutput::default();

        for message in [
            Some(ChannelMsg::Eof),
            Some(ChannelMsg::Success),
            Some(ChannelMsg::ExitStatus { exit_status: 7 }),
            Some(ChannelMsg::ExitStatus { exit_status: 2 }),
        ] {
            let progress =
                handle_command_message(&mut output, message).expect("channel message is handled");
            assert!(matches!(progress, CommandProgress::Continue));
        }
        let progress =
            handle_command_message(&mut output, Some(ChannelMsg::Close)).expect("close handled");

        assert!(matches!(progress, CommandProgress::Closed));
        assert_eq!(output.exit_status, Some(2));
    }

    #[test]
    fn command_message_failure_is_an_error() {
        let mut output = CommandOutput::default();
        let result = handle_command_message(&mut output, Some(ChannelMsg::Failure));

        let Err(error) = result else {
            panic!("server failure must be rejected");
        };
        assert!(error.to_string().contains("server rejected exec request"));
    }

    #[test]
    fn command_channel_end_without_close_is_an_error() {
        let mut output = CommandOutput::default();
        let result = handle_command_message(&mut output, None);

        let Err(error) = result else {
            panic!("missing close must be rejected");
        };
        assert!(error.to_string().contains("without close message"));
    }

    #[tokio::test]
    async fn timeout_helper_without_limit_returns_future_result() {
        let value = run_with_timeout(None, TimeoutPhase::Connect, "localhost", 22, async {
            Ok(7)
        })
        .await
        .expect("future result");

        assert_eq!(value, 7);
    }

    #[tokio::test]
    async fn timeout_helper_reports_typed_timeout() {
        let result = run_with_timeout(
            Some(Duration::from_millis(10)),
            TimeoutPhase::Connect,
            "localhost",
            22,
            std::future::pending::<Result<()>>(),
        )
        .await;

        let Err(error) = result else {
            panic!("pending future must time out");
        };
        assert!(error.to_string().starts_with("connect timeout"));
        match error {
            Error::Timeout {
                phase,
                host,
                port,
                timeout,
            } => {
                assert_eq!(phase, TimeoutPhase::Connect);
                assert_eq!(host, "localhost");
                assert_eq!(port, 22);
                assert_eq!(timeout, Duration::from_millis(10));
            }
            other => panic!("expected Error::Timeout, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn connect_timeout_fails_promptly_against_stalled_listener() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener binds");
        let address = listener.local_addr().expect("local address");
        let server = tokio::spawn(async move {
            if let Ok((stream, _)) = listener.accept().await {
                tokio::time::sleep(Duration::from_secs(5)).await;
                drop(stream);
            }
        });

        let mut options = options_for_test();
        options.target = format!("alice@{}:{}", address.ip(), address.port());
        options.connect_timeout = Some(Duration::from_millis(100));
        let started = tokio::time::Instant::now();
        let result = SshSession::connect(options).await;
        let elapsed = started.elapsed();
        server.abort();

        let Err(error) = result else {
            panic!("stalled listener must time out");
        };
        assert!(elapsed < Duration::from_secs(2), "timeout took {elapsed:?}");
        match error {
            Error::Timeout {
                phase,
                host,
                port,
                timeout,
            } => {
                assert_eq!(phase, TimeoutPhase::Connect);
                assert_eq!(host, address.ip().to_string());
                assert_eq!(port, address.port());
                assert_eq!(timeout, Duration::from_millis(100));
            }
            other => panic!("expected Error::Timeout, got {other:?}"),
        }
    }

    struct RecordingWriter {
        bytes: Vec<u8>,
        flushes: usize,
    }

    impl RecordingWriter {
        fn new() -> Self {
            Self {
                bytes: Vec::new(),
                flushes: 0,
            }
        }
    }

    impl AsyncWrite for RecordingWriter {
        fn poll_write(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<io::Result<usize>> {
            let this = self.get_mut();
            this.bytes.extend_from_slice(buf);
            Poll::Ready(Ok(buf.len()))
        }

        fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            self.get_mut().flushes += 1;
            Poll::Ready(Ok(()))
        }

        fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    async fn connect_for_shell(
        directory: &TempDir,
        config: ServerConfig,
    ) -> (Arc<TestServer>, SshSession) {
        let key = PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).expect("key generation");
        let key_path = directory.path().join("id_ed25519");
        std::fs::write(
            &key_path,
            key.to_openssh(LineEnding::LF)
                .expect("key encodes")
                .as_str(),
        )
        .expect("key writes");
        let public_key = key
            .public_key()
            .to_openssh()
            .expect("public key encodes")
            .into_bytes();
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_key),
            ..config
        })
        .await;
        let known_hosts_path = directory.path().join("known_hosts");
        std::fs::write(
            &known_hosts_path,
            known_hosts_line("127.0.0.1", server.port, &server.host_key),
        )
        .expect("known_hosts writes");

        let mut options = options_for_test();
        options.target = format!("alice@127.0.0.1:{}", server.port);
        options.key_path = Some(key_path.to_str().expect("temp path is UTF-8").to_owned());
        options.known_hosts_path = Some(known_hosts_path);
        let session = SshSession::connect(options)
            .await
            .expect("session connects");
        (server, session)
    }

    #[tokio::test]
    async fn shell_helpers_forward_input_output_resize_and_finish_on_server_close() {
        let directory = tempfile::tempdir().expect("temp dir");
        let (server, session) = connect_for_shell(
            &directory,
            ServerConfig {
                exec_stdout: Some(b"bye\n".to_vec()),
                exec_stderr: Some(b"shell-warning\n".to_vec()),
                echo_shell_input: true,
                shell_exit_input: Some(String::from("exit\r")),
                ..Default::default()
            },
        )
        .await;

        let mut channel = session
            .request_shell_channel("xterm-test", 120, 40)
            .await
            .expect("shell channel opens");
        let pty = server
            .handle
            .wait_for_pty("xterm-test", 120, 40)
            .await
            .expect("pty recorded");
        assert_eq!(pty.term, "xterm-test");
        assert_eq!((pty.col_width, pty.row_height), (120, 40));
        assert!(
            server
                .handle
                .wait_for_shell(true)
                .await
                .expect("shell recorded")
                .accepted
        );

        let (sender, mut receiver) = mpsc::unbounded_channel();
        sender
            .send(LocalEvent::Input(b"hello\r".to_vec()))
            .expect("send input");
        sender
            .send(LocalEvent::Resize(100, 30))
            .expect("send resize");
        sender
            .send(LocalEvent::Input(b"exit\r".to_vec()))
            .expect("send exit input");
        let mut stdout = RecordingWriter::new();
        let mut stderr = RecordingWriter::new();
        let result = run_shell_loop(&mut channel, &mut receiver, &mut stdout, &mut stderr).await;
        drop(sender);
        result.expect("server close ends loop successfully");

        assert_eq!(stdout.bytes, b"hello\rexit\rbye\n");
        assert!(stdout.flushes > 0);
        assert_eq!(stderr.bytes, b"shell-warning\n");
        assert!(stderr.flushes > 0);
        assert!(
            server
                .handle
                .wait_for_input(b"hello\r")
                .await
                .expect("input recorded")
                .extended
                .is_none()
        );
        assert!(
            server
                .handle
                .wait_for_input(b"exit\r")
                .await
                .expect("exit input recorded")
                .extended
                .is_none()
        );
        let resize = server
            .handle
            .wait_for_window_change(100, 30)
            .await
            .expect("resize recorded");
        assert_eq!((resize.cols, resize.rows), (100, 30));

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn shell_helpers_surface_rejected_shell_request() {
        let directory = tempfile::tempdir().expect("temp dir");
        let (server, session) = connect_for_shell(
            &directory,
            ServerConfig {
                reject_shell: true,
                ..Default::default()
            },
        )
        .await;

        let mut channel = session
            .request_shell_channel("xterm-test", 80, 24)
            .await
            .expect("channel opens before shell reply");
        assert!(
            !server
                .handle
                .wait_for_shell(false)
                .await
                .expect("rejected shell recorded")
                .accepted
        );

        let (sender, mut receiver) = mpsc::unbounded_channel();
        let mut stdout = RecordingWriter::new();
        let mut stderr = RecordingWriter::new();
        let result = run_shell_loop(&mut channel, &mut receiver, &mut stdout, &mut stderr).await;
        drop(sender);
        let error = result.expect_err("rejected shell must fail");
        assert!(
            error.to_string().contains("server rejected shell request"),
            "unexpected error: {error}"
        );

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn shell_channel_streams_output_input_resize_and_close() {
        let directory = tempfile::tempdir().expect("temp dir");
        let (server, session) = connect_for_shell(
            &directory,
            ServerConfig {
                exec_stdout: Some(b"bye\n".to_vec()),
                exec_stderr: Some(b"shell-warning\n".to_vec()),
                echo_shell_input: true,
                shell_exit_input: Some(String::from("exit\r")),
                ..Default::default()
            },
        )
        .await;

        let mut channel = session
            .open_shell_channel("xterm-gui", 100, 30)
            .await
            .expect("shell channel opens");
        assert!(
            server
                .handle
                .wait_for_pty("xterm-gui", 100, 30)
                .await
                .is_some()
        );
        assert!(
            server
                .handle
                .wait_for_shell(true)
                .await
                .expect("shell recorded")
                .accepted
        );

        channel.write(b"hello\r").expect("input queues");
        channel.resize(90, 25).expect("resize queues");
        channel.write(b"exit\r").expect("exit input queues");

        let mut output = Vec::new();
        let mut error_output = Vec::new();
        let closed = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match channel.next_event().await {
                    Some(ShellEvent::Output(data)) => output.extend_from_slice(&data),
                    Some(ShellEvent::ErrorOutput(data)) => error_output.extend_from_slice(&data),
                    Some(ShellEvent::Closed) => break true,
                    Some(ShellEvent::Failed(error)) => panic!("shell failed: {error}"),
                    None => break false,
                }
            }
        })
        .await
        .expect("shell events finish before timeout");

        assert!(closed, "shell must emit a closed event");
        assert_eq!(output, b"hello\rexit\rbye\n");
        assert_eq!(error_output, b"shell-warning\n");
        assert!(server.handle.wait_for_input(b"hello\r").await.is_some());
        assert!(server.handle.wait_for_input(b"exit\r").await.is_some());
        assert!(server.handle.wait_for_window_change(90, 25).await.is_some());
        assert!(channel.next_event().await.is_none());

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn shell_channel_reports_rejected_shell_request() {
        let directory = tempfile::tempdir().expect("temp dir");
        let (server, session) = connect_for_shell(
            &directory,
            ServerConfig {
                reject_shell: true,
                ..Default::default()
            },
        )
        .await;

        let mut channel = session
            .open_shell_channel("xterm-gui", 80, 24)
            .await
            .expect("channel opens before shell reply");
        assert!(
            !server
                .handle
                .wait_for_shell(false)
                .await
                .expect("rejected shell recorded")
                .accepted
        );

        let event = tokio::time::timeout(Duration::from_secs(10), channel.next_event())
            .await
            .expect("failure event before timeout")
            .expect("failure event present");
        match event {
            ShellEvent::Failed(error) => assert!(
                error.to_string().contains("server rejected shell request"),
                "unexpected error: {error}"
            ),
            other => panic!("unexpected shell event: {other:?}"),
        }
        assert!(channel.next_event().await.is_none());

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn shell_channel_close_stops_driver_and_rejects_later_commands() {
        let directory = tempfile::tempdir().expect("temp dir");
        let (server, session) = connect_for_shell(&directory, ServerConfig::default()).await;

        let mut channel = session
            .open_shell_channel("xterm-gui", 80, 24)
            .await
            .expect("shell channel opens");
        assert!(
            server
                .handle
                .wait_for_shell(true)
                .await
                .expect("shell recorded")
                .accepted
        );

        channel.close().expect("close queues");
        let closed = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match channel.next_event().await {
                    Some(ShellEvent::Closed) => break true,
                    Some(ShellEvent::Output(_)) | Some(ShellEvent::ErrorOutput(_)) => {}
                    Some(ShellEvent::Failed(error)) => panic!("close failed: {error}"),
                    None => break false,
                }
            }
        })
        .await
        .expect("close event before timeout");
        assert!(closed, "local close must emit closed");
        assert!(channel.next_event().await.is_none());

        let write_error = channel
            .write(b"late")
            .expect_err("write after driver stop must fail");
        assert!(
            write_error.to_string().contains("shell channel is closed"),
            "unexpected error: {write_error}"
        );
        let resize_error = channel
            .resize(10, 10)
            .expect_err("resize after driver stop must fail");
        assert!(
            resize_error.to_string().contains("shell channel is closed"),
            "unexpected error: {resize_error}"
        );

        session.close().await.expect("session closes");
    }
}
