//! OpenSSH `known_hosts` verification for the SSH provider.
//!
//! Plain server keys, `@cert-authority` host certificates, and `@revoked`
//! entries are matched against the host the client dialed. Verification
//! fails closed: a host with no matching trusted entry is rejected.

use data_encoding::BASE64_MIME;
use hmac::{Hmac, KeyInit, Mac};
use omnissh_core::{Error, Result};
use russh::keys::ssh_key::certificate::CertType;
use russh::keys::ssh_key::{Fingerprint, HashAlg};
use russh::keys::{Certificate, PublicKey, PublicKeyOrCertificate};
use sha1::Sha1;
use std::path::Path;

/// Verify `server_key` for `host` and `port` against the `known_hosts` file
/// at `path`.
///
/// A missing file means no host is known, so the request fails as
/// [`Error::UnknownHostKey`]. Any other file error is returned as
/// [`Error::Remote`].
pub(crate) async fn verify_server_key(
    host: &str,
    port: u16,
    server_key: &PublicKeyOrCertificate,
    path: &Path,
) -> Result<()> {
    let contents = match tokio::fs::read_to_string(path).await {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(Error::remote("read known_hosts", error)),
    };

    verify_entries(host, port, server_key, &parse_known_hosts(&contents))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Marker {
    None,
    CertAuthority,
    Revoked,
}

#[derive(Debug)]
struct Entry {
    line: usize,
    marker: Marker,
    patterns: String,
    key: PublicKey,
}

fn parse_known_hosts(contents: &str) -> Vec<Entry> {
    contents
        .lines()
        .enumerate()
        .filter_map(|(index, line)| parse_known_hosts_line(index + 1, line))
        .collect()
}

fn parse_known_hosts_line(line_number: usize, line: &str) -> Option<Entry> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }

    let mut fields = line.split_whitespace();
    let first = fields.next()?;
    let (marker, patterns) = match first {
        "@cert-authority" => (Marker::CertAuthority, fields.next()?),
        "@revoked" => (Marker::Revoked, fields.next()?),
        _ if first.starts_with('@') => return None,
        _ => (Marker::None, first),
    };
    let key_type = fields.next()?;
    let key_base64 = fields.next()?;
    let key = PublicKey::from_openssh(&format!("{key_type} {key_base64}")).ok()?;

    Some(Entry {
        line: line_number,
        marker,
        patterns: patterns.to_string(),
        key,
    })
}

fn verify_entries(
    host: &str,
    port: u16,
    server_key: &PublicKeyOrCertificate,
    entries: &[Entry],
) -> Result<()> {
    let host_key = host_key(host, port);
    match server_key {
        PublicKeyOrCertificate::PublicKey { key, .. } => {
            verify_public_key(host, port, &host_key, key, entries)
        }
        PublicKeyOrCertificate::Certificate(certificate) => {
            verify_certificate(host, port, &host_key, certificate, entries)
        }
    }
}

fn verify_public_key(
    host: &str,
    port: u16,
    host_key: &str,
    key: &PublicKey,
    entries: &[Entry],
) -> Result<()> {
    let mut trusted = false;
    let mut changed_line = None;

    for entry in entries {
        if !host_matches(host_key, &entry.patterns) {
            continue;
        }

        // Compare key material only: comments are not part of a key's identity.
        match entry.marker {
            Marker::Revoked if entry.key.key_data() == key.key_data() => {
                return Err(Error::HostKeyRevoked {
                    host: host.to_string(),
                    port,
                    line: entry.line,
                });
            }
            Marker::None if entry.key.algorithm() == key.algorithm() => {
                if entry.key.key_data() == key.key_data() {
                    trusted = true;
                } else {
                    changed_line = changed_line.or(Some(entry.line));
                }
            }
            _ => {}
        }
    }

    if trusted {
        Ok(())
    } else if let Some(line) = changed_line {
        Err(Error::HostKeyChanged {
            host: host.to_string(),
            port,
            line,
        })
    } else {
        Err(Error::UnknownHostKey {
            host: host.to_string(),
            port,
        })
    }
}

