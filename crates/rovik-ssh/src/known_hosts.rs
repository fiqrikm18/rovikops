//! OpenSSH `known_hosts` verification for the SSH provider.
//!
//! Plain server keys, `@cert-authority` host certificates, and `@revoked`
//! entries are matched against the host the client dialed. Verification
//! fails closed: a host with no matching trusted entry is rejected.

use crate::error::{Error, Result};
use crate::{HostKeyConfirmationHandler, UnknownHostKey};
use data_encoding::BASE64_MIME;
use hmac::{Hmac, KeyInit, Mac};
use russh::keys::ssh_key::certificate::CertType;
use russh::keys::ssh_key::{Fingerprint, HashAlg};
use russh::keys::{Certificate, PublicKey, PublicKeyOrCertificate};
use sha1::Sha1;
use std::path::Path;
use std::sync::Arc;
use tokio::io::AsyncWriteExt;

/// Verify `server_key` for `host` and `port` against the `known_hosts` file
/// at `path`.
///
/// A missing file means no host is known, so the request fails as
/// [`Error::UnknownHostKey`]. Any other file error is returned as a remote
/// error.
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

/// Verify `server_key`, offering an unknown plain key to `confirmation_handler`.
///
/// Only [`Error::UnknownHostKey`] from a plain key reaches the handler.
/// Approval appends the key at `path`; refusal returns
/// [`Error::HostKeyRejected`] without writing. A `None` handler keeps the
/// fail-closed [`Error::UnknownHostKey`] result.
pub(crate) async fn verify_or_confirm_server_key(
    host: &str,
    port: u16,
    server_key: &PublicKeyOrCertificate,
    path: &Path,
    confirmation_handler: Option<&HostKeyConfirmationHandler>,
) -> Result<()> {
    let error = match verify_server_key(host, port, server_key, path).await {
        Ok(()) => return Ok(()),
        Err(error) => error,
    };
    let Error::UnknownHostKey { host, port } = error else {
        return Err(error);
    };
    let Some(handler) = confirmation_handler else {
        return Err(Error::UnknownHostKey { host, port });
    };
    let PublicKeyOrCertificate::PublicKey { key, .. } = server_key else {
        return Err(Error::UnknownHostKey { host, port });
    };

    let details = UnknownHostKey {
        host: host.clone(),
        port,
        algorithm: key.algorithm().to_string(),
        fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
    };
    let handler = Arc::clone(handler);
    let approved = tokio::task::spawn_blocking(move || handler(&details))
        .await
        .map_err(|err| Error::remote("confirm host key", err))?
        .map_err(|err| Error::remote("confirm host key", err))?;

    if !approved {
        return Err(Error::HostKeyRejected { host, port });
    }

    append_known_host(&host, port, key, path).await
}

