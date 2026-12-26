use crate::error::{Error, Result};
use crate::target::{Target, parse_destination, parse_host_name, parse_port};
use home::home_dir;
use std::io;
use std::path::{Path, PathBuf};

/// A parsed snapshot of an OpenSSH client configuration file.
///
/// Only `Host`, `HostName`, `User`, `Port`, `IdentityFile`, and `ProxyJump`
/// are interpreted. Other directives are ignored. Loading or parsing a file
/// does not touch the network.
#[derive(Clone, Debug, Default)]
pub struct SshConfig {
    global: Directives,
    hosts: Vec<HostBlock>,
}

impl SshConfig {
    /// Load the user's `~/.ssh/config` file.
    ///
    /// A missing file yields an empty config. Other read errors and parse
    /// errors return [`Error::InvalidConfig`].
    pub fn load_default() -> Result<Self> {
        let Some(home) = home_dir() else {
            return Err(Error::InvalidConfig {
                path: PathBuf::from("~/.ssh/config"),
                line: None,
                message: String::from("home directory is not set"),
            });
        };
        let path = home.join(".ssh").join("config");
        match std::fs::read_to_string(&path) {
            Ok(contents) => parse_config(&contents, &path, Some(&home)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(Error::InvalidConfig {
                path,
                line: None,
                message: error.to_string(),
            }),
        }
    }

    /// Load an explicit SSH config file.
    ///
    /// Unlike [`load_default`](Self::load_default), a missing file is an
    /// error.
    pub fn from_file(path: &Path) -> Result<Self> {
        let home = home_dir();
        let contents = std::fs::read_to_string(path).map_err(|error| Error::InvalidConfig {
            path: path.to_path_buf(),
            line: None,
            message: error.to_string(),
        })?;

        parse_config(&contents, path, home.as_deref())
    }

    /// Return literal host aliases from `Host` lines in file order.
    ///
    /// Wildcard patterns, negated patterns, and duplicates are skipped. Each
    /// returned alias can be passed as a target with this config snapshot to
    /// apply its `HostName`, `User`, `Port`, identities, and `ProxyJump`.
    pub fn host_aliases(&self) -> Vec<String> {
        let mut aliases = Vec::new();
        for block in &self.hosts {
            for pattern in &block.patterns {
                if pattern.starts_with('!') || pattern.contains(['*', '?']) {
                    continue;
                }
                if !aliases.contains(pattern) {
                    aliases.push(pattern.clone());
                }
            }
        }
        aliases
    }

    pub(crate) fn resolve_target(&self, target: &Target) -> ResolvedDestination {
        let effective = self.effective_directives(&target.host);
        build_resolved(target, effective, true)
    }

    pub(crate) fn resolve_jump(&self, target: &Target) -> ResolvedDestination {
        let effective = self.effective_directives(&target.host);
        build_resolved(target, effective, false)
    }

    fn effective_directives(&self, host: &str) -> Directives {
        let mut effective = Directives::default();
        self.global.apply_to(&mut effective);
        for block in &self.hosts {
            if block.matches(host) {
                block.directives.apply_to(&mut effective);
            }
        }
        effective
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ResolvedDestination {
    pub(crate) user: String,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) identity_files: Vec<PathBuf>,
    pub(crate) proxy_jump: Vec<Target>,
}

impl ResolvedDestination {
    pub(crate) fn local_default() -> Self {
        Self {
            user: String::from("root"),
            host: String::from("127.0.0.1"),
            port: 22,
            identity_files: Vec::new(),
            proxy_jump: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Directives {
    host_name: Option<String>,
    user: Option<String>,
    port: Option<u16>,
    identity_files: Vec<PathBuf>,
    proxy_jump: Option<Vec<Target>>,
}

impl Directives {
    fn apply_to(&self, effective: &mut Directives) {
        if effective.host_name.is_none() {
            effective.host_name.clone_from(&self.host_name);
        }
        if effective.user.is_none() {
            effective.user.clone_from(&self.user);
        }
        if effective.port.is_none() {
            effective.port = self.port;
        }
        if effective.proxy_jump.is_none() {
            effective.proxy_jump.clone_from(&self.proxy_jump);
        }
        effective
            .identity_files
            .extend(self.identity_files.iter().cloned());
    }
}

#[derive(Clone, Debug)]
struct HostBlock {
    patterns: Vec<String>,
    directives: Directives,
}

impl HostBlock {
    fn matches(&self, host: &str) -> bool {
        let mut matched = false;
        for pattern in &self.patterns {
            if let Some(negated) = pattern.strip_prefix('!') {
                if wildcard_match(negated, host) {
                    return false;
                }
            } else if wildcard_match(pattern, host) {
                matched = true;
            }
        }
        matched
    }
}

#[derive(Clone, Copy)]
enum Section {
    Global,
    Host(usize),
    Ignored,
}

fn parse_config(contents: &str, path: &Path, home: Option<&Path>) -> Result<SshConfig> {
    let mut config = SshConfig::default();
    let mut section = Section::Global;

    for (index, raw_line) in contents.lines().enumerate() {
        let line_number = index + 1;
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        let (keyword, rest) = split_keyword(line);
        if keyword.eq_ignore_ascii_case("host") {
            let patterns =
                tokenize(rest).map_err(|message| config_error(path, line_number, message))?;
            if patterns.is_empty() {
                return Err(config_error(
                    path,
                    line_number,
                    "Host requires at least one pattern",
                ));
            }
            for pattern in &patterns {
                if pattern.is_empty() || pattern == "!" {
                    return Err(config_error(
                        path,
                        line_number,
                        "Host patterns must not be empty",
                    ));
                }
            }

            let block_index = config.hosts.len();
            config.hosts.push(HostBlock {
                patterns,
                directives: Directives::default(),
            });
            section = Section::Host(block_index);
            continue;
        }
        if keyword.eq_ignore_ascii_case("match") {
            section = Section::Ignored;
            continue;
        }
        if matches!(section, Section::Ignored) {
            continue;
        }

        let directives = match section {
            Section::Global => &mut config.global,
            Section::Host(index) => &mut config.hosts[index].directives,
            Section::Ignored => continue,
        };
        let keyword_lower = keyword.to_ascii_lowercase();
        match keyword_lower.as_str() {
            "hostname" => {
                let value = single_token(rest, "HostName", path, line_number)?;
                let host = parse_host_name(&value)
                    .map_err(|message| config_error(path, line_number, message))?;
                if directives.host_name.is_none() {
                    directives.host_name = Some(host);
                }
            }
            "user" => {
                let value = single_token(rest, "User", path, line_number)?;
                if value.is_empty()
                    || value
                        .chars()
                        .any(|character| character.is_whitespace() || character.is_control())
                {
                    return Err(config_error(
                        path,
                        line_number,
                        "User requires one non-empty value without whitespace",
                    ));
                }
                if directives.user.is_none() {
                    directives.user = Some(value);
                }
            }
            "port" => {
                let value = single_token(rest, "Port", path, line_number)?;
                let port = parse_port(&value)
                    .map_err(|message| config_error(path, line_number, message))?;
                if directives.port.is_none() {
                    directives.port = Some(port);
                }
            }
            "identityfile" => {
                let value = single_token(rest, "IdentityFile", path, line_number)?;
                if value.is_empty() {
                    return Err(config_error(
                        path,
                        line_number,
                        "IdentityFile requires a non-empty path",
                    ));
                }
                let identity_path = expand_identity_file(&value, home)
                    .map_err(|message| config_error(path, line_number, message))?;
                directives.identity_files.push(identity_path);
            }
            "proxyjump" => {
                let tokens =
                    tokenize(rest).map_err(|message| config_error(path, line_number, message))?;
                if tokens.is_empty() {
                    return Err(config_error(
                        path,
                        line_number,
                        "ProxyJump requires a value",
                    ));
                }
                let value = tokens.join(" ");
                let jumps = parse_proxy_jump(&value)
                    .map_err(|message| config_error(path, line_number, message))?;
                if directives.proxy_jump.is_none() {
                    directives.proxy_jump = Some(jumps);
                }
            }
            _ => {}
        }
    }

    Ok(config)
}

fn split_keyword(line: &str) -> (&str, &str) {
    let Some(index) = line.find(|character: char| character.is_whitespace() || character == '=')
    else {
        return (line, "");
    };
    let keyword = &line[..index];
    let rest = line[index..].trim_start();
    let rest = rest.strip_prefix('=').map_or(rest, str::trim_start);
    (keyword, rest)
}

fn tokenize(input: &str) -> std::result::Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut in_quotes = false;

    for character in input.chars() {
        if in_quotes {
            if character == '"' {
                in_quotes = false;
            } else {
                current.push(character);
            }
            in_token = true;
        } else if character == '"' {
            in_quotes = true;
            in_token = true;
        } else if character.is_whitespace() {
            if in_token {
                tokens.push(std::mem::take(&mut current));
                in_token = false;
            }
        } else {
            current.push(character);
            in_token = true;
        }
    }

    if in_quotes {
        return Err(String::from("unterminated quoted value"));
    }
    if in_token {
        tokens.push(current);
    }

    Ok(tokens)
}

fn single_token(rest: &str, keyword: &str, path: &Path, line_number: usize) -> Result<String> {
    let tokens = tokenize(rest).map_err(|message| config_error(path, line_number, message))?;
    match tokens.as_slice() {
        [value] => Ok(value.clone()),
        _ => Err(config_error(
            path,
            line_number,
            format!("{keyword} requires exactly one value"),
        )),
    }
}

fn parse_proxy_jump(value: &str) -> std::result::Result<Vec<Target>, String> {
    if value.trim().eq_ignore_ascii_case("none") {
        return Ok(Vec::new());
    }

    let mut jumps = Vec::new();
    for entry in value.split(',') {
        let entry = entry.trim();
        if entry.is_empty() {
            return Err(String::from("ProxyJump contains an empty destination"));
        }
        let target = parse_destination(entry)
            .map_err(|reason| format!("invalid ProxyJump destination {entry:?}: {reason}"))?;
        jumps.push(target);
    }
    Ok(jumps)
}

fn expand_identity_file(raw: &str, home: Option<&Path>) -> std::result::Result<PathBuf, String> {
    if raw == "~" {
        let Some(home) = home else {
            return Err(String::from(
                "cannot expand '~' because the home directory is not set",
            ));
        };
        return Ok(home.to_path_buf());
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        let Some(home) = home else {
            return Err(String::from(
                "cannot expand '~' because the home directory is not set",
            ));
        };
        return Ok(home.join(rest));
    }

    Ok(PathBuf::from(raw))
}

fn build_resolved(
    target: &Target,
    effective: Directives,
    include_proxy_jump: bool,
) -> ResolvedDestination {
    let Directives {
        host_name,
        user: config_user,
        port: config_port,
        identity_files,
        proxy_jump,
    } = effective;
    ResolvedDestination {
        user: target
            .user
            .clone()
            .or(config_user)
            .unwrap_or_else(|| String::from("root")),
        host: host_name.unwrap_or_else(|| target.host.clone()),
        port: target.port.or(config_port).unwrap_or(22),
        identity_files,
        proxy_jump: if include_proxy_jump {
            proxy_jump.unwrap_or_default()
        } else {
            Vec::new()
        },
    }
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut pattern_index = 0;
    let mut text_index = 0;
    let mut star_index = None;
    let mut star_text_index = 0;

    while text_index < text.len() {
        if pattern_index < pattern.len()
            && (pattern[pattern_index] == '?'
                || pattern[pattern_index].eq_ignore_ascii_case(&text[text_index]))
        {
            pattern_index += 1;
            text_index += 1;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == '*' {
            star_index = Some(pattern_index);
            pattern_index += 1;
            star_text_index = text_index;
        } else if let Some(star) = star_index {
            pattern_index = star + 1;
            star_text_index += 1;
            text_index = star_text_index;
        } else {
            return false;
        }
    }

    while pattern_index < pattern.len() && pattern[pattern_index] == '*' {
        pattern_index += 1;
    }
    pattern_index == pattern.len()
}

fn config_error(path: &Path, line: usize, message: impl Into<String>) -> Error {
    Error::InvalidConfig {
        path: path.to_path_buf(),
        line: Some(line),
        message: message.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(contents: &str) -> Result<SshConfig> {
        parse_config(contents, Path::new("config"), Some(Path::new("home")))
    }

    fn target(input: &str) -> Target {
        parse_destination(input).expect("target parses")
    }

    #[test]
    fn parses_keywords_comments_equals_and_quotes() {
        let config = parse(
            "# comment\n\
             \n\
             HOST web\n\
             \tHostName = Example.COM\n\
             Port=2222\n\
             User deploy\n\
             IdentityFile \"~/keys/my key\"\n\
             \t\n\
             UnknownDirective ignored\n",
        )
        .expect("config parses");

        let resolved = config.resolve_target(&target("web"));
        assert_eq!(resolved.host, "Example.COM");
        assert_eq!(resolved.port, 2222);
        assert_eq!(resolved.user, "deploy");
        assert_eq!(
            resolved.identity_files,
            vec![PathBuf::from("home").join("keys").join("my key")]
        );
    }

    #[test]
    fn matches_wildcards_negation_and_first_value() {
        let config = parse(
            "Host *.example.com !bad.example.com\n\
             \tUser net\n\
             Host *\n\
             \tUser fallback\n\
             \tPort 2022\n",
        )
        .expect("config parses");

        let internet = config.resolve_target(&target("web.example.com"));
        assert_eq!(internet.user, "net");
        assert_eq!(internet.port, 2022);

        let bad = config.resolve_target(&target("bad.example.com"));
        assert_eq!(bad.user, "fallback");
        assert_eq!(bad.port, 2022);
    }

    #[test]
    fn host_aliases_keep_literal_names_in_order_without_wildcards_or_duplicates() {
        let config = parse(
            "Host web db\n\
             Host *.example.com !bad.example.com worker?\n\
             Host web api\n",
        )
        .expect("config parses");

        assert_eq!(config.host_aliases(), vec!["web", "db", "api"]);
    }

    #[test]
    fn host_matching_is_case_insensitive() {
        let config = parse("Host WEB\n\tUser deploy\n").expect("config parses");

        assert_eq!(config.resolve_target(&target("web")).user, "deploy");
    }

    #[test]
    fn host_matching_supports_single_character_wildcard() {
        let config = parse("Host web?\n\tUser deploy\n").expect("config parses");

        assert_eq!(config.resolve_target(&target("web1")).user, "deploy");
        assert_eq!(config.resolve_target(&target("web10")).user, "root");
        assert_eq!(config.resolve_target(&target("we")).user, "root");
    }

    #[test]
    fn global_directives_match_every_host_before_host_blocks() {
        let config = parse(
            "User global\n\
             Port 2022\n\
             Host web\n\
             \tUser web-user\n\
             \tPort 2200\n",
        )
        .expect("config parses");

        let web = config.resolve_target(&target("web"));
        assert_eq!(web.user, "global");
        assert_eq!(web.port, 2022);

        let other = config.resolve_target(&target("other"));
        assert_eq!(other.user, "global");
        assert_eq!(other.port, 2022);
    }

    #[test]
    fn identity_files_accumulate_in_file_order() {
        let config = parse(
            "Host web\n\
             \tIdentityFile ~/one\n\
             Host web\n\
             \tIdentityFile ~/two\n\
             Host other\n\
             \tIdentityFile ~/other\n",
        )
        .expect("config parses");

        let resolved = config.resolve_target(&target("web"));
        assert_eq!(
            resolved.identity_files,
            vec![
                PathBuf::from("home").join("one"),
                PathBuf::from("home").join("two")
            ]
        );
    }

    #[test]
    fn first_matching_scalar_wins_within_and_across_blocks() {
        let config = parse(
            "Host web\n\
             \tUser first\n\
             \tPort 2000\n\
             Host web\n\
             \tUser second\n\
             \tPort 3000\n",
        )
        .expect("config parses");

        let resolved = config.resolve_target(&target("web"));
        assert_eq!(resolved.user, "first");
        assert_eq!(resolved.port, 2000);
    }

    #[test]
    fn target_values_override_config_values() {
        let config = parse(
            "Host web\n\
             \tHostName 10.0.0.5\n\
             \tUser config-user\n\
             \tPort 2200\n",
        )
        .expect("config parses");

        let resolved = config.resolve_target(&target("explicit@web:2322"));
        assert_eq!(resolved.host, "10.0.0.5");
        assert_eq!(resolved.user, "explicit");
        assert_eq!(resolved.port, 2322);
    }

    #[test]
    fn defaults_to_root_port_22_and_target_host() {
        let config = parse("").expect("empty config parses");

        let resolved = config.resolve_target(&target("example.com"));
        assert_eq!(resolved.user, "root");
        assert_eq!(resolved.port, 22);
        assert_eq!(resolved.host, "example.com");
    }

    #[test]
    fn skipped_match_sections_do_not_leak_directives() {
        let config = parse(
            "Host web\n\
             \tPort 2200\n\
             Match host web\n\
             \tPort 9999\n\
             Host other\n\
             \tUser other\n",
        )
        .expect("config parses");

        let web = config.resolve_target(&target("web"));
        assert_eq!(web.user, "root");
        assert_eq!(web.port, 2200);

        let other = config.resolve_target(&target("other"));
        assert_eq!(other.user, "other");
        assert_eq!(other.port, 22);
    }

    #[test]
    fn proxy_jump_none_disables_and_first_value_wins() {
        let config = parse(
            "Host web\n\
             \tProxyJump none\n\
             \tProxyJump bastion\n\
             Host direct\n\
             \tProxyJump bastion\n",
        )
        .expect("config parses");

        assert!(config.resolve_target(&target("web")).proxy_jump.is_empty());
        let direct = config.resolve_target(&target("direct"));
        assert_eq!(
            direct.proxy_jump,
            vec![Target {
                user: None,
                host: String::from("bastion"),
                port: None,
            }]
        );
    }

    #[test]
    fn proxy_jump_parses_chain_with_user_port_and_whitespace() {
        let config = parse(
            "Host web\n\
             \tProxyJump ops@bastion:2222, [2001:db8::1]:2200\n",
        )
        .expect("config parses");

        let jumps = config.resolve_target(&target("web")).proxy_jump;
        assert_eq!(
            jumps,
            vec![
                Target {
                    user: Some(String::from("ops")),
                    host: String::from("bastion"),
                    port: Some(2222),
                },
                Target {
                    user: None,
                    host: String::from("2001:db8::1"),
                    port: Some(2200),
                },
            ]
        );
    }

    #[test]
    fn jump_resolution_uses_jump_config_and_ignores_nested_proxy_jump() {
        let config = parse(
            "Host web\n\
             \tProxyJump ops@bastion\n\
             Host bastion\n\
             \tHostName 10.0.0.2\n\
             \tUser jump-user\n\
             \tPort 2200\n\
             \tIdentityFile ~/jump_key\n\
             \tProxyJump inner\n",
        )
        .expect("config parses");

        let jump_entry = config
            .resolve_target(&target("web"))
            .proxy_jump
            .into_iter()
            .next()
            .expect("jump entry exists");
        let jump = config.resolve_jump(&jump_entry);

        assert_eq!(jump.host, "10.0.0.2");
        assert_eq!(jump.user, "ops");
        assert_eq!(jump.port, 2200);
        assert_eq!(
            jump.identity_files,
            vec![PathBuf::from("home").join("jump_key")]
        );
        assert!(jump.proxy_jump.is_empty());
    }

    #[test]
    fn jump_resolution_uses_jump_config_host_user_when_entry_omits_them() {
        let config = parse(
            "Host web\n\
             \tProxyJump bastion\n\
             Host bastion\n\
             \tHostName 10.0.0.2\n\
             \tUser jump-user\n\
             \tPort 2200\n",
        )
        .expect("config parses");

        let jump_entry = config
            .resolve_target(&target("web"))
            .proxy_jump
            .into_iter()
            .next()
            .expect("jump entry exists");
        let jump = config.resolve_jump(&jump_entry);

        assert_eq!(jump.host, "10.0.0.2");
        assert_eq!(jump.user, "jump-user");
        assert_eq!(jump.port, 2200);
    }

    #[test]
    fn jump_entry_port_overrides_jump_config_port() {
        let config = parse(
            "Host web\n\
             \tProxyJump ops@bastion:2300\n\
             Host bastion\n\
             \tHostName 10.0.0.2\n\
             \tUser jump-user\n\
             \tPort 2200\n",
        )
        .expect("config parses");

        let jump_entry = config
            .resolve_target(&target("web"))
            .proxy_jump
            .into_iter()
            .next()
            .expect("jump entry exists");
        let jump = config.resolve_jump(&jump_entry);

        assert_eq!(jump.host, "10.0.0.2");
        assert_eq!(jump.user, "ops");
        assert_eq!(jump.port, 2300);
    }

    #[test]
    fn invalid_directives_report_line_numbers() {
        let cases = [
            ("Host web\n\tPort notaport\n", 2),
            ("Host web\n\tPort 0\n", 2),
            ("Host web\n\tPort 70000\n", 2),
            ("Host web\n\tHostName example.com:22\n", 2),
            ("Host web\n\tHostName [::1]:22\n", 2),
            ("Host web\n\tProxyJump a,,b\n", 2),
            ("Host web\n\tHost\n", 2),
            ("Host web\n\tIdentityFile \"unterminated\n", 2),
        ];

        for (contents, expected_line) in cases {
            let error = parse(contents).expect_err("config must fail");
            match error {
                Error::InvalidConfig { path, line, .. } => {
                    assert_eq!(path, Path::new("config"), "{contents:?}");
                    assert_eq!(line, Some(expected_line), "{contents:?}");
                }
                other => panic!("unexpected error for {contents:?}: {other}"),
            }
        }
    }

    #[test]
    fn relative_identity_files_are_kept_as_written() {
        let config = parse("Host web\n\tIdentityFile keys/id_ed25519\n").expect("config parses");

        assert_eq!(
            config.resolve_target(&target("web")).identity_files,
            vec![PathBuf::from("keys/id_ed25519")]
        );
    }

    #[test]
    fn from_file_reports_missing_explicit_file() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("missing");

        let error = SshConfig::from_file(&path).expect_err("missing file must fail");
        assert!(matches!(error, Error::InvalidConfig { line: None, .. }));
    }

    #[test]
    fn loaded_config_is_not_affected_by_later_file_changes() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("config");
        std::fs::write(&path, "Host web\n\tHostName first.example.com\n").expect("config writes");
        let config = SshConfig::from_file(&path).expect("config parses");

        std::fs::write(&path, "Host web\n\tHostName second.example.com\n")
            .expect("config rewrites");

        assert_eq!(
            config.resolve_target(&target("web")).host,
            "first.example.com"
        );
    }
}
