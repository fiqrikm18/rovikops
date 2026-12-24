use crate::auth;
use crate::client::SSHClient;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::{ConnectOptions, Prompts};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use russh::ChannelMsg;
use std::future::Future;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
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

/// An authenticated SSH connection.
///
/// Creating a session owns host-key verification and authentication. Use
/// [`execute`](Self::execute) to run a command, [`open_shell`](Self::open_shell)
/// to run an interactive terminal session, and [`close`](Self::close) to
/// disconnect. Call [`reconnect`](Self::reconnect) to build a fresh connection
/// from the retained settings; operations never retry on their own. The handle
/// can be shared for additional channels on the same connection.
pub struct SshSession {
    session: russh::client::Handle<SSHClient>,
    settings: SessionSettings,
}

impl SshSession {
    /// Connect to the configured target, verify its host key, and authenticate.
    ///
    /// `options` supplies the target, credentials, limits, and any prompts.
    /// Prompt callbacks run on blocking worker threads. The lowered settings
    /// are retained for [`reconnect`](Self::reconnect).
    pub async fn connect(options: ConnectOptions) -> Result<Self> {
        let settings = lower_options(options);
        let session = settings.open_connection().await?;

        Ok(Self { session, settings })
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

    /// Open and authenticate a new connection using the retained settings.
    ///
    /// On success the old connection is disconnected best effort and
    /// replaced. On failure the old handle stays in place, though it may
    /// already be dead.
    pub async fn reconnect(&mut self) -> Result<()> {
        let session = self.settings.open_connection().await?;
        let previous = std::mem::replace(&mut self.session, session);
        let _ = previous
            .disconnect(russh::Disconnect::ByApplication, "", "English")
            .await;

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

        let mut channel = self
            .session
            .channel_open_session()
            .await
            .map_err(|err| Error::remote("open shell channel", err))?;
        channel
            .request_pty(false, &term, u32::from(cols), u32::from(rows), 0, 0, &[])
            .await
            .map_err(|err| Error::remote("request pty", err))?;
        channel
            .request_shell(true)
            .await
            .map_err(|err| Error::remote("request shell", err))?;

        let (mut local_events, _terminal_input) = spawn_input_thread()?;
        let mut stdout = tokio::io::stdout();
        let mut stderr = tokio::io::stderr();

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

    /// Disconnect from the server.
    ///
    /// Returns an error if the disconnect request cannot be sent.
    pub async fn close(&self) -> Result<()> {
        self.session
            .disconnect(russh::Disconnect::ByApplication, "", "English")
            .await
            .map_err(|err| Error::remote("disconnect", err))?;

        Ok(())
    }
}

struct SessionSettings {
    config: Config,
    prompts: Prompts,
    connect_timeout: Option<Duration>,
    auth_timeout: Option<Duration>,
    keepalive_interval: Option<Duration>,
    keepalive_max: usize,
}

impl SessionSettings {
    fn russh_config(&self) -> russh::client::Config {
        russh::client::Config {
            keepalive_interval: self.keepalive_interval,
            keepalive_max: self.keepalive_max,
            ..Default::default()
        }
    }

    async fn open_connection(&self) -> Result<russh::client::Handle<SSHClient>> {
        let handler = SSHClient::new(
            self.config.host().to_string(),
            self.config.port(),
            self.prompts.host_key_confirmation.clone(),
        )?;
        let mut session = run_with_timeout(self.connect_timeout, "connect", async {
            russh::client::connect(
                Arc::new(self.russh_config()),
                self.config.to_socket_addrs(),
                handler,
            )
            .await
            .map_err(Error::from)
        })
        .await?;

        run_with_timeout(self.auth_timeout, "authenticate", async {
            auth::authenticate(&mut session, &self.config, &self.prompts).await
        })
        .await?;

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
    context: &'static str,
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
        Err(_) => Err(Error::remote(
            context,
            io::Error::new(io::ErrorKind::TimedOut, "timed out"),
        )),
    }
}

fn lower_options(options: ConnectOptions) -> SessionSettings {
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
        password_prompt,
        passphrase_prompt,
        keyboard_interactive_handler,
        host_key_confirmation_handler,
    } = options;

    let mut config = Config::from_target(target);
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

    SessionSettings {
        config,
        prompts,
        connect_timeout,
        auth_timeout,
        keepalive_interval,
        keepalive_max,
    }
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
            password_prompt: None,
            passphrase_prompt: None,
            keyboard_interactive_handler: None,
            host_key_confirmation_handler: None,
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
            password_prompt: None,
            passphrase_prompt: None,
            keyboard_interactive_handler: None,
            host_key_confirmation_handler: None,
        });

        assert_eq!(settings.config.user(), "deploy");
        assert_eq!(settings.config.host(), "example.com");
        assert_eq!(settings.config.port(), 2222);
        assert_eq!(settings.config.password(), Some("secret"));
        assert_eq!(settings.config.key_path(), Some("id_ed25519"));
        assert_eq!(
            settings.config.openssh_cert_path(),
            Some("id_ed25519-cert.pub")
        );
        assert_eq!(
            settings.config.authenticate_method(),
            Some(russh::MethodKind::Password)
        );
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
            password_prompt: Some(Arc::new(|_, _| Ok(String::from("password")))),
            passphrase_prompt: Some(Arc::new(|_| Ok(String::from("passphrase")))),
            keyboard_interactive_handler: Some(Arc::new(|_| Ok(Vec::new()))),
            host_key_confirmation_handler: Some(Arc::new(|_| Ok(true))),
        });

        assert!(settings.prompts.password.is_some());
        assert!(settings.prompts.passphrase.is_some());
        assert!(settings.prompts.keyboard_interactive.is_some());
        assert!(settings.prompts.host_key_confirmation.is_some());
    }

    #[test]
    fn retained_settings_build_the_same_reconnect_client_config() {
        let mut options = options_for_test();
        options.keepalive_interval = Some(Duration::from_secs(12));
        options.keepalive_max = 5;
        options.connect_timeout = Some(Duration::from_secs(3));
        options.auth_timeout = Some(Duration::from_secs(7));

        let settings = lower_options(options);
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
        let value = run_with_timeout(None, "connect", async { Ok(7) })
            .await
            .expect("future result");

        assert_eq!(value, 7);
    }

    #[tokio::test]
    async fn timeout_helper_reports_timed_out_source() {
        let result = run_with_timeout(
            Some(Duration::from_millis(10)),
            "connect",
            std::future::pending::<Result<()>>(),
        )
        .await;

        let Err(error) = result else {
            panic!("pending future must time out");
        };
        assert!(error.to_string().starts_with("connect:"));
        let source = std::error::Error::source(&error).expect("timeout source");
        let io_error = source.downcast_ref::<io::Error>().expect("io error source");
        assert_eq!(io_error.kind(), io::ErrorKind::TimedOut);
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
        assert!(error.to_string().starts_with("connect:"));
        let source = std::error::Error::source(&error).expect("timeout source");
        let io_error = source.downcast_ref::<io::Error>().expect("io error source");
        assert_eq!(io_error.kind(), io::ErrorKind::TimedOut);
    }
}