/// Append a plain server key entry for `host` and `port` to `known_hosts`.
///
/// Creates the parent directory when missing and adds a separating newline
/// if the file does not end with one.
pub(crate) async fn append_known_host(
    host: &str,
    port: u16,
    key: &PublicKey,
    path: &Path,
) -> Result<()> {
    let encoded = key
        .to_openssh()
        .map_err(|err| Error::remote("encode host key", err))?;
    let line = format!("{} {encoded}\n", host_key(host, port));

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|err| Error::remote("create known_hosts directory", err))?;
    }
    let existing = match tokio::fs::read(path).await {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(Error::remote("read known_hosts", error)),
    };
    let needs_newline = !existing.is_empty() && !existing.ends_with(b"\n");

    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .await
        .map_err(|err| Error::remote("open known_hosts", err))?;
    if needs_newline {
        file.write_all(b"\n")
            .await
            .map_err(|err| Error::remote("write known_hosts", err))?;
    }
    file.write_all(line.as_bytes())
        .await
        .map_err(|err| Error::remote("write known_hosts", err))?;
    file.flush()
        .await
        .map_err(|err| Error::remote("flush known_hosts", err))?;
    Ok(())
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
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicUsize, Ordering};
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

    #[tokio::test]
    async fn confirms_unknown_plain_key_and_appends_after_approval() {
        let host_key = public_key(&generate_key());
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join(".ssh").join("known_hosts");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let handler: HostKeyConfirmationHandler = {
            let seen = Arc::clone(&seen);
            Arc::new(move |details| {
                seen.lock().expect("prompt log lock").push(details.clone());
                Ok(true)
            })
        };

        let result = verify_or_confirm_server_key(
            "example.com",
            2222,
            &PublicKeyOrCertificate::from(host_key.clone()),
            &path,
            Some(&handler),
        )
        .await;

        result.expect("approved host key is accepted");
        {
            let seen = seen.lock().expect("prompt log lock");
            assert_eq!(seen.len(), 1);
            assert_eq!(seen[0].host, "example.com");
            assert_eq!(seen[0].port, 2222);
            assert_eq!(seen[0].algorithm, "ssh-ed25519");
            assert_eq!(
                seen[0].fingerprint,
                host_key.fingerprint(HashAlg::Sha256).to_string()
            );
            assert!(seen[0].fingerprint.starts_with("SHA256:"));
        }

        let contents = std::fs::read_to_string(&path).expect("known_hosts written");
        assert_eq!(
            contents,
            format!(
                "[example.com]:2222 {}\n",
                host_key.to_openssh().expect("key encodes")
            )
        );

        let verified = verify_server_key(
            "example.com",
            2222,
            &PublicKeyOrCertificate::from(host_key),
            &path,
        )
        .await;
        assert!(verified.is_ok());
    }

    #[tokio::test]
    async fn rejects_unknown_plain_key_when_confirmation_declined() {
        let host_key = public_key(&generate_key());
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("known_hosts");
        let handler: HostKeyConfirmationHandler = Arc::new(|_| Ok(false));

        let result = verify_or_confirm_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
            Some(&handler),
        )
        .await;

        assert!(matches!(result, Err(Error::HostKeyRejected { .. })));
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn keeps_unknown_key_rejected_without_confirmation_handler() {
        let host_key = public_key(&generate_key());
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("known_hosts");

        let result = verify_or_confirm_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
            None,
        )
        .await;

        assert!(matches!(result, Err(Error::UnknownHostKey { .. })));
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn does_not_prompt_for_changed_or_revoked_keys() {
        let host_key = public_key(&generate_key());
        let recorded_key = public_key(&generate_key());
        let directory = tempfile::tempdir().expect("temp dir");
        let path = directory.path().join("known_hosts");
        std::fs::write(
            &path,
            format!("{}\n", key_line("example.com", &recorded_key)),
        )
        .expect("known_hosts writes");
        let calls = Arc::new(AtomicUsize::new(0));
        let handler: HostKeyConfirmationHandler = {
            let calls = Arc::clone(&calls);
            Arc::new(move |_| {
                calls.fetch_add(1, Ordering::Relaxed);
                Ok(true)
            })
        };

        let changed = verify_or_confirm_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key.clone()),
            &path,
            Some(&handler),
        )
        .await;
        assert!(matches!(changed, Err(Error::HostKeyChanged { .. })));

        std::fs::write(&path, format!("{}\n", revoked_line("*", &host_key)))
            .expect("known_hosts writes");
        let revoked = verify_or_confirm_server_key(
            "example.com",
            22,
            &PublicKeyOrCertificate::from(host_key),
            &path,
            Some(&handler),
        )
        .await;
        assert!(matches!(revoked, Err(Error::HostKeyRevoked { .. })));
        assert_eq!(calls.load(Ordering::Relaxed), 0);
    }

    #[tokio::test]
    async fn append_known_host_separates_entry_from_existing_content() {
        let existing_key = public_key(&generate_key());
        let host_key = public_key(&generate_key());
        let (_directory, path) = known_hosts_file(&[key_line("other.example.com", &existing_key)]);

        append_known_host("example.com", 22, &host_key, &path)
            .await
            .expect("host key appends");

        let contents = std::fs::read_to_string(&path).expect("known_hosts reads");
        assert_eq!(
            contents,
            format!(
                "{}\nexample.com {}\n",
                key_line("other.example.com", &existing_key),
                host_key.to_openssh().expect("key encodes")
            )
        );
        assert!(
            verify_server_key(
                "example.com",
                22,
                &PublicKeyOrCertificate::from(host_key),
                &path,
            )
            .await
            .is_ok()
        );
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