fn verify_certificate(
    host: &str,
    port: u16,
    host_key: &str,
    certificate: &Certificate,
    entries: &[Entry],
) -> Result<()> {
    let rejected = |reason: String| Error::HostCertificateRejected {
        host: host.to_string(),
        port,
        reason,
    };

    for entry in entries {
        if entry.marker == Marker::Revoked
            && host_matches(host_key, &entry.patterns)
            && (entry.key.key_data() == certificate.public_key()
                || entry.key.key_data() == certificate.signature_key())
        {
            return Err(Error::HostKeyRevoked {
                host: host.to_string(),
                port,
                line: entry.line,
            });
        }
    }

    if certificate.cert_type() != CertType::Host {
        return Err(rejected("certificate is not a host certificate".into()));
    }

    let principals = certificate.valid_principals();
    if !principals.is_empty() && !principals.iter().any(|principal| principal == host) {
        return Err(rejected(format!("certificate is not valid for {host}")));
    }

    if !certificate.critical_options().is_empty() {
        return Err(rejected(
            "certificate has unsupported critical options".into(),
        ));
    }

    let ca_fingerprints: Vec<Fingerprint> = entries
        .iter()
        .filter(|entry| {
            entry.marker == Marker::CertAuthority && host_matches(host_key, &entry.patterns)
        })
        .map(|entry| entry.key.fingerprint(HashAlg::Sha256))
        .collect();
    if ca_fingerprints.is_empty() {
        return Err(rejected(
            "no @cert-authority entry matches this host".into(),
        ));
    }

    certificate
        .validate(&ca_fingerprints)
        .map_err(|error| rejected(error.to_string()))
}

fn host_key(host: &str, port: u16) -> String {
    if port == 22 {
        host.to_string()
    } else {
        format!("[{host}]:{port}")
    }
}

