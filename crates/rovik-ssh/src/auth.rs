use crate::client::SSHClient;
use crate::config::Config;
use crate::error::{Error, Result};
use crate::{
    AuthMethod, AuthPrompt, KeyboardInteractiveChallenge, KeyboardInteractiveHandler,
    PassphrasePrompt, PasswordPrompt, Prompts,
};
use russh::MethodKind;
use russh::client::{AuthResult, KeyboardInteractiveAuthResponse};
use russh::keys::agent::AgentIdentity;
use russh::keys::agent::client::{AgentClient, AgentStream};
use russh::keys::ssh_key::certificate::CertType;
use russh::keys::{
    Certificate, HashAlg, PrivateKey, PrivateKeyWithHashAlg, load_openssh_certificate,
    load_secret_key,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::spawn_blocking;

const DEFAULT_IDENTITY_NAMES: [&str; 3] = ["id_ed25519", "id_ecdsa", "id_rsa"];
const AGENT_TIMEOUT: Duration = Duration::from_secs(2);

type Agent = AgentClient<Box<dyn AgentStream + Send + Unpin>>;

struct AgentCredentials {
    client: Agent,
    identities: Vec<AgentIdentity>,
}

pub(crate) async fn authenticate(
    session: &mut russh::client::Handle<SSHClient>,
    config: &Config,
    prompts: &Prompts,
) -> Result<()> {
    let (key_paths, explicit_cert_path) = key_paths(config)?;
    let mut agent = if config.key_path().is_some() {
        None
    } else {
        connect_agent().await
    };
    let has_public_key = !key_paths.is_empty()
        || agent
            .as_ref()
            .is_some_and(|credentials| !credentials.identities.is_empty());
    let available = available_methods(
        has_public_key,
        config.password().is_some() || prompts.password.is_some(),
        prompts.keyboard_interactive.is_some(),
    );
    let explicit = config.authenticate_method();
    let mut method = select_initial_method(&available, explicit)?;

    let rsa_hash = if has_public_key {
        session
            .best_supported_rsa_hash()
            .await
            .map_err(|err| Error::remote("negotiate rsa hash", err))?
            .flatten()
    } else {
        None
    };

    let mut tried = Vec::new();
    let mut allow_fallback = explicit.is_none();

    loop {
        tried.push(method);

        let result = match method {
            MethodKind::PublicKey => {
                authenticate_public_key(
                    session,
                    config.user(),
                    &key_paths,
                    explicit_cert_path.as_deref(),
                    agent.as_mut(),
                    rsa_hash,
                    prompts.passphrase.as_ref(),
                )
                .await?
            }
            MethodKind::Password => {
                let Some(password) = resolve_password(
                    config.password(),
                    config.user(),
                    config.host(),
                    prompts.password.as_ref(),
                )
                .await?
                else {
                    return Err(auth_config_error("password is required for password auth"));
                };
                session
                    .authenticate_password(config.user(), password)
                    .await
                    .map_err(|err| Error::remote("authenticate with password", err))?
            }
            MethodKind::KeyboardInteractive => {
                let handler = prompts.keyboard_interactive.as_ref().ok_or_else(|| {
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
            return Err(auth_failed(
                config.user(),
                config.host(),
                config.port(),
                &tried,
                &remaining_methods,
            ));
        }

        let Some(next) = available
            .iter()
            .copied()
            .find(|candidate| remaining_methods.contains(candidate) && !tried.contains(candidate))
        else {
            return Err(auth_failed(
                config.user(),
                config.host(),
                config.port(),
                &tried,
                &remaining_methods,
            ));
        };

        method = next;
        allow_fallback = true;
    }
}

fn key_paths(config: &Config) -> Result<(Vec<PathBuf>, Option<PathBuf>)> {
    if let Some(path) = config.key_path() {
        return Ok((
            vec![PathBuf::from(path)],
            config.openssh_cert_path().map(PathBuf::from),
        ));
    }
    if config.openssh_cert_path().is_some() {
        return Err(auth_config_error("openssh_cert_path requires key_path"));
    }
    if !config.identity_files().is_empty() {
        return Ok((
            config
                .identity_files()
                .iter()
                .filter(|path| path.is_file())
                .cloned()
                .collect(),
            None,
        ));
    }
    Ok((default_identity_paths(), None))
}

fn default_identity_paths() -> Vec<PathBuf> {
    let Some(home) = home::home_dir() else {
        return Vec::new();
    };
    discover_default_identities(&home.join(".ssh"))
}

fn discover_default_identities(ssh_dir: &Path) -> Vec<PathBuf> {
    DEFAULT_IDENTITY_NAMES
        .iter()
        .map(|name| ssh_dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

fn available_methods(
    has_public_key: bool,
    has_password: bool,
    has_keyboard_interactive: bool,
) -> Vec<MethodKind> {
    [
        (MethodKind::PublicKey, has_public_key),
        (MethodKind::Password, has_password),
        (MethodKind::KeyboardInteractive, has_keyboard_interactive),
    ]
    .into_iter()
    .filter_map(|(kind, exists)| exists.then_some(kind))
    .collect()
}

fn select_initial_method(
    available: &[MethodKind],
    explicit: Option<MethodKind>,
) -> Result<MethodKind> {
    match explicit {
        Some(method) => {
            if !available.contains(&method) {
                return Err(auth_config_error(
                    "configured authentication method has no usable credential or handler",
                ));
            }
            Ok(method)
        }
        None => available.first().copied().ok_or_else(|| {
            auth_config_error(
                "configured authentication method has no available credential or handler",
            )
        }),
    }
}

async fn connect_agent() -> Option<AgentCredentials> {
    let mut client = tokio::time::timeout(AGENT_TIMEOUT, connect_agent_client())
        .await
        .ok()
        .flatten()?;
    let identities = tokio::time::timeout(AGENT_TIMEOUT, client.request_identities())
        .await
        .ok()?
        .ok()?;
    let identities = identities
        .into_iter()
        .filter(|identity| match identity {
            AgentIdentity::PublicKey { .. } => true,
            AgentIdentity::Certificate { certificate, .. } => {
                certificate.cert_type() == CertType::User
            }
        })
        .collect();

    Some(AgentCredentials { client, identities })
}

async fn connect_agent_client() -> Option<Agent> {
    #[cfg(unix)]
    {
        if std::env::var_os("SSH_AUTH_SOCK").is_none() {
            return None;
        }
        return AgentClient::connect_env()
            .await
            .ok()
            .map(|client| client.dynamic());
    }
    #[cfg(windows)]
    {
        if let Ok(client) = AgentClient::connect_named_pipe(r"\\.\pipe\openssh-ssh-agent").await {
            return Some(client.dynamic());
        }
        if let Ok(client) = AgentClient::connect_pageant().await {
            return Some(client.dynamic());
        }
        None
    }
    #[cfg(not(any(unix, windows)))]
    {
        None
    }
}

async fn authenticate_public_key(
    session: &mut russh::client::Handle<SSHClient>,
    user: &str,
    key_paths: &[PathBuf],
    cert_path: Option<&Path>,
    agent: Option<&mut AgentCredentials>,
    rsa_hash: Option<HashAlg>,
    passphrase_prompt: Option<&PassphrasePrompt>,
) -> Result<AuthResult> {
    let mut last_failure = None;
    let mut agent_error = None;

    if let Some(agent) = agent {
        let identities = std::mem::take(&mut agent.identities);
        for identity in identities {
            let result = match &identity {
                AgentIdentity::PublicKey { key, .. } => {
                    session
                        .authenticate_publickey_with(user, key.clone(), rsa_hash, &mut agent.client)
                        .await
                }
                AgentIdentity::Certificate { certificate, .. } => {
                    session
                        .authenticate_certificate_with(
                            user,
                            certificate.clone(),
                            rsa_hash,
                            &mut agent.client,
                        )
                        .await
                }
            };
            match result {
                Ok(AuthResult::Success) => return Ok(AuthResult::Success),
                Ok(
                    result @ AuthResult::Failure {
                        partial_success: true,
                        ..
                    },
                ) => return Ok(result),
                Ok(result @ AuthResult::Failure { .. }) => last_failure = Some(result),
                Err(err) => agent_error = Some(err),
            }
        }
    }

    for path in key_paths {
        let key = load_private_key(path, passphrase_prompt).await?;
        let cert = match cert_path {
            Some(cert_path) => Some(load_user_certificate(cert_path, &key).await?),
            None => None,
        };
        let result = authenticate_with_file_key(session, user, key, cert, rsa_hash).await?;
        match result {
            AuthResult::Success => return Ok(AuthResult::Success),
            AuthResult::Failure {
                partial_success: true,
                ..
            } => return Ok(result),
            AuthResult::Failure { .. } => last_failure = Some(result),
        }
    }

    if last_failure.is_none() {
        if let Some(err) = agent_error {
            return Err(Error::remote("authenticate with ssh-agent", err));
        }
    }

    last_failure.ok_or_else(|| auth_config_error("no usable public key credentials"))
}

async fn authenticate_with_file_key(
    session: &mut russh::client::Handle<SSHClient>,
    user: &str,
    key: Arc<PrivateKey>,
    cert: Option<Certificate>,
    rsa_hash: Option<HashAlg>,
) -> Result<AuthResult> {
    let key = PrivateKeyWithHashAlg::new(key, rsa_hash);
    match cert {
        Some(cert) => session
            .authenticate_openssh_cert(user, key, cert)
            .await
            .map_err(|err| Error::remote("authenticate with certificate", err)),
        None => session
            .authenticate_publickey(user, key)
            .await
            .map_err(|err| Error::remote("authenticate with publickey", err)),
    }
}

async fn load_private_key(
    path: &Path,
    passphrase_prompt: Option<&PassphrasePrompt>,
) -> Result<Arc<PrivateKey>> {
    let load_path = path.to_path_buf();
    let closure_path = load_path.clone();
    let first = spawn_blocking(move || load_secret_key(&closure_path, None))
        .await
        .map_err(|err| Error::KeyLoadFailed {
            path: load_path.clone(),
            source: err.into(),
        })?;
    match first {
        Ok(key) => Ok(Arc::new(key)),
        Err(russh::keys::Error::KeyIsEncrypted) => {
            let Some(prompt) = passphrase_prompt else {
                return Err(Error::KeyLoadFailed {
                    path: load_path.clone(),
                    source: Box::new(russh::keys::Error::KeyIsEncrypted),
                });
            };
            let prompt = Arc::clone(prompt);
            let prompt_path = path.to_path_buf();
            let passphrase =
                run_prompt("prompt for key passphrase", move || prompt(&prompt_path)).await?;
            let load_path = path.to_path_buf();
            let closure_path = load_path.clone();
            let key = spawn_blocking(move || load_secret_key(&closure_path, Some(&passphrase)))
                .await
                .map_err(|err| Error::KeyLoadFailed {
                    path: load_path.clone(),
                    source: err.into(),
                })?
                .map_err(|err| Error::KeyLoadFailed {
                    path: load_path.clone(),
                    source: err.into(),
                })?;
            Ok(Arc::new(key))
        }
        Err(err) => Err(Error::KeyLoadFailed {
            path: load_path,
            source: err.into(),
        }),
    }
}

async fn load_user_certificate(path: &Path, key: &PrivateKey) -> Result<Certificate> {
    let cert_path = path.to_path_buf();
    let closure_cert_path = cert_path.clone();
    let cert = spawn_blocking(move || load_openssh_certificate(&closure_cert_path))
        .await
        .map_err(|err| Error::KeyLoadFailed {
            path: cert_path.clone(),
            source: err.into(),
        })?
        .map_err(|err| Error::KeyLoadFailed {
            path: cert_path.clone(),
            source: err.into(),
        })?;
    validate_user_certificate(&cert, key, &cert_path)?;
    Ok(cert)
}

fn validate_user_certificate(cert: &Certificate, key: &PrivateKey, cert_path: &Path) -> Result<()> {
    if cert.cert_type() != CertType::User {
        return Err(Error::KeyLoadFailed {
            path: cert_path.to_path_buf(),
            source: Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "openssh_cert_path is not a user certificate",
            )),
        });
    }
    if cert.public_key() != key.public_key().key_data() {
        return Err(Error::KeyLoadFailed {
            path: cert_path.to_path_buf(),
            source: Box::new(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "openssh certificate does not match private key",
            )),
        });
    }
    Ok(())
}

async fn resolve_password(
    configured: Option<&str>,
    user: &str,
    host: &str,
    prompt: Option<&PasswordPrompt>,
) -> Result<Option<String>> {
    if let Some(password) = configured {
        return Ok(Some(password.to_owned()));
    }
    let Some(prompt) = prompt else {
        return Ok(None);
    };
    let prompt = Arc::clone(prompt);
    let user = user.to_owned();
    let host = host.to_owned();
    let password = run_prompt("prompt for password", move || prompt(&user, &host)).await?;
    Ok(Some(password))
}

async fn run_prompt<T, F>(context: &'static str, prompt: F) -> Result<T>
where
    T: Send + 'static,
    F: FnOnce() -> std::io::Result<T> + Send + 'static,
{
    spawn_blocking(prompt)
        .await
        .map_err(|err| Error::remote(context, err))?
        .map_err(|err| Error::remote(context, err))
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
                let responses = run_prompt("answer keyboard-interactive prompt", move || {
                    handler(&challenge)
                })
                .await?;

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
    Error::AuthenticationUnavailable {
        reason: message.to_string(),
    }
}

fn auth_failed(
    user: &str,
    host: &str,
    port: u16,
    tried: &[MethodKind],
    remaining: &russh::MethodSet,
) -> Error {
    // Only methods Rovik supports are reported; none, hostbased, and GSSAPI
    // are omitted.
    Error::AuthenticationFailed {
        user: user.to_string(),
        host: host.to_string(),
        port,
        tried: tried.iter().copied().filter_map(auth_method).collect(),
        remaining: remaining.iter().copied().filter_map(auth_method).collect(),
    }
}

fn auth_method(method: MethodKind) -> Option<AuthMethod> {
    match method {
        MethodKind::PublicKey => Some(AuthMethod::PublicKey),
        MethodKind::Password => Some(AuthMethod::Password),
        MethodKind::KeyboardInteractive => Some(AuthMethod::KeyboardInteractive),
        MethodKind::None | MethodKind::HostBased | MethodKind::GssapiWithMic => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Config;
    use crate::ssh_config::ResolvedDestination;
    use russh::keys::Algorithm;
    use russh::keys::key::safe_rng;
    use russh::keys::ssh_key::LineEnding;
    use russh::keys::ssh_key::certificate::Builder;
    use std::io;
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tempfile::tempdir;

    fn generate_key() -> PrivateKey {
        PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519).expect("ed25519 key generation")
    }

    fn write_encrypted_key(
        directory: &tempfile::TempDir,
        passphrase: &str,
    ) -> (PathBuf, PrivateKey) {
        let key = generate_key();
        let encrypted = key
            .encrypt(&mut safe_rng(), passphrase)
            .expect("key encrypts");
        let path = directory.path().join("id_ed25519");
        std::fs::write(
            &path,
            encrypted
                .to_openssh(LineEnding::LF)
                .expect("encrypted key encodes")
                .as_str(),
        )
        .expect("key file writes");
        (path, key)
    }

    #[test]
    fn discovers_existing_default_identities_in_order() {
        let directory = tempdir().expect("temp dir");
        assert!(discover_default_identities(directory.path()).is_empty());

        std::fs::write(directory.path().join("id_rsa"), "rsa").expect("rsa file writes");
        std::fs::write(directory.path().join("id_ecdsa"), "ecdsa").expect("ecdsa file writes");
        std::fs::write(directory.path().join("id_ed25519"), "ed25519")
            .expect("ed25519 file writes");

        let discovered = discover_default_identities(directory.path());

        assert_eq!(
            discovered,
            vec![
                directory.path().join("id_ed25519"),
                directory.path().join("id_ecdsa"),
                directory.path().join("id_rsa"),
            ]
        );
    }

    #[test]
    fn ignores_directories_with_default_identity_names() {
        let directory = tempdir().expect("temp dir");
        std::fs::create_dir(directory.path().join("id_ed25519")).expect("dir creates");

        assert!(discover_default_identities(directory.path()).is_empty());
    }

    fn config_with_identities(identity_files: Vec<PathBuf>) -> Config {
        Config::from_resolved(ResolvedDestination {
            user: String::from("alice"),
            host: String::from("example.com"),
            port: 22,
            identity_files,
            proxy_jump: Vec::new(),
        })
    }

    #[test]
    fn configured_identity_files_are_used_in_order_and_skip_missing_files() {
        let directory = tempdir().expect("temp dir");
        let first = directory.path().join("first");
        let missing = directory.path().join("missing");
        let second = directory.path().join("second");
        std::fs::write(&first, "first").expect("first key writes");
        std::fs::write(&second, "second").expect("second key writes");
        let config = config_with_identities(vec![first.clone(), missing, second.clone()]);

        let (paths, cert) = key_paths(&config).expect("key paths resolve");

        assert_eq!(paths, vec![first, second]);
        assert_eq!(cert, None);
    }

    #[test]
    fn all_missing_configured_identities_do_not_fall_back_to_defaults() {
        let directory = tempdir().expect("temp dir");
        let config = config_with_identities(vec![directory.path().join("missing").to_path_buf()]);

        let (paths, cert) = key_paths(&config).expect("key paths resolve");

        assert!(paths.is_empty());
        assert_eq!(cert, None);
    }

    #[test]
    fn explicit_key_path_ignores_configured_identities_and_keeps_certificate() {
        let directory = tempdir().expect("temp dir");
        let configured = directory.path().join("configured");
        std::fs::write(&configured, "configured").expect("configured key writes");
        let mut config = config_with_identities(vec![configured]);
        config.set_key_path(Some(String::from("explicit_key")));
        config.set_openssh_cert_path(Some(String::from("explicit_cert")));

        let (paths, cert) = key_paths(&config).expect("key paths resolve");

        assert_eq!(paths, vec![PathBuf::from("explicit_key")]);
        assert_eq!(cert, Some(PathBuf::from("explicit_cert")));
    }

    #[tokio::test]
    async fn prompts_for_passphrase_on_encrypted_key() {
        let directory = tempdir().expect("temp dir");
        let (path, key) = write_encrypted_key(&directory, "open-sesame");
        let prompted = Arc::new(Mutex::new(Vec::new()));
        let prompt: PassphrasePrompt = {
            let prompted = Arc::clone(&prompted);
            Arc::new(move |prompt_path: &Path| {
                prompted
                    .lock()
                    .expect("prompt log lock")
                    .push(prompt_path.to_path_buf());
                Ok(String::from("open-sesame"))
            })
        };

        let loaded = load_private_key(&path, Some(&prompt))
            .await
            .expect("encrypted key loads");

        assert_eq!(loaded.public_key(), key.public_key());
        assert_eq!(
            prompted.lock().expect("prompt log lock").as_slice(),
            &[path]
        );
    }

    #[tokio::test]
    async fn unencrypted_key_does_not_prompt_for_passphrase() {
        let directory = tempdir().expect("temp dir");
        let key = generate_key();
        let path = directory.path().join("id_ed25519");
        std::fs::write(
            &path,
            key.to_openssh(LineEnding::LF)
                .expect("key encodes")
                .as_str(),
        )
        .expect("key file writes");
        let prompt: PassphrasePrompt = Arc::new(|_| panic!("prompt must not be called"));

        let loaded = load_private_key(&path, Some(&prompt))
            .await
            .expect("key loads");

        assert_eq!(loaded.public_key(), key.public_key());
    }

    #[tokio::test]
    async fn encrypted_key_without_prompt_fails() {
        let directory = tempdir().expect("temp dir");
        let (path, _) = write_encrypted_key(&directory, "open-sesame");

        let error = load_private_key(&path, None)
            .await
            .expect_err("missing prompt must fail");

        assert!(std::error::Error::source(&error).is_some());
        match error {
            Error::KeyLoadFailed {
                path: error_path,
                source,
            } => {
                assert_eq!(error_path, path);
                assert!(source.to_string().contains("encrypted"));
            }
            other => panic!("expected Error::KeyLoadFailed, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn missing_private_key_reports_key_load_failed_with_path_and_source() {
        let directory = tempdir().expect("temp dir");
        let path = directory.path().join("missing_id_ed25519");

        let error = load_private_key(&path, None)
            .await
            .expect_err("missing key must fail");

        let display = error.to_string();
        assert!(std::error::Error::source(&error).is_some());
        match error {
            Error::KeyLoadFailed {
                path: error_path,
                source,
            } => {
                assert_eq!(error_path, path);
                assert!(!source.to_string().is_empty());
                assert_eq!(
                    display,
                    format!("key load failed for {}: {source}", path.display())
                );
            }
            other => panic!("expected Error::KeyLoadFailed, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn certificate_read_failures_preserve_certificate_path_and_source() {
        let directory = tempdir().expect("temp dir");
        let key = generate_key();
        let missing = directory.path().join("missing-cert.pub");
        let corrupt = directory.path().join("corrupt-cert.pub");
        std::fs::write(&corrupt, "not an openssh certificate").expect("corrupt cert writes");

        for path in [missing, corrupt] {
            let error = load_user_certificate(&path, &key)
                .await
                .expect_err("unreadable certificate must fail");
            assert!(std::error::Error::source(&error).is_some());
            match error {
                Error::KeyLoadFailed {
                    path: error_path,
                    source,
                } => {
                    assert_eq!(error_path, path);
                    assert!(!source.to_string().is_empty());
                }
                other => panic!("expected Error::KeyLoadFailed, got {other:?}"),
            }
        }
    }

    fn certificate(
        ca: &PrivateKey,
        subject: &russh::keys::PublicKey,
        cert_type: CertType,
    ) -> Certificate {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock after epoch")
            .as_secs();
        let mut builder = Builder::new([7_u8; 16], subject.clone(), now - 60, now + 3600)
            .expect("certificate fields are valid");
        builder
            .cert_type(cert_type)
            .expect("certificate type set once");
        builder
            .valid_principal("alice")
            .expect("principal is valid");
        builder.sign(ca).expect("fixture CA signs")
    }

    #[test]
    fn certificate_validation_preserves_path_and_invalid_data_source() {
        let directory = tempdir().expect("temp dir");
        let key = generate_key();
        let other = generate_key();
        let ca = generate_key();
        let cert_path = directory.path().join("id_ed25519-cert.pub");

        let host_cert = certificate(&ca, key.public_key(), CertType::Host);
        let error = validate_user_certificate(&host_cert, &key, &cert_path)
            .expect_err("host certificate must be rejected");
        match error {
            Error::KeyLoadFailed { path, source } => {
                assert_eq!(path, cert_path);
                let io_error = source
                    .downcast_ref::<io::Error>()
                    .expect("validation error is an io error");
                assert_eq!(io_error.kind(), io::ErrorKind::InvalidData);
                assert_eq!(
                    io_error.to_string(),
                    "openssh_cert_path is not a user certificate"
                );
            }
            other => panic!("expected Error::KeyLoadFailed, got {other:?}"),
        }

        let mismatched = certificate(&ca, other.public_key(), CertType::User);
        let error = validate_user_certificate(&mismatched, &key, &cert_path)
            .expect_err("certificate for another key must be rejected");
        match error {
            Error::KeyLoadFailed { path, source } => {
                assert_eq!(path, cert_path);
                let io_error = source
                    .downcast_ref::<io::Error>()
                    .expect("validation error is an io error");
                assert_eq!(io_error.kind(), io::ErrorKind::InvalidData);
                assert_eq!(
                    io_error.to_string(),
                    "openssh certificate does not match private key"
                );
            }
            other => panic!("expected Error::KeyLoadFailed, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn wrong_passphrase_fails_after_single_prompt() {
        let directory = tempdir().expect("temp dir");
        let (path, _) = write_encrypted_key(&directory, "open-sesame");
        let calls = Arc::new(AtomicUsize::new(0));
        let prompt: PassphrasePrompt = {
            let calls = Arc::clone(&calls);
            Arc::new(move |_| {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok(String::from("wrong"))
            })
        };

        let error = load_private_key(&path, Some(&prompt))
            .await
            .expect_err("wrong passphrase must fail");

        assert!(error.to_string().starts_with("key load failed for"));
        match error {
            Error::KeyLoadFailed {
                path: error_path,
                source,
            } => {
                assert_eq!(error_path, path);
                assert!(!source.to_string().is_empty());
            }
            other => panic!("expected Error::KeyLoadFailed, got {other:?}"),
        }
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn configured_password_skips_prompt() {
        let prompt: PasswordPrompt = Arc::new(|_, _| panic!("prompt must not be called"));

        let password = resolve_password(Some("secret"), "alice", "example.com", Some(&prompt))
            .await
            .expect("configured password resolves");

        assert_eq!(password.as_deref(), Some("secret"));
    }

    #[tokio::test]
    async fn password_prompt_receives_user_and_host() {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let prompt: PasswordPrompt = {
            let seen = Arc::clone(&seen);
            Arc::new(move |user, host| {
                seen.lock()
                    .expect("prompt log lock")
                    .push((user.to_owned(), host.to_owned()));
                Ok(String::from("prompted"))
            })
        };

        let password = resolve_password(None, "alice", "example.com", Some(&prompt))
            .await
            .expect("prompted password resolves");

        assert_eq!(password.as_deref(), Some("prompted"));
        assert_eq!(
            seen.lock().expect("prompt log lock").as_slice(),
            &[(String::from("alice"), String::from("example.com"))]
        );
    }

    #[tokio::test]
    async fn missing_password_and_prompt_yields_no_credential() {
        let password = resolve_password(None, "alice", "example.com", None)
            .await
            .expect("missing credential is not an I/O error");

        assert_eq!(password, None);
    }

    #[tokio::test]
    async fn prompt_error_is_wrapped_with_context() {
        let prompt: PasswordPrompt = Arc::new(|_, _| {
            Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "prompt interrupted",
            ))
        });

        let error = resolve_password(None, "alice", "example.com", Some(&prompt))
            .await
            .expect_err("prompt error propagates");

        assert_eq!(error.to_string(), "prompt for password: prompt interrupted");
    }

    #[test]
    fn selects_first_available_method_or_honors_explicit() {
        let available = available_methods(true, true, true);
        assert_eq!(
            available,
            vec![
                MethodKind::PublicKey,
                MethodKind::Password,
                MethodKind::KeyboardInteractive,
            ]
        );
        assert_eq!(
            select_initial_method(&available, None).ok(),
            Some(MethodKind::PublicKey)
        );
        assert_eq!(
            select_initial_method(&available, Some(MethodKind::Password)).ok(),
            Some(MethodKind::Password)
        );

        let none = available_methods(false, false, false);
        assert!(select_initial_method(&none, None).is_err());
        let password_only = available_methods(false, true, false);
        assert!(select_initial_method(&password_only, Some(MethodKind::PublicKey)).is_err());
    }

    #[test]
    fn local_auth_setup_failures_are_authentication_unavailable() {
        let mut config = config_with_identities(Vec::new());
        config.set_openssh_cert_path(Some(String::from("cert.pub")));
        match key_paths(&config).expect_err("certificate without key must fail") {
            Error::AuthenticationUnavailable { reason } => {
                assert!(reason.contains("openssh_cert_path requires key_path"));
            }
            other => panic!("expected Error::AuthenticationUnavailable, got {other:?}"),
        }

        match select_initial_method(&[], None).expect_err("no method must fail") {
            Error::AuthenticationUnavailable { reason } => {
                assert!(reason.contains("no available credential or handler"));
            }
            other => panic!("expected Error::AuthenticationUnavailable, got {other:?}"),
        }

        match select_initial_method(&[MethodKind::Password], Some(MethodKind::PublicKey))
            .expect_err("explicit unavailable method must fail")
        {
            Error::AuthenticationUnavailable { reason } => {
                assert!(reason.contains("configured authentication method has no usable"));
            }
            other => panic!("expected Error::AuthenticationUnavailable, got {other:?}"),
        }
    }

    #[test]
    fn auth_failed_keeps_supported_methods_in_server_order() {
        let server_methods = [
            MethodKind::None,
            MethodKind::KeyboardInteractive,
            MethodKind::HostBased,
            MethodKind::GssapiWithMic,
            MethodKind::PublicKey,
            MethodKind::Password,
        ];
        let remaining = russh::MethodSet::from(server_methods.as_slice());

        let error = auth_failed(
            "deploy",
            "10.0.0.5",
            2222,
            &[MethodKind::PublicKey, MethodKind::KeyboardInteractive],
            &remaining,
        );

        match error {
            Error::AuthenticationFailed {
                user,
                host,
                port,
                tried,
                remaining,
            } => {
                assert_eq!(user, "deploy");
                assert_eq!(host, "10.0.0.5");
                assert_eq!(port, 2222);
                assert_eq!(
                    tried,
                    vec![AuthMethod::PublicKey, AuthMethod::KeyboardInteractive]
                );
                assert_eq!(
                    remaining,
                    vec![
                        AuthMethod::KeyboardInteractive,
                        AuthMethod::PublicKey,
                        AuthMethod::Password,
                    ]
                );
            }
            other => panic!("expected Error::AuthenticationFailed, got {other:?}"),
        }
    }
}
