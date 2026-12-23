use crate::client::SSHClient;
use crate::config::Config;
use crate::{AuthPrompt, KeyboardInteractiveChallenge, KeyboardInteractiveHandler};
use crossterm::event::{Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use omnissh_core::{Error, Result};
use russh::client::{AuthResult, KeyboardInteractiveAuthResponse};
use russh::keys::ssh_key::certificate::CertType;
use russh::keys::{PrivateKeyWithHashAlg, load_openssh_certificate, load_secret_key};
use russh::{ChannelMsg, MethodKind, MethodSet};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::mpsc;

pub(crate) struct Session {
    session: russh::client::Handle<SSHClient>,
}

impl Session {
    pub async fn connect(
        client_config: Config,
        keyboard_interactive_handler: Option<KeyboardInteractiveHandler>,
    ) -> Result<Self> {
        let config = russh::client::Config::default();
        let config = Arc::new(config);
        let sh = SSHClient::new(client_config.host().to_string(), client_config.port())?;
        let mut session = russh::client::connect(config, client_config.to_socket_addrs(), sh)
            .await
            .map_err(Error::from)?;

        authenticate(
            &mut session,
            &client_config,
            keyboard_interactive_handler.as_ref(),
        )
        .await?;

        Ok(Self { session })
    }

    pub async fn shell(&mut self) -> Result<()> {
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

    pub async fn close(&mut self) -> Result<()> {
        self.session
            .disconnect(russh::Disconnect::ByApplication, "", "English")
            .await
            .map_err(|err| Error::remote("disconnect", err))?;

        Ok(())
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
        .name(String::from("omnissh-terminal-input"))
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

async fn authenticate(
    session: &mut russh::client::Handle<SSHClient>,
    config: &Config,
    keyboard_interactive_handler: Option<&KeyboardInteractiveHandler>,
) -> Result<()> {
    let key = match config.key_path() {
        Some(path) => Some(Arc::new(
            load_secret_key(path, None).map_err(|err| Error::remote("load private key", err))?,
        )),
        None => None,
    };

    let cert = match (config.openssh_cert_path(), key.as_deref()) {
        (Some(path), Some(key)) => {
            let cert = load_openssh_certificate(path)
                .map_err(|err| Error::remote("load openssh certificate", err))?;

            if cert.cert_type() != CertType::User {
                return Err(auth_config_error(
                    "openssh_cert_path is not a user certificate",
                ));
            }

            if cert.public_key() != key.public_key().key_data() {
                return Err(auth_config_error(
                    "openssh certificate does not match private key",
                ));
            }

            Some(cert)
        }
        (Some(_), None) => {
            return Err(auth_config_error("openssh_cert_path requires key_path"));
        }
        (None, _) => None,
    };

    let rsa_hash = if key.is_some() {
        session
            .best_supported_rsa_hash()
            .await
            .map_err(|err| Error::remote("negotiate rsa hash", err))?
            .flatten()
    } else {
        None
    };

    let password = config.password();

    let available: Vec<MethodKind> = [
        (MethodKind::PublicKey, key.is_some()),
        (MethodKind::Password, password.is_some()),
        (
            MethodKind::KeyboardInteractive,
            keyboard_interactive_handler.is_some(),
        ),
    ]
    .into_iter()
    .filter_map(|(kind, exists)| exists.then_some(kind))
    .collect();

    let explicit = config.authenticate_method();
    let mut method = match explicit {
        Some(method) => {
            if !available.contains(&method) {
                return Err(auth_config_error(
                    "configured authentication method has no usable credential or handler",
                ));
            }
            method
        }
        None => *available.first().ok_or_else(|| {
            auth_config_error(
                "configured authentication method has no available credential or handler",
            )
        })?,
    };

    let mut tried = Vec::new();
    let mut allow_fallback = explicit.is_none();

    loop {
        tried.push(method);

        let result = match method {
            MethodKind::PublicKey => {
                let key = key
                    .as_ref()
                    .ok_or_else(|| auth_config_error("key_path is required for publickey"))?;

                let key = PrivateKeyWithHashAlg::new(Arc::clone(key), rsa_hash);

                match cert.as_ref() {
                    Some(cert) => session
                        .authenticate_openssh_cert(config.user(), key, cert.clone())
                        .await
                        .map_err(|err| Error::remote("authenticate with certificate", err))?,
                    None => session
                        .authenticate_publickey(config.user(), key)
                        .await
                        .map_err(|err| Error::remote("authenticate with publickey", err))?,
                }
            }
            MethodKind::Password => {
                let password = password
                    .ok_or_else(|| auth_config_error("password is required for password auth"))?;
                session
                    .authenticate_password(config.user(), password)
                    .await
                    .map_err(|err| Error::remote("authenticate with password", err))?
            }
            MethodKind::KeyboardInteractive => {
                let handler = keyboard_interactive_handler.ok_or_else(|| {
                    auth_config_error(
                        "keyboard_interactive_handler is required for keyboard-interactive",
                    )
                })?;
                authenticate_keyboard_interactive(session, config.user(), handler).await?
            }
            _ => return Err(auth_config_error("unsupported authentication method")),
        };

        let (partial_success, remaining_methods) = match result {
            AuthResult::Success => return Ok(()),
            AuthResult::Failure {
                partial_success,
                remaining_methods,
            } => (partial_success, remaining_methods),
        };

        if !partial_success && !allow_fallback {
            return Err(auth_failed(&tried, &remaining_methods));
        }

        let Some(next) = available
            .iter()
            .copied()
            .find(|candidate| remaining_methods.contains(candidate) && !tried.contains(candidate))
        else {
            return Err(auth_failed(&tried, &remaining_methods));
        };

        method = next;
        allow_fallback = true;
    }
}

async fn authenticate_keyboard_interactive(
    session: &mut russh::client::Handle<SSHClient>,
    user: &str,
    handler: &KeyboardInteractiveHandler,
) -> Result<AuthResult> {
    let mut response = session
        .authenticate_keyboard_interactive_start(user, None::<String>)
        .await
        .map_err(|err| Error::remote("start keyboard-interactive authentication", err))?;

    loop {
        match response {
            KeyboardInteractiveAuthResponse::Success => return Ok(AuthResult::Success),
            KeyboardInteractiveAuthResponse::Failure {
                partial_success,
                remaining_methods,
            } => {
                return Ok(AuthResult::Failure {
                    partial_success,
                    remaining_methods,
                });
            }
            KeyboardInteractiveAuthResponse::InfoRequest {
                name,
                instructions,
                prompts,
            } => {
                let challenge = KeyboardInteractiveChallenge {
                    name,
                    instructions,
                    prompts: prompts
                        .into_iter()
                        .map(|prompt| AuthPrompt {
                            prompt: prompt.prompt,
                            echo: prompt.echo,
                        })
                        .collect(),
                };
                let prompt_count = challenge.prompts.len();
                let handler = Arc::clone(handler);
                let responses = tokio::task::spawn_blocking(move || handler(&challenge))
                    .await
                    .map_err(|err| Error::remote("answer keyboard-interactive prompt", err))?
                    .map_err(|err| Error::remote("answer keyboard-interactive prompt", err))?;

                if responses.len() != prompt_count {
                    return Err(auth_config_error(
                        "keyboard-interactive handler returned wrong number of responses",
                    ));
                }

                response = session
                    .authenticate_keyboard_interactive_respond(responses)
                    .await
                    .map_err(|err| {
                        Error::remote("respond to keyboard-interactive authentication", err)
                    })?;
            }
        }
    }
}

fn auth_config_error(message: &str) -> Error {
    Error::remote(
        "authenticate",
        std::io::Error::new(std::io::ErrorKind::InvalidInput, message),
    )
}

fn auth_failed(tried: &[MethodKind], remaining: &MethodSet) -> Error {
    Error::remote(
        "authenticate",
        std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("authentication failed; tried {tried:?}, server allows {remaining:?}"),
        ),
    )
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
}
