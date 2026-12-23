use anyhow::bail;
use clap::Parser;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None, arg_required_else_help = true)]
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

    /// Password for connection.
    #[arg(short = 'P', long)]
    password: Option<String>,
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
        let cli = parse(&["omnissh", "user@example.com:2222"]);

        assert_eq!(
            cli.resolve_target().expect("target resolves"),
            "user@example.com:2222"
        );
    }

    #[test]
    fn builds_target_from_flags() {
        let cli = parse(&[
            "omnissh",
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
        let cli = parse(&["omnissh", "--host", "example.com"]);

        assert_eq!(
            cli.resolve_target().expect("target resolves"),
            "example.com"
        );
    }

    #[test]
    fn rejects_target_and_host_together() {
        assert!(
            Cli::try_parse_from(["omnissh", "user@example.com:22", "--host", "example.com"])
                .is_err()
        );
    }

    #[test]
    fn shows_help_when_no_arguments_are_given() {
        let err = Cli::try_parse_from(["omnissh"]).expect_err("missing args show help");

        assert_eq!(
            err.kind(),
            clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
    }

    #[test]
    fn getters_and_setters_round_trip() {
        let mut cli = parse(&["omnissh", "--host", "example.com"]);

        cli.set_target(Some(String::from("user@example.com:2222")));
        cli.set_debug(true);
        cli.set_port(Some(2222));
        cli.set_user(Some(String::from("deploy")));
        cli.set_host(Some(String::from("other.example.com")));
        cli.set_password(Some(String::from("secret")));

        assert_eq!(cli.target(), Some("user@example.com:2222"));
        assert!(cli.debug());
        assert_eq!(cli.port(), Some(2222));
        assert_eq!(cli.user(), Some("deploy"));
        assert_eq!(cli.host(), Some("other.example.com"));
        assert_eq!(cli.password(), Some("secret"));
    }
}
