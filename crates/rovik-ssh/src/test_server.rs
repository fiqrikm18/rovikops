//! Test-only embedded SSH server harness.
//!
//! Uses `russh::server` directly (no new dependency) to run a real SSH
//! server on `127.0.0.1:0` for end-to-end tests. All filesystem inputs
//! (host keys, known_hosts, keys, configs) are isolated in temporary
//! directories; the harness never touches `~/.ssh` or environment
//! variables.

use russh::keys::key::safe_rng;
use russh::keys::{Algorithm, PrivateKey, PublicKey};
use russh::server::{Auth, Config, Handler, Server, Session};
use russh::{Channel, ChannelId, ChannelMsg, ChannelOpenFailure};
use std::borrow::Cow;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Notify;

const WAIT_TIMEOUT: Duration = Duration::from_secs(10);

/// A recorded authentication attempt.
#[derive(Debug, Clone)]
pub struct AuthAttempt {
    /// Authentication method name (`none`, `password`, `publickey`, `keyboard-interactive`).
    pub method: String,
    /// SSH user name.
    pub user: String,
    /// Whether the attempt was accepted.
    pub accepted: bool,
}

/// Recorded PTY request details.
#[derive(Debug, Clone)]
pub struct PtyRequest {
    /// Terminal type requested by the client.
    pub term: String,
    /// Requested terminal width in columns.
    pub col_width: u32,
    /// Requested terminal height in rows.
    pub row_height: u32,
}

/// Recorded window-change details.
#[derive(Debug, Clone)]
pub struct WindowChange {
    /// New terminal width in columns.
    pub cols: u32,
    /// New terminal height in rows.
    pub rows: u32,
}

/// Recorded shell request.
#[derive(Debug, Clone)]
pub struct ShellRequest {
    /// Whether the server accepted the shell request.
    pub accepted: bool,
}

/// Recorded exec request.
#[derive(Debug, Clone)]
pub struct ExecRequest {
    /// Command string requested by the client.
    pub command: String,
    /// Whether the server accepted the exec request.
    pub accepted: bool,
}

/// Recorded channel data.
#[derive(Debug, Clone)]
pub struct ChannelData {
    /// Bytes received on the channel.
    pub data: Vec<u8>,
    /// Extended data type, with `Some(1)` meaning stderr.
    pub extended: Option<u32>,
}

/// Shared observable state for a test server.
pub struct ServerState {
    /// Peer addresses of accepted connections, in accept order.
    pub connections: Mutex<Vec<SocketAddr>>,
    /// Recorded authentication attempts, in completion order.
    pub auth_attempts: Mutex<Vec<AuthAttempt>>,
    /// Recorded PTY requests.
    pub pty_requests: Mutex<Vec<PtyRequest>>,
    /// Recorded shell requests.
    pub shell_requests: Mutex<Vec<ShellRequest>>,
    /// Recorded exec requests.
    pub exec_requests: Mutex<Vec<ExecRequest>>,
    /// Recorded window changes.
    pub window_changes: Mutex<Vec<WindowChange>>,
    /// Recorded client channel data (normal and extended).
    pub channel_data: Mutex<Vec<ChannelData>>,
    /// Direct-tcpip connections opened by the server, keyed by (host, port).
    pub tcpip_connections: Mutex<Vec<(String, u32)>>,
    /// Wakes observers whenever any recorded state changes.
    pub notify: Notify,
    /// Live server behavior configuration.
    pub config: Mutex<ServerConfig>,
}

impl ServerState {
    fn new(config: ServerConfig) -> Self {
        Self {
            connections: Mutex::new(Vec::new()),
            auth_attempts: Mutex::new(Vec::new()),
            pty_requests: Mutex::new(Vec::new()),
            shell_requests: Mutex::new(Vec::new()),
            exec_requests: Mutex::new(Vec::new()),
            window_changes: Mutex::new(Vec::new()),
            channel_data: Mutex::new(Vec::new()),
            tcpip_connections: Mutex::new(Vec::new()),
            notify: Notify::new(),
            config: Mutex::new(config),
        }
    }

    fn record_auth(&self, method: &str, user: &str, accepted: bool) {
        self.auth_attempts
            .lock()
            .expect("auth attempts lock")
            .push(AuthAttempt {
                method: method.to_string(),
                user: user.to_string(),
                accepted,
            });
        self.notify.notify_waiters();
    }

    async fn wait_until<T>(&self, mut check: impl FnMut(&ServerState) -> Option<T>) -> Option<T> {
        let deadline = tokio::time::Instant::now() + WAIT_TIMEOUT;
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if let Some(value) = check(self) {
                return Some(value);
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return None;
            }
        }
    }
}

/// Behavior configuration for a test server's connections.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ServerConfig {
    /// Accepted public key bytes (OpenSSH format) for public-key auth.
    pub accepted_pubkey: Option<Vec<u8>>,
    /// Accepted password for password auth.
    pub accepted_password: Option<String>,
    /// Accepted keyboard-interactive responses (in order).
    pub accepted_kbi_responses: Option<Vec<String>>,
    /// Delay in milliseconds before answering any auth request.
    pub auth_delay_ms: u64,
    /// Stdout to send on exec or shell exit.
    pub exec_stdout: Option<Vec<u8>>,
    /// Stderr (type 1) to send on exec or shell exit.
    pub exec_stderr: Option<Vec<u8>>,
    /// Exit status to send on exec or shell exit.
    pub exec_exit_status: Option<u32>,
    /// Whether to reject exec requests.
    pub reject_exec: bool,
    /// Whether to reject shell requests.
    pub reject_shell: bool,
    /// Whether to echo shell input back on the channel.
    pub echo_shell_input: bool,
    /// Input that closes the shell after sending configured output.
    pub shell_exit_input: Option<String>,
}

/// Handle to a running test server. Tests use this to observe the server and
/// wait for expected events.
pub struct TestServerHandle {
    /// Shared observations recorded by the server.
    pub state: Arc<ServerState>,
}

