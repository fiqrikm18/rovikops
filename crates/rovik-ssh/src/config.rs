use crate::ssh_config::ResolvedDestination;
use russh::MethodKind;
use std::path::PathBuf;

pub(crate) struct Config {
    user: String,
    host: String,
    port: u16,
    password: Option<String>,
    key_path: Option<String>,
    openssh_cert_path: Option<String>,
    identity_files: Vec<PathBuf>,
    authenticate_method: Option<MethodKind>,
}

impl Config {
    pub fn from_resolved(resolved: ResolvedDestination) -> Self {
        Self {
            user: resolved.user,
            host: resolved.host,
            port: resolved.port,
            password: None,
            key_path: None,
            openssh_cert_path: None,
            identity_files: resolved.identity_files,
            authenticate_method: None,
        }
    }

    pub fn host(&self) -> &str {
        &self.host
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn user(&self) -> &str {
        &self.user
    }

    pub fn set_password(&mut self, password: String) {
        self.password = Some(password);
    }

    pub fn password(&self) -> Option<&str> {
        self.password.as_deref()
    }

    pub fn set_openssh_cert_path(&mut self, openssh_cert_path: Option<String>) {
        self.openssh_cert_path = openssh_cert_path;
    }

    pub fn openssh_cert_path(&self) -> Option<&str> {
        self.openssh_cert_path.as_deref()
    }

    pub fn set_key_path(&mut self, key_path: Option<String>) {
        self.key_path = key_path;
    }

    pub fn key_path(&self) -> Option<&str> {
        self.key_path.as_deref()
    }

    pub fn identity_files(&self) -> &[PathBuf] {
        &self.identity_files
    }

    pub fn set_authenticate_method(&mut self, method: Option<MethodKind>) {
        self.authenticate_method = method;
    }

    pub fn authenticate_method(&self) -> Option<MethodKind> {
        self.authenticate_method
    }
}

#[cfg(test)]
mod config_tests {
    use super::*;

    #[test]
    fn from_resolved_copies_destination_and_identities() {
        let config = Config::from_resolved(ResolvedDestination {
            user: String::from("deploy"),
            host: String::from("10.0.0.5"),
            port: 2222,
            identity_files: vec![PathBuf::from("keys/id_ed25519")],
            proxy_jump: Vec::new(),
        });

        assert_eq!(config.user(), "deploy");
        assert_eq!(config.host(), "10.0.0.5");
        assert_eq!(config.port(), 2222);
        assert_eq!(config.identity_files(), &[PathBuf::from("keys/id_ed25519")]);
        assert_eq!(config.password(), None);
        assert_eq!(config.key_path(), None);
        assert_eq!(config.openssh_cert_path(), None);
        assert_eq!(config.authenticate_method(), None);
    }

    #[test]
    fn setters_store_explicit_options() {
        let mut config = Config::from_resolved(ResolvedDestination::local_default());

        config.set_password(String::from("secret"));
        config.set_key_path(Some(String::from("id_ed25519")));
        config.set_openssh_cert_path(Some(String::from("id_ed25519-cert.pub")));
        config.set_authenticate_method(Some(MethodKind::Password));

        assert_eq!(config.password(), Some("secret"));
        assert_eq!(config.key_path(), Some("id_ed25519"));
        assert_eq!(config.openssh_cert_path(), Some("id_ed25519-cert.pub"));
        assert_eq!(config.authenticate_method(), Some(MethodKind::Password));
    }
}
