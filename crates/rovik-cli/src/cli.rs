use anyhow::bail;
use clap::{Parser, ValueEnum};

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub(crate) enum AuthMethod {
    /// Public key or OpenSSH user certificate.
    #[value(name = "publickey")]
    PublicKey,
    /// Account password.
    Password,
    /// Server-driven keyboard-interactive prompts.
    #[value(name = "keyboard-interactive")]
    KeyboardInteractive,
}

impl From<AuthMethod> for rovik_ssh::AuthMethod {
    fn from(method: AuthMethod) -> Self {
        match method {
            AuthMethod::PublicKey => Self::PublicKey,
            AuthMethod::Password => Self::Password,
            AuthMethod::KeyboardInteractive => Self::KeyboardInteractive,
        }
    }
}

#[derive(Parser, Debug)]
#[command(
    name = "rovik",
    version,
    about,
    long_about = None,
    arg_required_else_help = true
)]
pub(crate) struct Cli {
    /// Target connection in `<user>@<host>:<port>` form.
    #[arg(required_unless_present = "host")]
    target: Option<String>,

    /// Print connection diagnostics.
    #[arg(short, long)]
    debug: bool,

    /// Connection port (requires --host).
    #[arg(short = 'p', long, requires = "host")]
    port: Option<u16>,

    /// User for connection (requires --host).
    #[arg(short = 'u', long, requires = "host")]
    user: Option<String>,

    /// Host for connection.
    #[arg(
        short = 'H',
        long,
        conflicts_with = "target",
        required_unless_present = "target"
    )]
    host: Option<String>,

    /// Password for connection; prompted when omitted and needed.
    #[arg(short = 'P', long)]
    password: Option<String>,

    /// Path to the OpenSSH private key; omit to use ssh-agent and default keys.
    #[arg(short = 'k', long)]
    key_path: Option<String>,

    /// Path to the OpenSSH user certificate (`*-cert.pub`).
    #[arg(short = 'c', long, requires = "key_path")]
    openssh_cert_path: Option<String>,

    /// Force one authentication method; omit for automatic order.
    #[arg(short = 'a', long, value_enum)]
    auth_method: Option<AuthMethod>,
}

// Setters complete the read/write surface of the CLI value; the current main
// flow only reads values, so tests exercise the setters for now.
#[allow(dead_code)]
impl Cli {
    pub(crate) fn set_target(&mut self, target: Option<String>) {
        self.target = target;
    }

    pub(crate) fn set_debug(&mut self, debug: bool) {
        self.debug = debug;
    }

    pub(crate) fn set_port(&mut self, port: Option<u16>) {
        self.port = port;
    }

    pub(crate) fn set_user(&mut self, user: Option<String>) {
        self.user = user;
    }

    pub(crate) fn set_host(&mut self, host: Option<String>) {
        self.host = host;
    }

    pub(crate) fn set_password(&mut self, password: Option<String>) {
        self.password = password;
    }

    pub(crate) fn set_key_path(&mut self, key_path: Option<String>) {
        self.key_path = key_path;
    }

    pub(crate) fn set_openssh_cert_path(&mut self, openssh_cert_path: Option<String>) {
        self.openssh_cert_path = openssh_cert_path;
    }

    pub(crate) fn set_auth_method(&mut self, auth_method: Option<AuthMethod>) {
        self.auth_method = auth_method;
    }
}

impl Cli {
    pub(crate) fn target(&self) -> Option<&str> {
        self.target.as_deref()
    }

    pub(crate) fn debug(&self) -> bool {
        self.debug
    }

    pub(crate) fn port(&self) -> Option<u16> {
        self.port
    }

    pub(crate) fn user(&self) -> Option<&str> {
        self.user.as_deref()
    }

    pub(crate) fn host(&self) -> Option<&str> {
        self.host.as_deref()
    }

    pub(crate) fn password(&self) -> Option<&str> {
        self.password.as_deref()
    }

    pub(crate) fn key_path(&self) -> Option<&str> {
        self.key_path.as_deref()
    }

    pub(crate) fn openssh_cert_path(&self) -> Option<&str> {
        self.openssh_cert_path.as_deref()
    }

    pub(crate) fn auth_method(&self) -> Option<AuthMethod> {
        self.auth_method
    }

