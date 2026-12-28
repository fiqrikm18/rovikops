//! Authentication form state and mapping to `rovik-ssh` connect options.
//!
//! The navigator holds an [`AuthDraft`] for quick connect and SSH config rows.
//! Saved connections keep only non-secret [`ConnectionAuth`] metadata and use
//! the same validation rules when connecting. Passwords stay in memory and are
//! cleared after a connection attempt.

use rovik_ssh::AuthMethod;
use rovik_store::{AuthMode, ConnectionAuth};

/// Human-readable label for an authentication mode.
pub(crate) fn mode_label(mode: AuthMode) -> &'static str {
    match mode {
        AuthMode::Auto => "Auto",
        AuthMode::PublicKey => "Public key",
        AuthMode::Password => "Password",
        AuthMode::KeyboardInteractive => "Keyboard-interactive",
    }
}

/// Editable authentication fields for quick connect and SSH config hosts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AuthDraft {
    pub(crate) mode: AuthMode,
    pub(crate) key_path: String,
    pub(crate) cert_path: String,
    pub(crate) password: String,
}

impl AuthDraft {
    /// Validate the draft and map it to the fields of `ConnectOptions`.
    ///
    /// Only fields relevant to the selected mode are emitted. Blank key and
    /// certificate paths become `None` so SSH config, ssh-agent, and default
    /// identities apply; a blank password becomes `None` so the modal prompt is
    /// used.
    pub(crate) fn resolve(&self) -> Result<ResolvedAuth, String> {
        match self.mode {
            AuthMode::Auto => Ok(ResolvedAuth::default()),
            AuthMode::PublicKey => {
                let key_path = trimmed_optional(&self.key_path);
                let cert_path = trimmed_optional(&self.cert_path);
                if cert_path.is_some() && key_path.is_none() {
                    return Err(String::from(
                        "Certificate path requires a private key path.",
                    ));
                }
                Ok(ResolvedAuth {
                    authenticate_method: Some(AuthMethod::PublicKey),
                    password: None,
                    key_path,
                    openssh_cert_path: cert_path,
                })
            }
            AuthMode::Password => Ok(ResolvedAuth {
                authenticate_method: Some(AuthMethod::Password),
                password: (!self.password.is_empty()).then(|| self.password.clone()),
                key_path: None,
                openssh_cert_path: None,
            }),
            AuthMode::KeyboardInteractive => Ok(ResolvedAuth {
                authenticate_method: Some(AuthMethod::KeyboardInteractive),
                password: None,
                key_path: None,
                openssh_cert_path: None,
            }),
        }
    }

    /// Drop the in-memory password after a connection attempt starts.
    #[allow(dead_code)]
    pub(crate) fn clear_password(&mut self) {
        self.password.clear();
    }
}

/// Authentication fields ready to place on `rovik_ssh::ConnectOptions`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ResolvedAuth {
    pub(crate) authenticate_method: Option<AuthMethod>,
    pub(crate) password: Option<String>,
    pub(crate) key_path: Option<String>,
    pub(crate) openssh_cert_path: Option<String>,
}

impl ResolvedAuth {
    /// Build connect auth from saved connection metadata.
    ///
    /// Saved records never contain passwords, so password mode falls back to
    /// the modal prompt when connecting.
    pub(crate) fn from_saved(auth: &ConnectionAuth) -> Result<Self, String> {
        AuthDraft {
            mode: auth.mode,
            key_path: auth.key_path.clone().unwrap_or_default(),
            cert_path: auth.openssh_cert_path.clone().unwrap_or_default(),
            password: String::new(),
        }
        .resolve()
    }
}

