//! Authenticated encryption and key derivation for the inventory store.
//!
//! AES-256-GCM seals the inventory with a random 256-bit key. The key comes
//! either from the OS keychain or from an Argon2id derivation of the user's
//! master password. Key material lives in [`EncryptionKey`], a zeroizing
//! wrapper that deliberately implements neither `Clone` nor `Debug` so a key
//! can never be duplicated or printed by accident.

use aes_gcm::{
    Aes256Gcm,
    aead::{Aead, KeyInit, Payload},
};
use zeroize::Zeroizing;

use crate::{Error, Result, envelope};

/// Length of the AES-256-GCM key in bytes.
pub const KEY_LEN: usize = 32;
/// Length of the GCM nonce in bytes.
pub const NONCE_LEN: usize = 12;
/// Length of the Argon2id salt in bytes.
pub const SALT_LEN: usize = 16;

/// Argon2id memory cost in KiB (OWASP interactive-login recommendation).
pub const ARGON2_MEMORY_KIB: u32 = 19_456;
/// Argon2id time cost.
pub const ARGON2_TIME_COST: u32 = 2;
/// Argon2id parallelism.
pub const ARGON2_PARALLELISM: u32 = 1;

/// Fill `dest` with cryptographically secure random bytes.
pub fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut buf = [0u8; N];
    getrandom::fill(&mut buf)
        .map_err(|error| Error::Crypto(format!("random generation failed: {error}")))?;
    Ok(buf)
}

/// A zeroizing holder for the inventory encryption key.
///
/// The key is cleared from memory on drop. It intentionally does not implement
/// `Clone` or `Debug`: duplicating or printing a live key is a leak.
pub struct EncryptionKey(Zeroizing<[u8; KEY_LEN]>);