impl TestServerHandle {
    /// Wait until at least `count` connections have been accepted.
    pub async fn wait_for_connections(&self, count: usize) -> Option<Vec<SocketAddr>> {
        self.state
            .wait_until(|state| {
                let connections = state.connections.lock().expect("connections lock");
                (connections.len() >= count).then(|| connections.clone())
            })
            .await
    }

    /// Wait for an auth attempt matching the predicate, with a timeout.
    pub async fn wait_for_auth(
        &self,
        method: &str,
        user: &str,
        accepted: bool,
    ) -> Option<AuthAttempt> {
        self.state
            .wait_until(|state| {
                let attempts = state.auth_attempts.lock().expect("auth attempts lock");
                attempts
                    .iter()
                    .find(|attempt| {
                        attempt.method == method
                            && attempt.user == user
                            && attempt.accepted == accepted
                    })
                    .cloned()
            })
            .await
    }

    /// Wait for a PTY request matching term and dimensions.
    pub async fn wait_for_pty(&self, term: &str, cols: u32, rows: u32) -> Option<PtyRequest> {
        self.state
            .wait_until(|state| {
                let requests = state.pty_requests.lock().expect("pty requests lock");
                requests
                    .iter()
                    .find(|request| {
                        request.term == term
                            && request.col_width == cols
                            && request.row_height == rows
                    })
                    .cloned()
            })
            .await
    }

    /// Wait for a shell request with the given outcome.
    pub async fn wait_for_shell(&self, accepted: bool) -> Option<ShellRequest> {
        self.state
            .wait_until(|state| {
                let requests = state.shell_requests.lock().expect("shell requests lock");
                requests
                    .iter()
                    .find(|request| request.accepted == accepted)
                    .cloned()
            })
            .await
    }

    /// Wait for an exec request matching the command.
    pub async fn wait_for_exec(&self, command: &str) -> Option<ExecRequest> {
        self.state
            .wait_until(|state| {
                let requests = state.exec_requests.lock().expect("exec requests lock");
                requests
                    .iter()
                    .find(|request| request.command == command)
                    .cloned()
            })
            .await
    }

    /// Wait for a window change matching the dimensions.
    pub async fn wait_for_window_change(&self, cols: u32, rows: u32) -> Option<WindowChange> {
        self.state
            .wait_until(|state| {
                let changes = state.window_changes.lock().expect("window changes lock");
                changes
                    .iter()
                    .find(|change| change.cols == cols && change.rows == rows)
                    .cloned()
            })
            .await
    }

    /// Wait for exact normal channel data from the client.
    pub async fn wait_for_input(&self, expected: &[u8]) -> Option<ChannelData> {
        self.state
            .wait_until(|state| {
                let records = state.channel_data.lock().expect("channel data lock");
                records
                    .iter()
                    .find(|record| record.extended.is_none() && record.data == expected)
                    .cloned()
            })
            .await
    }

    /// Wait for a direct-tcpip connection to the given host and port.
    pub async fn wait_for_tcpip(&self, host: &str, port: u32) -> Option<(String, u32)> {
        self.state
            .wait_until(|state| {
                let connections = state
                    .tcpip_connections
                    .lock()
                    .expect("tcpip connections lock");
                connections
                    .iter()
                    .find(|(target_host, target_port)| target_host == host && *target_port == port)
                    .cloned()
            })
            .await
    }
}

/// A running embedded SSH server.
pub struct TestServer {
    /// Observation and configuration handle.
    pub handle: TestServerHandle,
    /// TCP port the server listens on at `127.0.0.1`.
    pub port: u16,
    /// Public half of the freshly generated Ed25519 host key.
    pub host_key: PublicKey,
    server_task: tokio::task::JoinHandle<()>,
}

impl TestServer {
    /// Start a new embedded SSH server on `127.0.0.1:0` with a fresh Ed25519
    /// host key and the given behavior configuration.
    pub async fn start(config: ServerConfig) -> Arc<Self> {
        let host_key = PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519)
            .expect("test server host key generation");
        let host_key_public = host_key.public_key().clone();

        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("test server listener binds");
        let port = listener
            .local_addr()
            .expect("test server local address")
            .port();

        let state = Arc::new(ServerState::new(config));
        let russh_config = Arc::new(Config {
            keys: vec![host_key],
            auth_rejection_time: Duration::ZERO,
            auth_rejection_time_initial: Some(Duration::ZERO),
            ..Default::default()
        });

        let state_for_task = Arc::clone(&state);
        let server_task = tokio::spawn(async move {
            let mut server_impl = TestServerImpl {
                state: state_for_task,
            };
            let running = server_impl.run_on_socket(russh_config, &listener);
            let _ = running.await;
        });

        Arc::new(Self {
            handle: TestServerHandle { state },
            port,
            host_key: host_key_public,
            server_task,
        })
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.server_task.abort();
    }
}

/// Build the `known_hosts` line for a server's host key and nonstandard port.
pub fn known_hosts_line(host: &str, port: u16, key: &PublicKey) -> String {
    let pattern = if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    };
    format!(
        "{pattern} {}\n",
        key.to_openssh().expect("host key encodes")
    )
}

/// `russh::server::Server` implementation that creates per-connection handlers.
struct TestServerImpl {
    state: Arc<ServerState>,
}

impl Server for TestServerImpl {
    type Handler = TestHandler;

    fn new_client(&mut self, peer_addr: Option<SocketAddr>) -> Self::Handler {
        if let Some(peer_addr) = peer_addr {
            self.state
                .connections
                .lock()
                .expect("connections lock")
                .push(peer_addr);
            self.state.notify.notify_waiters();
        }
        TestHandler {
            state: Arc::clone(&self.state),
        }
    }
}

/// Per-connection SSH server handler.
struct TestHandler {
    state: Arc<ServerState>,
}