fn trimmed_optional(value: &str) -> Option<String> {
    let trimmed = value.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_maps_to_no_explicit_method_or_fields() {
        let draft = AuthDraft {
            mode: AuthMode::Auto,
            key_path: "ignored".into(),
            cert_path: "ignored.pub".into(),
            password: "ignored".into(),
        };

        assert_eq!(draft.resolve(), Ok(ResolvedAuth::default()));
    }

    #[test]
    fn public_key_paths_are_trimmed_and_certificate_requires_key() {
        let draft = AuthDraft {
            mode: AuthMode::PublicKey,
            key_path: "   ".into(),
            cert_path: " id_ed25519-cert.pub ".into(),
            password: String::new(),
        };
        assert_eq!(
            draft.resolve(),
            Err(String::from(
                "Certificate path requires a private key path."
            ))
        );

        let blank = AuthDraft {
            mode: AuthMode::PublicKey,
            ..AuthDraft::default()
        };
        assert_eq!(
            blank.resolve(),
            Ok(ResolvedAuth {
                authenticate_method: Some(AuthMethod::PublicKey),
                password: None,
                key_path: None,
                openssh_cert_path: None,
            })
        );

        let pair = AuthDraft {
            mode: AuthMode::PublicKey,
            key_path: "  C:/keys/id_ed25519 ".into(),
            cert_path: "  C:/keys/id_ed25519-cert.pub ".into(),
            password: String::new(),
        };
        assert_eq!(
            pair.resolve(),
            Ok(ResolvedAuth {
                authenticate_method: Some(AuthMethod::PublicKey),
                password: None,
                key_path: Some("C:/keys/id_ed25519".into()),
                openssh_cert_path: Some("C:/keys/id_ed25519-cert.pub".into()),
            })
        );
    }

    #[test]
    fn password_mode_preserves_exact_secret_and_falls_back_when_blank() {
        let with_password = AuthDraft {
            mode: AuthMode::Password,
            key_path: String::new(),
            cert_path: String::new(),
            password: "  spaced secret  ".into(),
        };
        assert_eq!(
            with_password.resolve(),
            Ok(ResolvedAuth {
                authenticate_method: Some(AuthMethod::Password),
                password: Some("  spaced secret  ".into()),
                key_path: None,
                openssh_cert_path: None,
            })
        );

        let blank = AuthDraft {
            mode: AuthMode::Password,
            ..AuthDraft::default()
        };
        assert_eq!(
            blank.resolve(),
            Ok(ResolvedAuth {
                authenticate_method: Some(AuthMethod::Password),
                password: None,
                key_path: None,
                openssh_cert_path: None,
            })
        );
    }

    #[test]
    fn keyboard_interactive_maps_to_explicit_method() {
        let draft = AuthDraft {
            mode: AuthMode::KeyboardInteractive,
            ..AuthDraft::default()
        };

        assert_eq!(
            draft.resolve(),
            Ok(ResolvedAuth {
                authenticate_method: Some(AuthMethod::KeyboardInteractive),
                ..ResolvedAuth::default()
            })
        );
    }

    #[test]
    fn saved_connection_auth_never_contains_a_password() {
        let saved = ConnectionAuth {
            mode: AuthMode::Password,
            key_path: None,
            openssh_cert_path: None,
        };
        let resolved = ResolvedAuth::from_saved(&saved).expect("saved auth resolves");
        assert_eq!(resolved.authenticate_method, Some(AuthMethod::Password));
        assert_eq!(resolved.password, None);

        let key = ConnectionAuth {
            mode: AuthMode::PublicKey,
            key_path: Some("id_ed25519".into()),
            openssh_cert_path: None,
        };
        let resolved = ResolvedAuth::from_saved(&key).expect("saved key auth resolves");
        assert_eq!(resolved.authenticate_method, Some(AuthMethod::PublicKey));
        assert_eq!(resolved.key_path.as_deref(), Some("id_ed25519"));
    }

    #[test]
    fn clear_password_only_drops_the_secret() {
        let mut draft = AuthDraft {
            mode: AuthMode::Password,
            key_path: "id_ed25519".into(),
            cert_path: "id_ed25519-cert.pub".into(),
            password: "secret".into(),
        };

        draft.clear_password();

        assert!(draft.password.is_empty());
        assert_eq!(draft.key_path, "id_ed25519");
        assert_eq!(draft.cert_path, "id_ed25519-cert.pub");
        assert_eq!(draft.mode, AuthMode::Password);
    }

    #[test]
    fn mode_labels_cover_every_mode() {
        let labels: Vec<&str> = AuthMode::ALL.into_iter().map(mode_label).collect();
        assert_eq!(
            labels,
            vec!["Auto", "Public key", "Password", "Keyboard-interactive"]
        );
    }
}