    pub(crate) fn resolve_target(&self) -> anyhow::Result<String> {
        if let Some(target) = self.target() {
            return Ok(target.to_string());
        }

        let Some(host) = self.host() else {
            bail!("provide a positional target or --host");
        };

        let host = match self.port() {
            Some(port) => format!("{host}:{port}"),
            None => host.to_string(),
        };

        Ok(match self.user() {
            Some(user) => format!("{user}@{host}"),
            None => host,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Cli {
        Cli::try_parse_from(args).expect("cli args parse")
    }

    #[test]
    fn uses_positional_target_as_is() {
        let cli = parse(&["rovik", "user@example.com:2222"]);

        assert_eq!(
            cli.resolve_target().expect("target resolves"),
            "user@example.com:2222"
        );
    }

    #[test]
    fn builds_target_from_flags() {
        let cli = parse(&[
            "rovik",
            "--host",
            "example.com",
            "--port",
            "2222",
            "--user",
            "deploy",
        ]);

        assert_eq!(
            cli.resolve_target().expect("target resolves"),
            "deploy@example.com:2222"
        );
    }

    #[test]
    fn builds_target_from_host_only() {
        let cli = parse(&["rovik", "--host", "example.com"]);

        assert_eq!(
            cli.resolve_target().expect("target resolves"),
            "example.com"
        );
    }

    #[test]
    fn rejects_target_and_host_together() {
        assert!(
            Cli::try_parse_from(["rovik", "user@example.com:22", "--host", "example.com"]).is_err()
        );
    }

    #[test]
    fn shows_help_when_no_arguments_are_given() {
        let err = Cli::try_parse_from(["rovik"]).expect_err("missing args show help");

        assert_eq!(
            err.kind(),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
    }

    #[test]
    fn parses_authentication_flags() {
        let cli = parse(&[
            "rovik",
            "user@example.com",
            "--key-path",
            "id_ed25519",
            "--openssh-cert-path",
            "id_ed25519-cert.pub",
            "--auth-method",
            "publickey",
        ]);

        assert_eq!(cli.key_path(), Some("id_ed25519"));
        assert_eq!(cli.openssh_cert_path(), Some("id_ed25519-cert.pub"));
        assert_eq!(cli.auth_method(), Some(AuthMethod::PublicKey));
        assert_eq!(
            rovik_ssh::AuthMethod::from(cli.auth_method().expect("auth method present")),
            rovik_ssh::AuthMethod::PublicKey
        );
    }

    #[test]
    fn certificate_path_requires_key_path() {
        assert!(
            Cli::try_parse_from([
                "rovik",
                "user@example.com",
                "--openssh-cert-path",
                "id_ed25519-cert.pub",
            ])
            .is_err()
        );
    }

    #[test]
    fn parses_keyboard_interactive_auth_method() {
        let cli = parse(&[
            "rovik",
            "user@example.com",
            "--auth-method",
            "keyboard-interactive",
        ]);

        assert_eq!(cli.auth_method(), Some(AuthMethod::KeyboardInteractive));
        assert_eq!(
            rovik_ssh::AuthMethod::from(cli.auth_method().expect("auth method present")),
            rovik_ssh::AuthMethod::KeyboardInteractive
        );
    }

    #[test]
    fn getters_and_setters_round_trip() {
        let mut cli = parse(&["rovik", "--host", "example.com"]);

        cli.set_target(Some(String::from("user@example.com:2222")));
        cli.set_debug(true);
        cli.set_port(Some(2222));
        cli.set_user(Some(String::from("deploy")));
        cli.set_host(Some(String::from("other.example.com")));
        cli.set_password(Some(String::from("secret")));
        cli.set_key_path(Some(String::from("id_ed25519")));
        cli.set_openssh_cert_path(Some(String::from("id_ed25519-cert.pub")));
        cli.set_auth_method(Some(AuthMethod::Password));

        assert_eq!(cli.target(), Some("user@example.com:2222"));
        assert!(cli.debug());
        assert_eq!(cli.port(), Some(2222));
        assert_eq!(cli.user(), Some("deploy"));
        assert_eq!(cli.host(), Some("other.example.com"));
        assert_eq!(cli.password(), Some("secret"));
        assert_eq!(cli.key_path(), Some("id_ed25519"));
        assert_eq!(cli.openssh_cert_path(), Some("id_ed25519-cert.pub"));
        assert_eq!(cli.auth_method(), Some(AuthMethod::Password));
    }
}
