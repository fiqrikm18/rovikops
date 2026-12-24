#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    pub(crate) user: Option<String>,
    pub(crate) host: String,
    pub(crate) port: Option<u16>,
}

pub(crate) fn parse_target(input: &str) -> Result<Option<Target>, String> {
    let input = input.trim();
    if input.is_empty() {
        return Ok(None);
    }

    parse_destination(input).map(Some)
}

pub(crate) fn parse_destination(input: &str) -> Result<Target, String> {
    let input = input.trim();
    let (user, destination) = match input.split_once('@') {
        Some((user, destination)) => {
            validate_user(user)?;
            (Some(user.to_string()), destination)
        }
        None => (None, input),
    };

    let (host, port) = parse_host_and_port(destination)?;
    Ok(Target { user, host, port })
}

pub(crate) fn parse_host_name(value: &str) -> Result<String, String> {
    if let Some(rest) = value.strip_prefix('[') {
        let Some(close) = rest.find(']') else {
            return Err(String::from("unclosed bracket in HostName"));
        };
        let host = &rest[..close];
        if !rest[close + 1..].is_empty() {
            return Err(String::from(
                "HostName must not include a port or trailing text after ']'",
            ));
        }
        validate_host(host)?;
        return Ok(host.to_string());
    }

    validate_host(value)?;
    if value.matches(':').count() == 1 {
        return Err(String::from("HostName must not include a port; use Port"));
    }

    Ok(value.to_string())
}

pub(crate) fn parse_port(value: &str) -> Result<u16, String> {
    if value.is_empty() {
        return Err(String::from("port must not be empty"));
    }
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(format!(
            "invalid port {value:?}: expected an integer in 1..=65535"
        ));
    }

    match value.parse::<u16>() {
        Ok(0) => Err(format!(
            "invalid port {value:?}: must be between 1 and 65535"
        )),
        Ok(port) => Ok(port),
        Err(_) => Err(format!(
            "invalid port {value:?}: must be between 1 and 65535"
        )),
    }
}

fn parse_host_and_port(destination: &str) -> Result<(String, Option<u16>), String> {
    if let Some(rest) = destination.strip_prefix('[') {
        let Some(close) = rest.find(']') else {
            return Err(String::from("unclosed bracket in host"));
        };
        let host = &rest[..close];
        validate_host(host)?;
        let tail = &rest[close + 1..];
        if tail.is_empty() {
            return Ok((host.to_string(), None));
        }
        let Some(port_text) = tail.strip_prefix(':') else {
            return Err(String::from("unexpected text after closing bracket"));
        };
        let port = parse_port(port_text)?;
        return Ok((host.to_string(), Some(port)));
    }

    let mut colons = destination
        .char_indices()
        .filter(|(_, character)| *character == ':')
        .map(|(index, _)| index);
    match (colons.next(), colons.next(), colons.next()) {
        (None, _, _) => {
            validate_host(destination)?;
            Ok((destination.to_string(), None))
        }
        (Some(index), None, _) => {
            let (host, port_text) = destination.split_at(index);
            validate_host(host)?;
            let port = parse_port(&port_text[1..])?;
            Ok((host.to_string(), Some(port)))
        }
        (Some(_), Some(_), _) => {
            validate_host(destination)?;
            Ok((destination.to_string(), None))
        }
    }
}

fn validate_user(user: &str) -> Result<(), String> {
    if user.is_empty() {
        return Err(String::from("user must not be empty"));
    }
    if user
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(String::from("user must not contain whitespace"));
    }
    Ok(())
}

fn validate_host(host: &str) -> Result<(), String> {
    if host.is_empty() {
        return Err(String::from("host must not be empty"));
    }
    if host
        .chars()
        .any(|character| character.is_whitespace() || character.is_control())
    {
        return Err(String::from("host must not contain whitespace"));
    }
    if host.contains('@') || host.contains('[') || host.contains(']') {
        return Err(String::from("host contains an invalid character"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn destination(
        user: Option<&str>,
        host: &str,
        port: Option<u16>,
    ) -> Result<Option<Target>, String> {
        Ok(Some(Target {
            user: user.map(str::to_string),
            host: host.to_string(),
            port,
        }))
    }

    #[test]
    fn parses_user_host_and_port() {
        assert_eq!(
            parse_target("deploy@example.com:2222"),
            destination(Some("deploy"), "example.com", Some(2222))
        );
        assert_eq!(
            parse_target("root@127.0.0.1:22"),
            destination(Some("root"), "127.0.0.1", Some(22))
        );
    }

    #[test]
    fn parses_host_without_user_or_port() {
        assert_eq!(
            parse_target("example.com"),
            destination(None, "example.com", None)
        );
        assert_eq!(
            parse_target("deploy@example.com"),
            destination(Some("deploy"), "example.com", None)
        );
        assert_eq!(
            parse_target("example.com:2222"),
            destination(None, "example.com", Some(2222))
        );
    }

    #[test]
    fn empty_and_whitespace_targets_request_defaults() {
        assert_eq!(parse_target("").expect("empty target"), None);
        assert_eq!(parse_target("   \t").expect("blank target"), None);
    }

    #[test]
    fn parses_bracketed_ipv6_with_and_without_port() {
        assert_eq!(
            parse_target("[2001:db8::1]:2222"),
            destination(None, "2001:db8::1", Some(2222))
        );
        assert_eq!(
            parse_target("deploy@[::1]:2200"),
            destination(Some("deploy"), "::1", Some(2200))
        );
        assert_eq!(
            parse_target("deploy@[::1]"),
            destination(Some("deploy"), "::1", None)
        );
    }

    #[test]
    fn parses_bare_ipv6_as_host_without_port() {
        assert_eq!(
            parse_target("2001:db8::1"),
            destination(None, "2001:db8::1", None)
        );
        assert_eq!(
            parse_target("deploy@::1"),
            destination(Some("deploy"), "::1", None)
        );
    }

    #[test]
    fn rejects_invalid_ports_without_falling_back() {
        for target in [
            "root@127.0.0.1:notaport",
            "root@127.0.0.1:0",
            "root@127.0.0.1:70000",
            "root@127.0.0.1:",
            "[::1]:0",
            "[::1]:",
            "[::1]:abc",
        ] {
            let error = parse_target(target).expect_err("invalid port must fail");
            assert!(
                error.contains("port"),
                "{target:?} error should mention port: {error}"
            );
        }
    }

    #[test]
    fn rejects_malformed_brackets_and_hosts() {
        for target in [
            "[::1",
            "[]",
            "[::1]extra",
            "[::1]:22:33",
            "@example.com",
            "user@",
            "user@@example.com",
            "user name@example.com",
            "user@exa mple.com",
        ] {
            assert!(parse_target(target).is_err(), "{target:?} must be rejected");
        }
    }

    #[test]
    fn host_name_accepts_plain_and_ipv6_hosts_without_ports() {
        assert_eq!(
            parse_host_name("example.com").expect("plain host"),
            "example.com"
        );
        assert_eq!(
            parse_host_name("2001:db8::1").expect("bare ipv6 host"),
            "2001:db8::1"
        );
        assert_eq!(
            parse_host_name("[2001:db8::1]").expect("bracketed ipv6 host"),
            "2001:db8::1"
        );
    }

    #[test]
    fn host_name_rejects_ports_and_whitespace() {
        for value in ["example.com:22", "[::1]:22", "", "exa mple.com"] {
            assert!(
                parse_host_name(value).is_err(),
                "{value:?} must be rejected"
            );
        }
    }
}