impl EncryptionKey {
    /// Wrap raw key bytes; the buffer is moved into the zeroizing wrapper.
    pub fn new(bytes: [u8; KEY_LEN]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// Borrow the raw key bytes for a cipher operation.
    pub fn as_slice(&self) -> &[u8] {
        self.0.as_slice()
    }
}

/// Seal `plaintext` with AES-256-GCM, returning the ciphertext with the
/// authentication tag appended. `aad` binds the envelope header so it cannot
/// be tampered with.
pub fn seal(
    key: &EncryptionKey,
    nonce: &[u8; NONCE_LEN],
    plaintext: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>> {
    let cipher = cipher(key)?;
    let nonce = nonce_array(nonce)?;
    cipher
        .encrypt(
            &nonce,
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|error| Error::Crypto(format!("encryption failed: {error}")))
}

/// Open a GCM ciphertext (tag appended) and verify it against `aad`. A wrong
/// key or any tampering surfaces as [`Error::Authentication`].
pub fn open(
    key: &EncryptionKey,
    nonce: &[u8; NONCE_LEN],
    ciphertext: &[u8],
    aad: &[u8],
) -> Result<Vec<u8>> {
    let cipher = cipher(key)?;
    let nonce = nonce_array(nonce)?;
    cipher
        .decrypt(
            &nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| Error::Authentication)
}

/// Derive a 256-bit key from a master password with Argon2id.
pub fn derive_key(
    password: &[u8],
    salt: &[u8],
    memory_kib: u32,
    time_cost: u32,
    parallelism: u32,
) -> Result<EncryptionKey> {
    let params = argon2::Params::new(memory_kib, time_cost, parallelism, Some(KEY_LEN))
        .map_err(|error| Error::Crypto(format!("invalid Argon2 parameters: {error}")))?;
    let argon2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut out = [0u8; KEY_LEN];
    argon2
        .hash_password_into(password, salt, &mut out)
        .map_err(|error| Error::Crypto(format!("key derivation failed: {error}")))?;
    Ok(EncryptionKey::new(out))
}

fn cipher(key: &EncryptionKey) -> Result<Aes256Gcm> {
    let key = key_array(key.as_slice())?;
    Ok(Aes256Gcm::new(&key))
}

fn key_array(bytes: &[u8]) -> Result<aes_gcm::Key<Aes256Gcm>> {
    bytes
        .try_into()
        .map_err(|_| Error::Crypto(String::from("invalid encryption key length")))
}

fn nonce_array(bytes: &[u8; NONCE_LEN]) -> Result<aes_gcm::aead::Nonce<Aes256Gcm>> {
    bytes
        .as_slice()
        .try_into()
        .map_err(|_| Error::Crypto(String::from("invalid nonce length")))
}

/// Hash a project password with Argon2id.
///
/// Returns a string in the form `<base64(salt)>.<base64(derived_key)>`.
/// The derived key is 256 bits; verification re-derives and compares.
pub fn hash_password(password: &[u8]) -> Result<String> {
    let salt = random_bytes::<SALT_LEN>()?;
    let params = argon2::Params::new(
        ARGON2_MEMORY_KIB,
        ARGON2_TIME_COST,
        ARGON2_PARALLELISM,
        Some(KEY_LEN),
    )
    .map_err(|error| Error::Crypto(format!("invalid Argon2 parameters: {error}")))?;
    let argon2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut out = [0u8; KEY_LEN];
    argon2
        .hash_password_into(password, &salt, &mut out)
        .map_err(|error| Error::Crypto(format!("password hashing failed: {error}")))?;
    Ok(format!(
        "{}.{}",
        envelope::b64_encode(&salt),
        envelope::b64_encode(&out)
    ))
}

/// Verify a project password against a stored hash.
///
/// Returns `Ok(true)` when the password matches, `Ok(false)` when it does not.
pub fn verify_password(password: &[u8], stored: &str) -> Result<bool> {
    let mut parts = stored.split('.');
    let salt_b64 = parts
        .next()
        .ok_or_else(|| Error::Crypto(String::from("malformed password hash: missing salt")))?;
    let key_b64 = parts
        .next()
        .ok_or_else(|| Error::Crypto(String::from("malformed password hash: missing key")))?;
    if parts.next().is_some() {
        return Err(Error::Crypto(String::from(
            "malformed password hash: too many parts",
        )));
    }
    let salt = envelope::b64_decode(salt_b64)?;
    if salt.len() != SALT_LEN {
        return Err(Error::Crypto(format!(
            "malformed password hash: salt is {} bytes, expected {}",
            salt.len(),
            SALT_LEN
        )));
    }
    let expected_key = envelope::b64_decode(key_b64)?;
    if expected_key.len() != KEY_LEN {
        return Err(Error::Crypto(format!(
            "malformed password hash: key is {} bytes, expected {}",
            expected_key.len(),
            KEY_LEN
        )));
    }
    let params = argon2::Params::new(
        ARGON2_MEMORY_KIB,
        ARGON2_TIME_COST,
        ARGON2_PARALLELISM,
        Some(KEY_LEN),
    )
    .map_err(|error| Error::Crypto(format!("invalid Argon2 parameters: {error}")))?;
    let argon2 = argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    let mut actual = [0u8; KEY_LEN];
    argon2
        .hash_password_into(password, &salt, &mut actual)
        .map_err(|error| Error::Crypto(format!("password verification failed: {error}")))?;
    let expected: [u8; KEY_LEN] = expected_key
        .try_into()
        .map_err(|_| Error::Crypto(String::from("malformed password hash: key length")))?;
    Ok(crypto_const_time_eq(&actual, &expected))
}

/// Constant-time equality for two byte slices of equal length.
fn crypto_const_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_and_open_round_trip() {
        let key = EncryptionKey::new([1u8; KEY_LEN]);
        let nonce = [2u8; NONCE_LEN];
        let aad = b"header";
        let plaintext = b"inventory payload";
        let ciphertext = seal(&key, &nonce, plaintext, aad).expect("seal");
        let opened = open(&key, &nonce, &ciphertext, aad).expect("open");
        assert_eq!(opened, plaintext);
    }

    #[test]
    fn open_rejects_wrong_key_aad_and_tampering() {
        let key = EncryptionKey::new([1u8; KEY_LEN]);
        let other = EncryptionKey::new([9u8; KEY_LEN]);
        let nonce = [2u8; NONCE_LEN];
        let aad = b"header";
        let ciphertext = seal(&key, &nonce, b"data", aad).expect("seal");

        assert!(matches!(
            open(&other, &nonce, &ciphertext, aad),
            Err(Error::Authentication)
        ));
        assert!(matches!(
            open(&key, &nonce, &ciphertext, b"other"),
            Err(Error::Authentication)
        ));

        let mut tampered = ciphertext.clone();
        tampered[0] ^= 0xff;
        assert!(matches!(
            open(&key, &nonce, &tampered, aad),
            Err(Error::Authentication)
        ));
    }

    #[test]
    fn derive_key_is_deterministic_and_salt_dependent() {
        let salt = [5u8; SALT_LEN];
        let first = derive_key(
            b"password",
            &salt,
            ARGON2_MEMORY_KIB,
            ARGON2_TIME_COST,
            ARGON2_PARALLELISM,
        )
        .expect("derive");
        let second = derive_key(
            b"password",
            &salt,
            ARGON2_MEMORY_KIB,
            ARGON2_TIME_COST,
            ARGON2_PARALLELISM,
        )
        .expect("derive");
        assert_eq!(first.as_slice(), second.as_slice());

        let other_salt = [6u8; SALT_LEN];
        let different = derive_key(
            b"password",
            &other_salt,
            ARGON2_MEMORY_KIB,
            ARGON2_TIME_COST,
            ARGON2_PARALLELISM,
        )
        .expect("derive");
        assert_ne!(first.as_slice(), different.as_slice());
    }

    #[test]
    fn random_bytes_differ_between_calls() {
        let first = random_bytes::<32>().expect("random");
        let second = random_bytes::<32>().expect("random");
        assert_ne!(first, second);
    }

    #[test]
    fn password_hash_and_verify() {
        let hash = hash_password(b"correct horse battery").expect("hash");
        assert!(verify_password(b"correct horse battery", &hash).expect("verify"));
        assert!(!verify_password(b"wrong password", &hash).expect("verify"));
    }

    #[test]
    fn password_hash_is_salt_dependent() {
        let first = hash_password(b"same password").expect("hash");
        let second = hash_password(b"same password").expect("hash");
        assert_ne!(first, second);
        assert!(verify_password(b"same password", &first).expect("verify"));
        assert!(verify_password(b"same password", &second).expect("verify"));
    }

    #[test]
    fn verify_password_rejects_malformed_hash() {
        assert!(verify_password(b"password", "not-a-hash").is_err());
        assert!(verify_password(b"password", "abc").is_err());
        assert!(verify_password(b"password", "abc.def.ghi").is_err());
    }
}
