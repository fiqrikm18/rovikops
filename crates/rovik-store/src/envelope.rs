//! The on-disk encrypted envelope: a versioned JSON header plus base64
//! nonce and ciphertext. The header fields are bound as AES-GCM associated
//! data so the protection mode and KDF parameters cannot be swapped.

use data_encoding::BASE64;
use serde::{Deserialize, Serialize};

use crate::crypto;
use crate::{Error, Result};

/// Format version of the encrypted envelope. Version 1 fixes Argon2id with
/// the parameters in [`crate::crypto`]; future parameter changes bump this.
pub const ENVELOPE_VERSION: u32 = 1;

/// How the inventory encryption key is protected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Protection {
    /// The key lives in the OS keychain.
    Keychain,
    /// The key is derived from a master password with Argon2id.
    Password,
}

/// Argon2id parameters recorded with a password-protected inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KdfParams {
    /// Key derivation algorithm identifier; only `argon2id` is supported.
    pub algorithm: String,
    /// Base64 salt fed to the KDF.
    pub salt: String,
    /// Argon2id memory cost in KiB.
    pub memory_kib: u32,
    /// Argon2id time cost.
    pub time_cost: u32,
    /// Argon2id parallelism.
    pub parallelism: u32,
}

/// The serialized encrypted inventory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Envelope {
    /// Envelope format version.
    pub version: u32,
    /// Key protection mode.
    pub protection: Protection,
    /// KDF parameters; present only for [`Protection::Password`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kdf: Option<KdfParams>,
    /// Base64 GCM nonce.
    pub nonce: String,
    /// Base64 AES-256-GCM ciphertext with the authentication tag appended.
    pub ciphertext: String,
}

/// Header bytes authenticated by every seal/open call. Rebuilt from the
/// parsed envelope on decrypt, so it matches only when the header is intact.
#[derive(Serialize)]
struct Aad<'a> {
    version: u32,
    protection: &'a Protection,
    #[serde(skip_serializing_if = "Option::is_none")]
    kdf: Option<&'a KdfParams>,
    nonce: &'a str,
}

/// Compute the associated data for an envelope header.
pub fn associated_data(
    version: u32,
    protection: &Protection,
    kdf: Option<&KdfParams>,
    nonce_b64: &str,
) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec(&Aad {
        version,
        protection,
        kdf,
        nonce: nonce_b64,
    })?)
}

/// Serialize the envelope to pretty-printed JSON bytes.
pub fn to_json(envelope: &Envelope) -> Result<Vec<u8>> {
    Ok(serde_json::to_vec_pretty(envelope)?)
}

/// Parse encrypted-envelope bytes.
pub fn from_json(bytes: &[u8]) -> Result<Envelope> {
    Ok(serde_json::from_slice(bytes)?)
}

/// True when the bytes look like an encrypted envelope rather than a legacy
/// plaintext `Inventory` (which has no `version` or `protection` key).
pub fn looks_encrypted(bytes: &[u8]) -> bool {
    match serde_json::from_slice::<serde_json::Value>(bytes) {
        Ok(value) => value.get("version").is_some() && value.get("protection").is_some(),
        Err(_) => false,
    }
}

/// Encode raw bytes as standard base64.
pub fn b64_encode(bytes: &[u8]) -> String {
    BASE64.encode(bytes)
}

/// Decode a base64 field.
pub fn b64_decode(value: &str) -> Result<Vec<u8>> {
    BASE64
        .decode(value.as_bytes())
        .map_err(|error| Error::Crypto(format!("invalid base64 field: {error}")))
}

/// Decode the envelope nonce into a fixed-size GCM nonce.
pub fn decode_nonce(value: &str) -> Result<[u8; crypto::NONCE_LEN]> {
    let bytes = b64_decode(value)?;
    bytes
        .try_into()
        .map_err(|_| Error::Crypto(String::from("invalid nonce length")))
}

/// Build the KDF parameter block for a fresh password-mode inventory.
pub fn default_kdf(salt: &[u8; crypto::SALT_LEN]) -> KdfParams {
    KdfParams {
        algorithm: String::from("argon2id"),
        salt: b64_encode(salt),
        memory_kib: crypto::ARGON2_MEMORY_KIB,
        time_cost: crypto::ARGON2_TIME_COST,
        parallelism: crypto::ARGON2_PARALLELISM,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn associated_data_is_deterministic_for_identical_headers() {
        let kdf = default_kdf(&[7u8; crypto::SALT_LEN]);
        let first = associated_data(1, &Protection::Password, Some(&kdf), "nonce").expect("aad");
        let second = associated_data(1, &Protection::Password, Some(&kdf), "nonce").expect("aad");
        assert_eq!(first, second);
        let different = associated_data(1, &Protection::Keychain, None, "nonce").expect("aad");
        assert_ne!(first, different);
    }

    #[test]
    fn envelope_round_trips_through_json() {
        let envelope = Envelope {
            version: ENVELOPE_VERSION,
            protection: Protection::Password,
            kdf: Some(default_kdf(&[3u8; crypto::SALT_LEN])),
            nonce: b64_encode(&[0u8; crypto::NONCE_LEN]),
            ciphertext: b64_encode(b"secret"),
        };
        let bytes = to_json(&envelope).expect("serialize");
        let parsed = from_json(&bytes).expect("parse");
        assert_eq!(parsed, envelope);
        assert!(looks_encrypted(&bytes));
    }

    #[test]
    fn legacy_plaintext_is_not_mistaken_for_an_envelope() {
        let legacy = br#"{"projects":[],"connections":[]}"#;
        assert!(!looks_encrypted(legacy));
        assert!(!looks_encrypted(b"not json at all"));
    }

    #[test]
    fn nonce_decoding_rejects_wrong_lengths() {
        let short = b64_encode(&[0u8; 8]);
        assert!(decode_nonce(&short).is_err());
        let good = b64_encode(&[1u8; crypto::NONCE_LEN]);
        assert_eq!(
            decode_nonce(&good).expect("nonce"),
            [1u8; crypto::NONCE_LEN]
        );
    }
}
