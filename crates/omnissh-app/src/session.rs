use crate::client::SSHClient;
use crate::config::Config;
use crate::{AuthPrompt, KeyboardInteractiveChallenge, KeyboardInteractiveHandler};
use omnissh_core::{Error, Result};
use russh::client::{AuthResult, KeyboardInteractiveAuthResponse};
use russh::keys::ssh_key::certificate::CertType;
use russh::keys::{PrivateKeyWithHashAlg, load_openssh_certificate, load_secret_key};
use russh::{MethodKind, MethodSet};
use std::sync::Arc;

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

    pub async fn close(&mut self) -> Result<()> {
        self.session
            .disconnect(russh::Disconnect::ByApplication, "", "English")
            .await
            .map_err(|err| Error::remote("disconnect", err))?;

        Ok(())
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