impl TestHandler {
    fn config(&self) -> ServerConfig {
        self.state.config.lock().expect("config lock").clone()
    }

    async fn delay_auth(&self, config: &ServerConfig) {
        if config.auth_delay_ms > 0 {
            tokio::time::sleep(Duration::from_millis(config.auth_delay_ms)).await;
        }
    }
}

fn public_key_matches(config: &ServerConfig, offered: &PublicKey) -> bool {
    let Some(expected) = config.accepted_pubkey.as_deref() else {
        return false;
    };
    let Ok(expected_text) = std::str::from_utf8(expected) else {
        return false;
    };
    let Ok(expected_key) = PublicKey::from_openssh(expected_text) else {
        return false;
    };
    expected_key.key_data() == offered.key_data()
}

fn send_configured_output(channel: ChannelId, session: &mut Session, config: &ServerConfig) {
    if let Some(stdout) = &config.exec_stdout {
        let _ = session.data(channel, stdout.clone());
    }
    if let Some(stderr) = &config.exec_stderr {
        let _ = session.extended_data(channel, 1, stderr.clone());
    }
    if let Some(status) = config.exec_exit_status {
        let _ = session.exit_status_request(channel, status);
    }
    let _ = session.eof(channel);
    let _ = session.close(channel);
}

async fn proxy_channel_to_tcp(channel: Channel<russh::server::Msg>, stream: TcpStream) {
    let (mut channel_read, channel_write) = channel.split();
    let (mut tcp_read, mut tcp_write) = stream.into_split();

    tokio::select! {
        _ = async {
            while let Some(message) = channel_read.wait().await {
                match message {
                    ChannelMsg::Data { data } => {
                        if tcp_write.write_all(&data).await.is_err() {
                            break;
                        }
                    }
                    ChannelMsg::Eof | ChannelMsg::Close => break,
                    _ => {}
                }
            }
        } => {}
        _ = async {
            let mut buffer = vec![0_u8; 8192];
            loop {
                match tcp_read.read(&mut buffer).await {
                    Ok(0) | Err(_) => break,
                    Ok(read) => {
                        if channel_write
                            .data_bytes(buffer[..read].to_vec())
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                }
            }
        } => {}
    }

    let _ = channel_write.eof().await;
    let _ = channel_write.close().await;
    let _ = tcp_write.shutdown().await;
}

impl Handler for TestHandler {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        let config = self.config();
        self.delay_auth(&config).await;
        let accepted = config
            .accepted_password
            .as_deref()
            .is_some_and(|expected| expected == password);
        self.state.record_auth("password", user, accepted);
        if accepted {
            Ok(Auth::Accept)
        } else {
            Ok(Auth::reject())
        }
    }

    async fn auth_publickey_offered(
        &mut self,
        user: &str,
        offer: russh::server::PublicKeyOffer<'_>,
    ) -> Result<Auth, Self::Error> {
        let config = self.config();
        self.delay_auth(&config).await;
        if public_key_matches(&config, offer.public_key) {
            Ok(Auth::Accept)
        } else {
            self.state.record_auth("publickey", user, false);
            Ok(Auth::reject())
        }
    }

    async fn auth_publickey(
        &mut self,
        user: &str,
        key: russh::server::VerifiedPublicKey<'_>,
    ) -> Result<Auth, Self::Error> {
        let config = self.config();
        self.delay_auth(&config).await;
        let accepted = public_key_matches(&config, key.public_key);
        self.state.record_auth("publickey", user, accepted);
        if accepted {
            Ok(Auth::Accept)
        } else {
            Ok(Auth::reject())
        }
    }

    async fn auth_keyboard_interactive<'a>(
        &'a mut self,
        user: &str,
        _submethods: &str,
        response: Option<russh::server::Response<'a>>,
    ) -> Result<Auth, Self::Error> {
        let answers = response.map(|response| {
            response
                .map(|answer| answer.to_vec())
                .collect::<Vec<Vec<u8>>>()
        });
        let config = self.config();
        self.delay_auth(&config).await;

        match answers {
            None => {
                let Some(expected) = config
                    .accepted_kbi_responses
                    .as_ref()
                    .filter(|expected| !expected.is_empty())
                else {
                    self.state.record_auth("keyboard-interactive", user, false);
                    return Ok(Auth::reject());
                };
                let prompts: Vec<(Cow<'static, str>, bool)> = (0..expected.len())
                    .map(|index| (Cow::Owned(format!("Prompt {}:", index + 1)), false))
                    .collect();
                Ok(Auth::Partial {
                    name: Cow::Borrowed(""),
                    instructions: Cow::Borrowed(""),
                    prompts: Cow::Owned(prompts),
                })
            }
            Some(answers) => {
                let accepted = config
                    .accepted_kbi_responses
                    .as_ref()
                    .is_some_and(|expected| {
                        answers.len() == expected.len()
                            && answers
                                .iter()
                                .zip(expected)
                                .all(|(answer, expected)| answer.as_slice() == expected.as_bytes())
                    });
                self.state
                    .record_auth("keyboard-interactive", user, accepted);
                if accepted {
                    Ok(Auth::Accept)
                } else {
                    Ok(Auth::reject())
                }
            }
        }
    }

    async fn channel_open_session(
        &mut self,
        _channel: Channel<russh::server::Msg>,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        reply.accept().await;
        Ok(())
    }

    async fn channel_open_direct_tcpip(
        &mut self,
        channel: Channel<russh::server::Msg>,
        host_to_connect: &str,
        port_to_connect: u32,
        _originator_address: &str,
        _originator_port: u32,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        let stream = match u16::try_from(port_to_connect) {
            Ok(port) => TcpStream::connect((host_to_connect, port)).await,
            Err(_) => Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "port out of range",
            )),
        };
        let Ok(stream) = stream else {
            reply.reject(ChannelOpenFailure::ConnectFailed).await;
            return Ok(());
        };
        self.state
            .tcpip_connections
            .lock()
            .expect("tcpip connections lock")
            .push((host_to_connect.to_string(), port_to_connect));
        self.state.notify.notify_waiters();
        reply.accept().await;
        tokio::spawn(proxy_channel_to_tcp(channel, stream));
        Ok(())
    }

    async fn data(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let config = self.config();
        let should_exit = config
            .shell_exit_input
            .as_deref()
            .is_some_and(|input| input.as_bytes() == data);
        self.state
            .channel_data
            .lock()
            .expect("channel data lock")
            .push(ChannelData {
                data: data.to_vec(),
                extended: None,
            });
        self.state.notify.notify_waiters();

        if config.echo_shell_input {
            let _ = session.data(channel, data.to_vec());
        }
        if should_exit {
            send_configured_output(channel, session, &config);
        }
        Ok(())
    }

    async fn extended_data(
        &mut self,
        _channel: ChannelId,
        code: u32,
        data: &[u8],
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.state
            .channel_data
            .lock()
            .expect("channel data lock")
            .push(ChannelData {
                data: data.to_vec(),
                extended: Some(code),
            });
        self.state.notify.notify_waiters();
        Ok(())
    }

    async fn pty_request(
        &mut self,
        channel: ChannelId,
        term: &str,
        col_width: u32,
        row_height: u32,
        _pix_width: u32,
        _pix_height: u32,
        _modes: &[(russh::Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.state
            .pty_requests
            .lock()
            .expect("pty requests lock")
            .push(PtyRequest {
                term: term.to_string(),
                col_width,
                row_height,
            });
        self.state.notify.notify_waiters();
        let _ = session.channel_success(channel);
        Ok(())
    }

    async fn shell_request(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let config = self.config();
        let accepted = !config.reject_shell;
        self.state
            .shell_requests
            .lock()
            .expect("shell requests lock")
            .push(ShellRequest { accepted });
        self.state.notify.notify_waiters();
        if accepted {
            let _ = session.channel_success(channel);
        } else {
            let _ = session.channel_failure(channel);
        }
        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let config = self.config();
        let command = String::from_utf8_lossy(data).to_string();
        let accepted = !config.reject_exec;
        self.state
            .exec_requests
            .lock()
            .expect("exec requests lock")
            .push(ExecRequest { command, accepted });
        self.state.notify.notify_waiters();

        if !accepted {
            let _ = session.channel_failure(channel);
            return Ok(());
        }

        let _ = session.channel_success(channel);
        send_configured_output(channel, session, &config);
        Ok(())
    }

    async fn window_change_request(
        &mut self,
        channel: ChannelId,
        col_width: u32,
        row_height: u32,
        _pix_width: u32,
        _pix_height: u32,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        self.state
            .window_changes
            .lock()
            .expect("window changes lock")
            .push(WindowChange {
                cols: col_width,
                rows: row_height,
            });
        self.state.notify.notify_waiters();
        let _ = session.channel_success(channel);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AuthMethod, ConnectOptions, Error, SshConfig, SshSession, TimeoutPhase, UnknownHostKey,
    };
    use russh::keys::ssh_key::{HashAlg, LineEnding};
    use std::path::{Path, PathBuf};
    use tokio::time::Instant;

    const USER: &str = "alice";
    const AUTH_TIMEOUT: Duration = Duration::from_millis(100);

    fn generate_key() -> PrivateKey {
        PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).expect("ed25519 key generation")
    }

    fn public_openssh(key: &PrivateKey) -> Vec<u8> {
        key.public_key()
            .to_openssh()
            .expect("public key encodes")
            .into_bytes()
    }

    fn write_private_key(directory: &Path, name: &str, key: &PrivateKey) -> PathBuf {
        let path = directory.join(name);
        std::fs::write(
            &path,
            key.to_openssh(LineEnding::LF)
                .expect("private key encodes")
                .as_str(),
        )
        .expect("private key writes");
        path
    }

    fn write_known_hosts(directory: &Path, lines: &[String]) -> PathBuf {
        let path = directory.join("known_hosts");
        std::fs::write(&path, lines.concat()).expect("known_hosts writes");
        path
    }

    fn options_with_target(target: String, known_hosts_path: &Path) -> ConnectOptions {
        ConnectOptions {
            target,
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
            known_hosts_path: Some(known_hosts_path.to_path_buf()),
        }
    }

    fn base_options(port: u16, key_path: &Path, known_hosts_path: &Path) -> ConnectOptions {
        let mut options = options_with_target(format!("{USER}@127.0.0.1:{port}"), known_hosts_path);
        options.key_path = Some(key_path.to_str().expect("temp path is UTF-8").to_owned());
        options
    }

    fn expect_connect_error(result: crate::Result<SshSession>, message: &str) -> Error {
        match result {
            Ok(_) => panic!("{message}"),
            Err(error) => error,
        }
    }

    fn auth_summaries(server: &TestServer) -> Vec<(String, String, bool)> {
        server
            .handle
            .state
            .auth_attempts
            .lock()
            .expect("auth attempts lock")
            .iter()
            .map(|attempt| {
                (
                    attempt.method.clone(),
                    attempt.user.clone(),
                    attempt.accepted,
                )
            })
            .collect()
    }

    fn write_proxy_config(
        directory: &Path,
        jump: &TestServer,
        target: &TestServer,
        jump_key_path: &Path,
        target_key_path: &Path,
    ) -> (PathBuf, PathBuf) {
        let known_hosts_path = write_known_hosts(
            directory,
            &[
                known_hosts_line("127.0.0.1", jump.port, &jump.host_key),
                known_hosts_line("127.0.0.1", target.port, &target.host_key),
            ],
        );
        let config_path = directory.join("config");
        let config = format!(
            "Host target-alias\n\
             \tHostName 127.0.0.1\n\
             \tPort {}\n\
             \tUser target-user\n\
             \tIdentityFile \"{}\"\n\
             \tProxyJump jump-alias\n\
             Host jump-alias\n\
             \tHostName 127.0.0.1\n\
             \tPort {}\n\
             \tUser jump-user\n\
             \tIdentityFile \"{}\"\n",
            target.port,
            target_key_path.display(),
            jump.port,
            jump_key_path.display(),
        );
        std::fs::write(&config_path, config).expect("config writes");
        (known_hosts_path, config_path)
    }

    fn proxy_options(
        config_path: &Path,
        target_key_path: &Path,
        known_hosts_path: &Path,
    ) -> ConnectOptions {
        let mut options = options_with_target(String::from("target-alias"), known_hosts_path);
        options.ssh_config = Some(SshConfig::from_file(config_path).expect("config parses"));
        options.key_path = Some(
            target_key_path
                .to_str()
                .expect("temp path is UTF-8")
                .to_owned(),
        );
        options
    }

    #[tokio::test]
    async fn connect_trusts_temporary_known_hosts_and_authenticates_with_explicit_key() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let options = base_options(server.port, &key_path, &known_hosts_path);

        let session = SshSession::connect(options)
            .await
            .expect("trusted host connects");

        let connections = server
            .handle
            .wait_for_connections(1)
            .await
            .expect("server accepts connection");
        assert_eq!(connections.len(), 1);
        let attempt = server
            .handle
            .wait_for_auth("publickey", USER, true)
            .await
            .expect("server records accepted publickey auth");
        assert_eq!(attempt.method, "publickey");
        assert_eq!(attempt.user, USER);
        assert!(attempt.accepted);
        assert_eq!(
            auth_summaries(&server),
            vec![(String::from("publickey"), String::from(USER), true)]
        );

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn unknown_host_without_confirmation_handler_is_rejected() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            ..Default::default()
        })
        .await;
        let known_hosts_path = directory.path().join("known_hosts");
        let options = base_options(server.port, &key_path, &known_hosts_path);

        let error = expect_connect_error(
            SshSession::connect(options).await,
            "unknown host must be rejected",
        );

        match error {
            Error::UnknownHostKey { host, port } => {
                assert_eq!(host, "127.0.0.1");
                assert_eq!(port, server.port);
            }
            other => panic!("expected Error::UnknownHostKey, got {other:?}"),
        }
        server
            .handle
            .wait_for_connections(1)
            .await
            .expect("server saw connection");
        assert!(!known_hosts_path.exists());
        assert!(auth_summaries(&server).is_empty());
    }

    #[tokio::test]
    async fn host_key_confirmation_appends_only_to_configured_known_hosts() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            ..Default::default()
        })
        .await;
        let known_hosts_path = directory.path().join("isolated").join("known_hosts");
        let other_known_hosts_path = directory.path().join("other_known_hosts");
        std::fs::write(&other_known_hosts_path, "# untouched\n").expect("other file writes");
        let seen = Arc::new(Mutex::new(Vec::<UnknownHostKey>::new()));
        let handler = {
            let seen = Arc::clone(&seen);
            Arc::new(move |details: &UnknownHostKey| {
                seen.lock().expect("seen lock").push(details.clone());
                Ok(true)
            }) as crate::HostKeyConfirmationHandler
        };
        let mut options = base_options(server.port, &key_path, &known_hosts_path);
        options.host_key_confirmation_handler = Some(handler);

        let session = SshSession::connect(options)
            .await
            .expect("approved host connects");

        let seen = seen.lock().expect("seen lock").clone();
        assert_eq!(seen.len(), 1);
        assert_eq!(seen[0].host, "127.0.0.1");
        assert_eq!(seen[0].port, server.port);
        assert_eq!(seen[0].algorithm, "ssh-ed25519");
        assert_eq!(
            seen[0].fingerprint,
            server.host_key.fingerprint(HashAlg::Sha256).to_string()
        );
        let expected = known_hosts_line("127.0.0.1", server.port, &server.host_key);
        assert_eq!(
            std::fs::read_to_string(&known_hosts_path).expect("configured known_hosts readable"),
            expected
        );
        assert_eq!(
            std::fs::read_to_string(&other_known_hosts_path).expect("other known_hosts readable"),
            "# untouched\n"
        );
        server
            .handle
            .wait_for_auth("publickey", USER, true)
            .await
            .expect("auth proceeds after approval");

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn auth_falls_back_publickey_then_password_then_keyboard_interactive() {
        let directory = tempfile::tempdir().expect("temp dir");
        let rejected_key = generate_key();
        let key_path = write_private_key(directory.path(), "rejected", &rejected_key);
        let accepted_key = generate_key();
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&accepted_key)),
            accepted_password: Some(String::from("correct-password")),
            accepted_kbi_responses: Some(vec![String::from("one-time-code")]),
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let challenges = Arc::new(Mutex::new(Vec::new()));
        let handler: crate::KeyboardInteractiveHandler = {
            let challenges = Arc::clone(&challenges);
            Arc::new(move |challenge| {
                challenges
                    .lock()
                    .expect("challenges lock")
                    .push(challenge.clone());
                Ok(vec![String::from("one-time-code")])
            })
        };
        let mut options = base_options(server.port, &key_path, &known_hosts_path);
        options.password = Some(String::from("wrong-password"));
        options.keyboard_interactive_handler = Some(handler);

        let session = SshSession::connect(options)
            .await
            .expect("fallback reaches keyboard-interactive");

        server
            .handle
            .wait_for_auth("keyboard-interactive", USER, true)
            .await
            .expect("keyboard-interactive accepted");
        let attempts = auth_summaries(&server);
        assert_eq!(
            attempts,
            vec![
                (String::from("publickey"), String::from(USER), false),
                (String::from("password"), String::from(USER), false),
                (
                    String::from("keyboard-interactive"),
                    String::from(USER),
                    true
                ),
            ]
        );
        let challenges = challenges.lock().expect("challenges lock").clone();
        assert_eq!(challenges.len(), 1);
        assert_eq!(challenges[0].prompts.len(), 1);
        assert_eq!(challenges[0].prompts[0].prompt, "Prompt 1:");
        assert!(!challenges[0].prompts[0].echo);

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn forced_wrong_password_returns_authentication_failed_without_fallback() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            accepted_password: Some(String::from("correct-password")),
            accepted_kbi_responses: Some(vec![String::from("code")]),
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let mut options = base_options(server.port, &key_path, &known_hosts_path);
        options.password = Some(String::from("wrong-password"));
        options.authenticate_method = Some(AuthMethod::Password);
        options.keyboard_interactive_handler = Some(Arc::new(|_| Ok(vec![String::from("code")])));

        let error = expect_connect_error(
            SshSession::connect(options).await,
            "wrong password must fail",
        );

        match error {
            Error::AuthenticationFailed {
                user,
                host,
                port,
                tried,
                remaining,
            } => {
                assert_eq!(user, USER);
                assert_eq!(host, "127.0.0.1");
                assert_eq!(port, server.port);
                assert_eq!(tried, vec![AuthMethod::Password]);
                assert_eq!(
                    remaining,
                    vec![AuthMethod::PublicKey, AuthMethod::KeyboardInteractive,]
                );
            }
            other => panic!("expected Error::AuthenticationFailed, got {other:?}"),
        }
        assert_eq!(
            auth_summaries(&server),
            vec![(String::from("password"), String::from(USER), false)]
        );
    }

    async fn assert_missing_or_corrupt_key_reports_key_load_failed(name: &str, corrupt: bool) {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = directory.path().join(name);
        if corrupt {
            std::fs::write(&key_path, "not an openssh private key").expect("corrupt key writes");
        }
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let options = base_options(server.port, &key_path, &known_hosts_path);

        let error = expect_connect_error(
            SshSession::connect(options).await,
            "unusable explicit key must fail",
        );

        assert!(std::error::Error::source(&error).is_some());
        let display = error.to_string();
        match error {
            Error::KeyLoadFailed { path, source } => {
                assert_eq!(path, key_path);
                assert!(!source.to_string().is_empty());
                assert_eq!(
                    display,
                    format!("key load failed for {}: {source}", key_path.display())
                );
            }
            other => panic!("expected Error::KeyLoadFailed, got {other:?}"),
        }
        server
            .handle
            .wait_for_connections(1)
            .await
            .expect("server saw connection");
        assert!(auth_summaries(&server).is_empty());
    }

    #[tokio::test]
    async fn connect_with_missing_explicit_key_reports_key_load_failed() {
        assert_missing_or_corrupt_key_reports_key_load_failed("missing_id_ed25519", false).await;
    }

    #[tokio::test]
    async fn connect_with_corrupt_explicit_key_reports_key_load_failed() {
        assert_missing_or_corrupt_key_reports_key_load_failed("corrupt_id_ed25519", true).await;
    }

    #[tokio::test]
    async fn auth_timeout_returns_typed_timeout_promptly() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            auth_delay_ms: 5_000,
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let mut options = base_options(server.port, &key_path, &known_hosts_path);
        options.connect_timeout = Some(Duration::from_secs(5));
        options.auth_timeout = Some(AUTH_TIMEOUT);

        let started = Instant::now();
        let error = expect_connect_error(
            SshSession::connect(options).await,
            "delayed authentication must time out",
        );
        let elapsed = started.elapsed();

        assert!(
            elapsed < Duration::from_secs(2),
            "authentication timeout took {elapsed:?}"
        );
        match error {
            Error::Timeout {
                phase,
                host,
                port,
                timeout,
            } => {
                assert_eq!(phase, TimeoutPhase::Authenticate);
                assert_eq!(host, "127.0.0.1");
                assert_eq!(port, server.port);
                assert_eq!(timeout, AUTH_TIMEOUT);
            }
            other => panic!("expected Error::Timeout, got {other:?}"),
        }
        server
            .handle
            .wait_for_connections(1)
            .await
            .expect("server saw connection before auth timeout");
    }

    #[tokio::test]
    async fn execute_collects_stdout_stderr_and_nonzero_exit_status() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            exec_stdout: Some(b"hello\n".to_vec()),
            exec_stderr: Some(b"warning\n".to_vec()),
            exec_exit_status: Some(7),
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let options = base_options(server.port, &key_path, &known_hosts_path);
        let session = SshSession::connect(options)
            .await
            .expect("session connects");

        let output = session.execute("run-me").await.expect("command runs");

        assert_eq!(output.stdout, b"hello\n");
        assert_eq!(output.stderr, b"warning\n");
        assert_eq!(output.exit_status, Some(7));
        let request = server
            .handle
            .wait_for_exec("run-me")
            .await
            .expect("exec recorded");
        assert!(request.accepted);
        assert_eq!(request.command, "run-me");

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn execute_without_exit_status_returns_none() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            exec_stdout: Some(b"partial output".to_vec()),
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let options = base_options(server.port, &key_path, &known_hosts_path);
        let session = SshSession::connect(options)
            .await
            .expect("session connects");

        let output = session.execute("no-status").await.expect("command runs");

        assert_eq!(output.stdout, b"partial output");
        assert!(output.stderr.is_empty());
        assert_eq!(output.exit_status, None);
        assert!(
            server
                .handle
                .wait_for_exec("no-status")
                .await
                .expect("exec recorded")
                .accepted
        );

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn execute_rejected_by_server_returns_error() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            reject_exec: true,
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let options = base_options(server.port, &key_path, &known_hosts_path);
        let session = SshSession::connect(options)
            .await
            .expect("session connects");

        let error = session
            .execute("forbidden")
            .await
            .expect_err("rejected exec must fail");

        assert!(
            error.to_string().contains("server rejected exec request"),
            "unexpected error: {error}"
        );
        let request = server
            .handle
            .wait_for_exec("forbidden")
            .await
            .expect("exec recorded");
        assert!(!request.accepted);

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn execute_convenience_connects_runs_command_and_disconnects() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            exec_stdout: Some(b"convenient\n".to_vec()),
            exec_exit_status: Some(0),
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let options = base_options(server.port, &key_path, &known_hosts_path);

        let output = crate::execute(options, "echo convenience")
            .await
            .expect("convenience execute works");

        assert_eq!(output.stdout, b"convenient\n");
        assert_eq!(output.exit_status, Some(0));
        assert!(
            server
                .handle
                .wait_for_exec("echo convenience")
                .await
                .expect("exec recorded")
                .accepted
        );
    }

    #[tokio::test]
    async fn reconnect_opens_and_authenticates_a_new_connection() {
        let directory = tempfile::tempdir().expect("temp dir");
        let key = generate_key();
        let key_path = write_private_key(directory.path(), "id_ed25519", &key);
        let server = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&key)),
            exec_stdout: Some(b"done\n".to_vec()),
            exec_exit_status: Some(0),
            ..Default::default()
        })
        .await;
        let known_hosts_path = write_known_hosts(
            directory.path(),
            &[known_hosts_line("127.0.0.1", server.port, &server.host_key)],
        );
        let options = base_options(server.port, &key_path, &known_hosts_path);
        let mut session = SshSession::connect(options)
            .await
            .expect("session connects");
        let first = session
            .execute("first-command")
            .await
            .expect("first command runs");
        assert_eq!(first.stdout, b"done\n");

        session.reconnect().await.expect("reconnect succeeds");

        let second = session
            .execute("second-command")
            .await
            .expect("second command runs");
        assert_eq!(second.stdout, b"done\n");
        let connections = server
            .handle
            .wait_for_connections(2)
            .await
            .expect("server accepts two connections");
        assert_eq!(connections.len(), 2);
        assert!(
            server
                .handle
                .wait_for_exec("first-command")
                .await
                .expect("first exec recorded")
                .accepted
        );
        assert!(
            server
                .handle
                .wait_for_exec("second-command")
                .await
                .expect("second exec recorded")
                .accepted
        );
        let accepted = auth_summaries(&server)
            .into_iter()
            .filter(|(method, user, accepted)| method == "publickey" && user == USER && *accepted)
            .count();
        assert_eq!(accepted, 2);

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn proxy_jump_runs_target_command_through_direct_tcpip() {
        let directory = tempfile::tempdir().expect("temp dir");
        let jump_key = generate_key();
        let target_key = generate_key();
        let jump_key_path = write_private_key(directory.path(), "jump_key", &jump_key);
        let target_key_path = write_private_key(directory.path(), "target_key", &target_key);
        let jump = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&jump_key)),
            ..Default::default()
        })
        .await;
        let target = TestServer::start(ServerConfig {
            accepted_pubkey: Some(public_openssh(&target_key)),
            exec_stdout: Some(b"through-jump\n".to_vec()),
            exec_exit_status: Some(0),
            ..Default::default()
        })
        .await;
        let (known_hosts_path, config_path) = write_proxy_config(
            directory.path(),
            &jump,
            &target,
            &jump_key_path,
            &target_key_path,
        );
        let options = proxy_options(&config_path, &target_key_path, &known_hosts_path);

        let session = SshSession::connect(options)
            .await
            .expect("proxy jump connects");

        assert_eq!(
            jump.handle
                .wait_for_tcpip("127.0.0.1", u32::from(target.port))
                .await,
            Some((String::from("127.0.0.1"), u32::from(target.port)))
        );
        assert!(
            jump.handle
                .wait_for_auth("publickey", "jump-user", true)
                .await
                .is_some()
        );
        assert!(
            target
                .handle
                .wait_for_auth("publickey", "target-user", true)
                .await
                .is_some()
        );
        let output = session
            .execute("run-through-jump")
            .await
            .expect("command runs through jump");
        assert_eq!(output.stdout, b"through-jump\n");
        assert_eq!(output.exit_status, Some(0));
        assert!(
            target
                .handle
                .wait_for_exec("run-through-jump")
                .await
                .expect("target exec recorded")
                .accepted
        );
        assert!(
            jump.handle
                .state
                .exec_requests
                .lock()
                .expect("exec lock")
                .is_empty()
        );

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn proxy_jump_uses_distinct_keyboard_interactive_handlers_per_hop() {
        let directory = tempfile::tempdir().expect("temp dir");
        let jump_key = generate_key();
        let target_key = generate_key();
        let jump_key_path = write_private_key(directory.path(), "jump_key", &jump_key);
        let target_key_path = write_private_key(directory.path(), "target_key", &target_key);
        let jump = TestServer::start(ServerConfig {
            accepted_kbi_responses: Some(vec![String::from("jump-answer")]),
            ..Default::default()
        })
        .await;
        let target = TestServer::start(ServerConfig {
            accepted_kbi_responses: Some(vec![String::from("target-answer")]),
            ..Default::default()
        })
        .await;
        let (known_hosts_path, config_path) = write_proxy_config(
            directory.path(),
            &jump,
            &target,
            &jump_key_path,
            &target_key_path,
        );
        let mut options = proxy_options(&config_path, &target_key_path, &known_hosts_path);
        options.jump_keyboard_interactive_handler =
            Some(Arc::new(|_| Ok(vec![String::from("jump-answer")])));
        options.keyboard_interactive_handler =
            Some(Arc::new(|_| Ok(vec![String::from("target-answer")])));

        let session = SshSession::connect(options)
            .await
            .expect("distinct per-hop keyboard-interactive answers succeed");

        assert!(
            jump.handle
                .wait_for_auth("keyboard-interactive", "jump-user", true)
                .await
                .is_some()
        );
        assert!(
            target
                .handle
                .wait_for_auth("keyboard-interactive", "target-user", true)
                .await
                .is_some()
        );
        assert!(
            jump.handle
                .state
                .auth_attempts
                .lock()
                .expect("auth lock")
                .iter()
                .all(|attempt| attempt.method != "password")
        );
        assert!(
            target
                .handle
                .state
                .auth_attempts
                .lock()
                .expect("auth lock")
                .iter()
                .all(|attempt| attempt.method != "password")
        );

        session.close().await.expect("session closes");
    }

    #[tokio::test]
    async fn proxy_jump_missing_kbi_handler_fails_on_jump_without_authenticating_target() {
        let directory = tempfile::tempdir().expect("temp dir");
        let jump_key = generate_key();
        let target_key = generate_key();
        let jump_key_path = write_private_key(directory.path(), "jump_key", &jump_key);
        let target_key_path = write_private_key(directory.path(), "target_key", &target_key);
        let jump = TestServer::start(ServerConfig {
            accepted_kbi_responses: Some(vec![String::from("jump-answer")]),
            ..Default::default()
        })
        .await;
        let target = TestServer::start(ServerConfig {
            accepted_kbi_responses: Some(vec![String::from("target-answer")]),
            ..Default::default()
        })
        .await;
        let (known_hosts_path, config_path) = write_proxy_config(
            directory.path(),
            &jump,
            &target,
            &jump_key_path,
            &target_key_path,
        );
        let mut options = proxy_options(&config_path, &target_key_path, &known_hosts_path);
        options.keyboard_interactive_handler =
            Some(Arc::new(|_| Ok(vec![String::from("target-answer")])));

        let error = expect_connect_error(
            SshSession::connect(options).await,
            "missing jump keyboard-interactive handler must fail",
        );

        match error {
            Error::AuthenticationFailed {
                user,
                host,
                port,
                tried,
                remaining,
            } => {
                assert_eq!(user, "jump-user");
                assert_eq!(host, "127.0.0.1");
                assert_eq!(port, jump.port);
                assert_eq!(tried, vec![AuthMethod::PublicKey]);
                assert_eq!(
                    remaining,
                    vec![
                        AuthMethod::Password,
                        AuthMethod::PublicKey,
                        AuthMethod::KeyboardInteractive,
                    ]
                );
            }
            other => panic!("expected Error::AuthenticationFailed, got {other:?}"),
        }
        assert!(
            jump.handle
                .state
                .auth_attempts
                .lock()
                .expect("auth lock")
                .iter()
                .all(|attempt| attempt.method == "publickey" && !attempt.accepted)
        );
        assert!(
            target
                .handle
                .state
                .connections
                .lock()
                .expect("connections lock")
                .is_empty()
        );
        assert!(
            target
                .handle
                .state
                .auth_attempts
                .lock()
                .expect("auth lock")
                .is_empty()
        );
        assert!(
            target
                .handle
                .state
                .tcpip_connections
                .lock()
                .expect("tcpip lock")
                .is_empty()
        );
        assert!(
            target
                .handle
                .state
                .exec_requests
                .lock()
                .expect("exec lock")
                .is_empty()
        );
    }

    #[tokio::test]
    async fn proxy_jump_wrong_kbi_answer_fails_on_jump_without_authenticating_target() {
        let directory = tempfile::tempdir().expect("temp dir");
        let jump_key = generate_key();
        let target_key = generate_key();
        let jump_key_path = write_private_key(directory.path(), "jump_key", &jump_key);
        let target_key_path = write_private_key(directory.path(), "target_key", &target_key);
        let jump = TestServer::start(ServerConfig {
            accepted_kbi_responses: Some(vec![String::from("jump-answer")]),
            ..Default::default()
        })
        .await;
        let target = TestServer::start(ServerConfig {
            accepted_kbi_responses: Some(vec![String::from("target-answer")]),
            ..Default::default()
        })
        .await;
        let (known_hosts_path, config_path) = write_proxy_config(
            directory.path(),
            &jump,
            &target,
            &jump_key_path,
            &target_key_path,
        );
        let mut options = proxy_options(&config_path, &target_key_path, &known_hosts_path);
        options.jump_keyboard_interactive_handler =
            Some(Arc::new(|_| Ok(vec![String::from("wrong-answer")])));
        options.keyboard_interactive_handler =
            Some(Arc::new(|_| Ok(vec![String::from("target-answer")])));

        let error = expect_connect_error(
            SshSession::connect(options).await,
            "wrong jump keyboard-interactive answer must fail",
        );

        match error {
            Error::AuthenticationFailed {
                user,
                host,
                port,
                tried,
                remaining,
            } => {
                assert_eq!(user, "jump-user");
                assert_eq!(host, "127.0.0.1");
                assert_eq!(port, jump.port);
                assert_eq!(
                    tried,
                    vec![AuthMethod::PublicKey, AuthMethod::KeyboardInteractive]
                );
                assert_eq!(
                    remaining,
                    vec![
                        AuthMethod::Password,
                        AuthMethod::PublicKey,
                        AuthMethod::KeyboardInteractive,
                    ]
                );
            }
            other => panic!("expected Error::AuthenticationFailed, got {other:?}"),
        }
        let attempts = auth_summaries(&jump);
        assert!(attempts.iter().any(|(method, user, accepted)| {
            method == "keyboard-interactive" && user == "jump-user" && !accepted
        }));
        assert!(attempts.iter().all(|(_, _, accepted)| !accepted));
        assert!(
            target
                .handle
                .state
                .connections
                .lock()
                .expect("connections lock")
                .is_empty()
        );
        assert!(
            target
                .handle
                .state
                .auth_attempts
                .lock()
                .expect("auth lock")
                .is_empty()
        );
        assert!(
            target
                .handle
                .state
                .tcpip_connections
                .lock()
                .expect("tcpip lock")
                .is_empty()
        );
        assert!(
            target
                .handle
                .state
                .exec_requests
                .lock()
                .expect("exec lock")
                .is_empty()
        );
    }
}