fn host_matches(host: &str, patterns: &str) -> bool {
    if patterns.starts_with("|1|") {
        return hashed_host_matches(host, patterns);
    }

    let mut matched = false;
    for pattern in patterns.split(',') {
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

fn hashed_host_matches(host: &str, pattern: &str) -> bool {
    let parts: Vec<&str> = pattern.split('|').collect();
    let ["", "1", salt, hash] = parts.as_slice() else {
        return false;
    };
    let (Ok(salt), Ok(hash)) = (
        BASE64_MIME.decode(salt.as_bytes()),
        BASE64_MIME.decode(hash.as_bytes()),
    ) else {
        return false;
    };
    let Ok(mut mac) = Hmac::<Sha1>::new_from_slice(&salt) else {
        return false;
    };
    mac.update(host.as_bytes());
    mac.verify_slice(&hash).is_ok()
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let mut pattern_index = 0;
    let mut text_index = 0;
    let mut star = None;
    let mut star_text_index = 0;

    while text_index < text.len() {
        if pattern_index < pattern.len()
            && (pattern[pattern_index] == '?' || pattern[pattern_index] == text[text_index])
        {
            pattern_index += 1;
            text_index += 1;
        } else if pattern_index < pattern.len() && pattern[pattern_index] == '*' {
            star = Some(pattern_index);
            star_text_index = text_index;
            pattern_index += 1;
        } else if let Some(star_index) = star {
            pattern_index = star_index + 1;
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

#[cfg(test)]
mod tests {
    use super::*;
    use russh::keys::key::safe_rng;
    use russh::keys::ssh_key::certificate::Builder;
    use russh::keys::{Algorithm, PrivateKey};
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn generate_key() -> PrivateKey {
        PrivateKey::random(&mut safe_rng(), Algorithm::Ed25519)
            .expect("ed25519 key generation succeeds")
    }

    fn public_key(private_key: &PrivateKey) -> PublicKey {
        private_key.public_key().clone()
    }

    fn key_line(pattern: &str, key: &PublicKey) -> String {
        format!("{pattern} {}", key.to_openssh().expect("key encodes"))
    }

    fn ca_line(pattern: &str, key: &PublicKey) -> String {
        format!("@cert-authority {}", key_line(pattern, key))
    }

    fn revoked_line(pattern: &str, key: &PublicKey) -> String {
        format!("@revoked {}", key_line(pattern, key))
    }

    fn known_hosts_file(lines: &[String]) -> (TempDir, PathBuf) {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("known_hosts");
        std::fs::write(&path, lines.join("\n")).expect("known_hosts file writes");
        (directory, path)
    }

    fn now() -> u64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("system clock is after the Unix epoch")
            .as_secs()
    }

    fn valid_window() -> (u64, u64) {
        let now = now();
        (now - 60, now + 3600)
    }

    fn certificate(
        ca: &PrivateKey,
        subject: &PublicKey,
        cert_type: CertType,
        principals: &[&str],
        valid_after: u64,
        valid_before: u64,
    ) -> Certificate {
        let mut builder = Builder::new([7u8; 16], subject.clone(), valid_after, valid_before)
            .expect("certificate fields are valid");
        builder.cert_type(cert_type).expect("cert type set once");
        for principal in principals {
            builder.valid_principal(*principal).expect("principal fits");
        }
        builder.sign(ca).expect("fixture CA signs")
    }

    fn host_certificate(
        ca: &PrivateKey,
        subject: &PublicKey,
        principals: &[&str],
        valid_after: u64,
        valid_before: u64,
    ) -> Certificate {
        certificate(
            ca,
            subject,
            CertType::Host,
            principals,
            valid_after,
            valid_before,
        )
    }

    #[tokio::test]
    async fn accepts_plain_key_on_default_port() {
        let host_key = public_key(&generate_key());
        let (_directory, path) = known_hosts_file(&[key_line("example.com", &host_key)]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn accepts_plain_key_on_nonstandard_port() {
        let host_key = public_key(&generate_key());
        let (_directory, path) = known_hosts_file(&[key_line("[example.com]:2222", &host_key)]);

        let result = verify_server_key(
            "example.com",
            2222,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn does_not_use_default_port_entry_for_nonstandard_port() {
        let host_key = public_key(&generate_key());
        let (_directory, path) = known_hosts_file(&[key_line("example.com", &host_key)]);

        let result = verify_server_key(
            "example.com",
            2222,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::UnknownHostKey { .. })));
    }

    #[tokio::test]
    async fn rejects_unknown_plain_key() {
        let host_key = public_key(&generate_key());
        let other_key = public_key(&generate_key());
        let (_directory, path) = known_hosts_file(&[key_line("other.example.com", &other_key)]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;

        match result {
            Err(Error::UnknownHostKey { host, port }) => {
                assert_eq!(host, "example.com");
                assert_eq!(port, 22);
            }
            other => panic!("expected UnknownHostKey, got {other:?}"),
        }
    }

    #[tokio::test]
    async fn rejects_changed_plain_key() {
        let host_key = public_key(&generate_key());
        let recorded_key = public_key(&generate_key());
        let (_directory, path) = known_hosts_file(&[key_line("example.com", &recorded_key)]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::HostKeyChanged { line: 1, .. })));
    }

    #[tokio::test]
    async fn rejects_revoked_key_even_when_trusted() {
        let host_key = public_key(&generate_key());
        let (_directory, path) = known_hosts_file(&[
            key_line("example.com", &host_key),
            revoked_line("example.com", &host_key),
        ]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::HostKeyRevoked { line: 2, .. })));
    }

    #[tokio::test]
    async fn certificate_authority_entry_does_not_trust_plain_key() {
        let host_key = public_key(&generate_key());
        let (_directory, path) = known_hosts_file(&[ca_line("example.com", &host_key)]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::UnknownHostKey { .. })));
    }

    #[tokio::test]
    async fn accepts_host_certificate_signed_by_trusted_ca() {
        let ca = generate_key();
        let ca_public = public_key(&ca);
        let subject = public_key(&generate_key());
        let (valid_after, valid_before) = valid_window();
        let certificate =
            host_certificate(&ca, &subject, &["example.com"], valid_after, valid_before);
        let (_directory, path) = known_hosts_file(&[ca_line("[example.com]:2222", &ca_public)]);

        let result = verify_server_key(
            "example.com",
            2222,
            &PublicKeyOrCertificate::Certificate(certificate),
            &path,
        )
        .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn accepts_wildcard_certificate_authority() {
        let ca = generate_key();
        let ca_public = public_key(&ca);
        let subject = public_key(&generate_key());
        let (valid_after, valid_before) = valid_window();
        let certificate = host_certificate(
            &ca,
            &subject,
            &["srv.example.com"],
            valid_after,
            valid_before,
        );
        let (_directory, path) = known_hosts_file(&[ca_line("*.example.com", &ca_public)]);

        let result = verify_server_key(
            "srv.example.com",
            22,
            &PublicKeyOrCertificate::Certificate(certificate),
            &path,
        )
        .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn rejects_certificate_from_untrusted_ca() {
        let signer = generate_key();
        let subject = public_key(&signer);
        let ca_public = public_key(&generate_key());
        let (valid_after, valid_before) = valid_window();
        let certificate = host_certificate(
            &signer,
            &subject,
            &["example.com"],
            valid_after,
            valid_before,
        );
        let (_directory, path) = known_hosts_file(&[ca_line("example.com", &ca_public)]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::Certificate(certificate),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::HostCertificateRejected { .. })));
    }

    #[tokio::test]
    async fn rejects_certificate_for_other_principal() {
        let ca = generate_key();
        let ca_public = public_key(&ca);
        let subject = public_key(&generate_key());
        let (valid_after, valid_before) = valid_window();
        let certificate = host_certificate(
            &ca,
            &subject,
            &["other.example.com"],
            valid_after,
            valid_before,
        );
        let (_directory, path) = known_hosts_file(&[ca_line("example.com", &ca_public)]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::Certificate(certificate),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::HostCertificateRejected { .. })));
    }

    #[tokio::test]
    async fn rejects_expired_host_certificate() {
        let ca = generate_key();
        let ca_public = public_key(&ca);
        let subject = public_key(&generate_key());
        let now = now();
        let certificate = host_certificate(&ca, &subject, &["example.com"], now - 7200, now - 3600);
        let (_directory, path) = known_hosts_file(&[ca_line("example.com", &ca_public)]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::Certificate(certificate),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::HostCertificateRejected { .. })));
    }

    #[tokio::test]
    async fn rejects_user_certificate() {
        let ca = generate_key();
        let ca_public = public_key(&ca);
        let subject = public_key(&generate_key());
        let (valid_after, valid_before) = valid_window();
        let certificate = certificate(
            &ca,
            &subject,
            CertType::User,
            &["example.com"],
            valid_after,
            valid_before,
        );
        let (_directory, path) = known_hosts_file(&[ca_line("example.com", &ca_public)]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::Certificate(certificate),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::HostCertificateRejected { .. })));
    }

    #[tokio::test]
    async fn rejects_revoked_certificate_authority() {
        let ca = generate_key();
        let ca_public = public_key(&ca);
        let subject = public_key(&generate_key());
        let (valid_after, valid_before) = valid_window();
        let certificate =
            host_certificate(&ca, &subject, &["example.com"], valid_after, valid_before);
        let (_directory, path) = known_hosts_file(&[
            revoked_line("*", &ca_public),
            ca_line("example.com", &ca_public),
        ]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::Certificate(certificate),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::HostKeyRevoked { line: 1, .. })));
    }

    #[tokio::test]
    async fn accepts_hashed_known_hosts_entry() {
        let host_key = public_key(&generate_key());
        let hashed = "|1|O33ESRMWPVkMYIwJ1Uw+n877jTo=|nuuC5vEqXlEZ/8BXQR7m619W6Ak=";
        let (_directory, path) = known_hosts_file(&[key_line(hashed, &host_key)]);

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn missing_known_hosts_file_treats_host_as_unknown() {
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("missing_known_hosts");
        let host_key = public_key(&generate_key());

        let result = verify_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;

        assert!(matches!(result, Err(Error::UnknownHostKey { .. })));
    }

    #[test]
    fn host_patterns_support_wildcards_and_negation() {
        assert!(host_matches("srv.example.com", "*.example.com"));
        assert!(host_matches(
            "srv.example.com",
            "other.example.com,*.example.com"
        ));
        assert!(host_matches("srv1.example.com", "srv?.example.com"));
        assert!(!host_matches(
            "bad.example.com",
            "*.example.com,!bad.example.com"
        ));
        assert!(!host_matches("example.org", "*.example.com"));
    }

    #[test]
    fn line_numbers_count_comments_and_blank_lines() {
        let key = public_key(&generate_key());
        let contents = format!("# comment\n\n{}\n", key_line("example.com", &key));

        let entries = parse_known_hosts(&contents);

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].line, 3);
    }

    #[test]
    fn skips_malformed_and_unknown_marker_lines() {
        let key = public_key(&generate_key());
        let contents = format!(
            "not a known_hosts line\n@unknown example.com ssh-ed25519 AAAA\n{}",
            key_line("example.com", &key)
        );

        let entries = parse_known_hosts(&contents);

        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].line, 3);
        assert_eq!(entries[0].patterns, "example.com");
    }
}
