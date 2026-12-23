use russh::MethodKind;

pub(crate) struct Config {
    user: String,
    host: String,
    port: u16,
    password: Option<String>,

    key_path: Option<String>,
    openssh_cert_path: Option<String>,
    authenticate_method: Option<MethodKind>,
}

impl Config {
    pub fn from_target(target: String) -> Self {
        if target.trim().is_empty() {
            return Self {
                user: String::from("root"),
                host: String::from("127.0.0.1"),
                port: 22,
                password: None,
                key_path: None,
                openssh_cert_path: None,
                authenticate_method: None,
            };
        }

        let (raw_user, raw_host_port) = match target.split_once('@') {
            Some((u, hp)) => (u, hp),
            None => ("", target.as_str()),
        };

        let user = if raw_user.is_empty() {
            String::from("root")
        } else {
            raw_user.to_string()
        };

        let (raw_host, raw_port) = match raw_host_port.split_once(':') {
            Some((h, p)) => (h, Some(p)),
            None => (raw_host_port, None),
        };

        let host = if raw_host.is_empty() {
            String::from("127.0.0.1")
        } else {
            raw_host.to_string()
        };

        let port = raw_port.and_then(|p| p.parse::<u16>().ok()).unwrap_or(22);

        Self {
            user,
            host,
            port,
            password: None,
            key_path: None,
            openssh_cert_path: None,
            authenticate_method: None,
        }
    }

    pub fn to_socket_addrs(&self) -> (String, u16) {
        (self.host.clone(), self.port)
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

    pub fn key_path(&self) -> Option<&String> {
        self.key_path.as_ref()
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
    fn parse_from_target_with_full_str_target() {
        let target = String::from("root@127.0.0.1:22");

        let config = Config::from_target(target);
        assert_eq!(config.user, "root");
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 22);

        let target = String::from("root@180.19.19.19:2222");

        let config = Config::from_target(target);
        assert_eq!(config.user, "root");
        assert_eq!(config.host, "180.19.19.19");
        assert_eq!(config.port, 2222);
    }

    #[test]
    fn parse_from_target_with_empty_str_target() {
        let target = String::from("");

        let config = Config::from_target(target);
        assert_eq!(config.user, "root");
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 22);
    }

    #[test]
    fn parse_from_target_with_full_str_target_without_port() {
        let target = String::from("root@127.0.0.1");

        let config = Config::from_target(target);
        assert_eq!(config.user, "root");
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 22);
    }

    #[test]
    fn parse_from_target_with_empty_str_target_only_host_and_port() {
        let target = String::from("127.0.0.1:22");

        let config = Config::from_target(target);
        assert_eq!(config.user, "root");
        assert_eq!(config.host, "127.0.0.1");
        assert_eq!(config.port, 22);
    }

    #[test]
    fn to_socket_addrs_returns_parsed_host_and_port() {
        let target = String::from("deploy@10.0.0.5:2222");

        let config = Config::from_target(target);
        assert_eq!(config.to_socket_addrs(), (String::from("10.0.0.5"), 2222));
    }

    #[test]
    fn to_socket_addrs_with_empty_target_returns_defaults() {
        let target = String::from("");

        let config = Config::from_target(target);
        assert_eq!(config.to_socket_addrs(), (String::from("127.0.0.1"), 22));
    }

    #[test]
    fn parse_from_target_with_invalid_port_falls_back_to_default() {
        let target = String::from("root@127.0.0.1:notaport");

        let config = Config::from_target(target);
        assert_eq!(config.port, 22);
    }

    #[test]
    fn parse_from_target_with_out_of_range_port_falls_back_to_default() {
        let target = String::from("root@127.0.0.1:70000");

        let config = Config::from_target(target);
        assert_eq!(config.port, 22);
    }
}
