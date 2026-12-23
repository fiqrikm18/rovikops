use crate::HostKeyConfirmationHandler;
use crate::error::Error;
use crate::known_hosts::verify_or_confirm_server_key;
use home::home_dir;
use russh::keys::PublicKeyOrCertificate;
use std::path::PathBuf;

pub(crate) struct SSHClient {
    host: String,
    port: u16,
    known_hosts_path: PathBuf,
    host_key_confirmation_handler: Option<HostKeyConfirmationHandler>,
}

/// Errors returned by [`SSHClient`]'s russh handler.
///
/// Host-key failures stay typed as [`Error`]; protocol failures keep russh's
/// own type. The two conversions satisfy russh's handler bound and let
/// session setup surface either through the SSH error.
#[derive(Debug)]
pub(crate) enum HandlerError {
    /// Host-key verification failed.
    Ssh(Error),
    /// The SSH protocol or transport failed.
    Russh(russh::Error),
}

impl From<russh::Error> for HandlerError {
    fn from(error: russh::Error) -> Self {
        Self::Russh(error)
    }
}

impl From<HandlerError> for Error {
    fn from(error: HandlerError) -> Self {
        match error {
            HandlerError::Ssh(error) => error,
            HandlerError::Russh(error) => Error::remote("connect", error),
        }
    }
}

impl std::fmt::Display for HandlerError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Ssh(error) => std::fmt::Display::fmt(error, formatter),
            Self::Russh(error) => std::fmt::Display::fmt(error, formatter),
        }
    }
}

impl std::error::Error for HandlerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Ssh(error) => Some(error),
            Self::Russh(error) => Some(error),
        }
    }
}

impl russh::client::Handler for SSHClient {
    type Error = HandlerError;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        verify_or_confirm_server_key(
            &self.host,
            self.port,
            server_public_key,
            &self.known_hosts_path,
            self.host_key_confirmation_handler.as_ref(),
        )
        .await
        .map(|()| true)
        .map_err(HandlerError::Ssh)
    }
}

impl SSHClient {
    pub fn new(
        host: String,
        port: u16,
        host_key_confirmation_handler: Option<HostKeyConfirmationHandler>,
    ) -> crate::Result<Self> {
        let home = home_dir().ok_or_else(|| {
            Error::remote(
                "resolve home directory",
                std::io::Error::new(std::io::ErrorKind::NotFound, "home directory is not set"),
            )
        })?;

        Ok(Self {
            host,
            port,
            known_hosts_path: home.join(".ssh").join("known_hosts"),
            host_key_confirmation_handler,
        })
    }
}
