use crate::auth;
use crate::client::SSHClient;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::{ConnectOptions, Prompts};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use russh::ChannelMsg;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

/// An authenticated SSH connection.
///
/// Creating a session owns host-key verification and authentication. Use
/// [`open_shell`](Self::open_shell) to run an interactive terminal session and
/// [`close`](Self::close) to disconnect. The handle can be shared for
/// additional channels on the same connection.
pub struct SshSession {
    session: russh::client::Handle<SSHClient>,
}

impl SshSession {
    /// Connect to the configured target, verify its host key, and authenticate.
    ///
    /// `options` supplies the target, credentials, and any prompts. Prompt
    /// callbacks run on blocking worker threads.
    pub async fn connect(options: ConnectOptions) -> Result<Self> {
        let (client_config, prompts) = lower_options(options);
        let config = Arc::new(russh::client::Config::default());
        let sh = SSHClient::new(
            client_config.host().to_string(),
            client_config.port(),
            prompts.host_key_confirmation.clone(),
        )?;
        let mut session = russh::client::connect(config, client_config.to_socket_addrs(), sh)
            .await
            .map_err(Error::from)?;

        auth::authenticate(&mut session, &client_config, &prompts).await?;

        Ok(Self { session })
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

fn lower_options(options: ConnectOptions) -> (Config, Prompts) {
    let ConnectOptions {
        target,
        password,
        key_path,
        openssh_cert_path,
        authenticate_method,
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

    (config, prompts)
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

    #[test]
    fn lower_options_preserves_config_fields() {
        let (config, prompts) = lower_options(ConnectOptions {
            target: String::from("deploy@example.com:2222"),
            password: Some(String::from("secret")),
            key_path: Some(String::from("id_ed25519")),
            openssh_cert_path: Some(String::from("id_ed25519-cert.pub")),
            authenticate_method: Some(crate::AuthMethod::Password),
            password_prompt: None,
            passphrase_prompt: None,
            keyboard_interactive_handler: None,
            host_key_confirmation_handler: None,
        });

        assert_eq!(config.user(), "deploy");
        assert_eq!(config.host(), "example.com");
        assert_eq!(config.port(), 2222);
        assert_eq!(config.password(), Some("secret"));
        assert_eq!(config.key_path(), Some("id_ed25519"));
        assert_eq!(config.openssh_cert_path(), Some("id_ed25519-cert.pub"));
        assert_eq!(
            config.authenticate_method(),
            Some(russh::MethodKind::Password)
        );
        assert!(prompts.password.is_none());
        assert!(prompts.passphrase.is_none());
        assert!(prompts.keyboard_interactive.is_none());
        assert!(prompts.host_key_confirmation.is_none());
    }

    #[test]
    fn lower_options_moves_prompt_callbacks() {
        let (_, prompts) = lower_options(ConnectOptions {
            target: String::from("alice@example.com"),
            password: None,
            key_path: None,
            openssh_cert_path: None,
            authenticate_method: None,
            password_prompt: Some(Arc::new(|_, _| Ok(String::from("password")))),
            passphrase_prompt: Some(Arc::new(|_| Ok(String::from("passphrase")))),
            keyboard_interactive_handler: Some(Arc::new(|_| Ok(Vec::new()))),
            host_key_confirmation_handler: Some(Arc::new(|_| Ok(true))),
        });

        assert!(prompts.password.is_some());
        assert!(prompts.passphrase.is_some());
        assert!(prompts.keyboard_interactive.is_some());
        assert!(prompts.host_key_confirmation.is_some());
    }
}
