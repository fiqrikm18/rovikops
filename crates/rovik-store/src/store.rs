//! JSON file persistence for the local project and connection inventory.
//!
//! The inventory is encrypted at rest with AES-256-GCM. The encryption key
//! lives either in the OS keychain (the default) or is derived from a master
//! password with Argon2id when the keychain is unavailable. [`Store::open`]
//! resolves which path applies and returns an [`OpenOutcome`] the front end
//! acts on; every write is atomic so a torn file can never replace good data.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::crypto::{self, EncryptionKey, KEY_LEN, NONCE_LEN, SALT_LEN};
use crate::envelope::{self, ENVELOPE_VERSION, Envelope, KdfParams, Protection};
use crate::keychain::{Keychain, OsKeychain};
use crate::{Error, Inventory, Result};

/// A local JSON-backed inventory store.
///
/// `Store` only holds the file path and the keychain backend; the decryption
/// key lives in an [`UnlockedStore`] session produced by [`Store::open`], so
/// the key is never duplicated or printed through this handle.
#[derive(Clone)]
pub struct Store {
    path: PathBuf,
    keychain: Arc<dyn Keychain>,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store")
            .field("path", &self.path)
            .finish_non_exhaustive()
    }
}

/// An unlocked session: the decryption key plus the file it belongs to.
///
/// The key is zeroized on drop. The session is intentionally neither `Clone`
/// nor `Debug`.
pub struct UnlockedStore {
    key: EncryptionKey,
    path: PathBuf,
    protection: Protection,
    kdf: Option<KdfParams>,
}

impl UnlockedStore {
    /// Encrypt `inventory` and write it atomically to the session's path.
    pub fn save(&self, inventory: &Inventory) -> Result<()> {
        let nonce = crypto::random_bytes::<NONCE_LEN>()?;
        let envelope = build_envelope(
            inventory,
            &self.key,
            &nonce,
            self.protection,
            self.kdf.as_ref(),
        )?;
        write_atomic(&self.path, &envelope::to_json(&envelope)?)
    }

    /// The inventory file this session belongs to.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl std::fmt::Debug for UnlockedStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The key is deliberately omitted so a session can never leak it.
        f.debug_struct("UnlockedStore")
            .field("path", &self.path)
            .field("protection", &self.protection)
            .finish_non_exhaustive()
    }
}

/// The inventory plus the session that unlocked it.
#[derive(Debug)]
pub struct Unlocked {
    /// The session holding the decryption key.
    pub session: UnlockedStore,
    /// The decrypted inventory.
    pub inventory: Inventory,
}

/// The result of [`Store::open`].
#[derive(Debug)]
pub enum OpenOutcome {
    /// Ready to use: a keychain-mode file decrypted, or the first-run
    /// keychain file created by `open`.
    Unlocked(Unlocked),
    /// An existing password-mode file. Prompt for the master password, then
    /// call [`Store::unlock_with_password`].
    NeedsPassword,
    /// No protected file yet and the keychain is unavailable: either a fresh
    /// first run (`pending` is `None`) or a legacy plaintext file that could
    /// not be migrated (`pending` is the inventory to protect). Prompt the
    /// user to set a master password, then call
    /// [`Store::create_with_password`].
    NeedsSetup {
        /// Inventory to protect with the new master password, if any.
        pending: Option<Inventory>,
    },
    /// A keychain-mode file exists but the keychain entry is missing or the
    /// keychain is unreachable. There is no password fallback.
    KeychainUnavailable(String),
    /// A read, parse, or crypto error that prompting cannot fix.
    Error(String),
}

impl Store {
    /// Create a store that reads and writes `path` using the OS keychain.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            keychain: Arc::new(OsKeychain::new()),
        }
    }

    /// Create a store with an injected keychain backend. Used by tests and
    /// any caller that needs a non-default secure store.
    #[cfg(test)]
    pub(crate) fn with_keychain(path: impl Into<PathBuf>, keychain: Arc<dyn Keychain>) -> Self {
        Self {
            path: path.into(),
            keychain,
        }
    }

    /// Default inventory file for the current user and platform.
    ///
    /// Returns `None` only when the platform data directory cannot be
    /// determined.
    pub fn default_path() -> Option<PathBuf> {
        default_data_dir().map(|dir| dir.join("inventory.json"))
    }

    /// Path of the backing inventory file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Inspect the inventory file and resolve the unlock state.
    ///
    /// On a first run with a working keychain this creates the encrypted
    /// keychain-mode file and returns [`OpenOutcome::Unlocked`]; it never
    /// writes when a password is required. Legacy plaintext files are
    /// migrated to the keychain when possible, otherwise reported through
    /// [`OpenOutcome::NeedsSetup`].
    pub fn open(&self) -> OpenOutcome {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return self.first_run(),
            Err(error) => {
                return OpenOutcome::Error(format!("could not read inventory: {error}"));
            }
        };
        if envelope::looks_encrypted(&bytes) {
            self.open_encrypted(&bytes)
        } else {
            self.migrate_legacy(&bytes)
        }
    }

    /// Decrypt an existing password-mode file with the master password.
    pub fn unlock_with_password(&self, password: &str) -> Result<Unlocked> {
        let bytes = std::fs::read(&self.path)?;
        let envelope = envelope::from_json(&bytes)?;
        match envelope.protection {
            Protection::Password => {}
            Protection::Keychain => {
                return Err(Error::Validation(String::from(
                    "inventory is keychain-protected, not password-protected",
                )));
            }
        }
        let kdf = envelope.kdf.as_ref().ok_or_else(|| {
            Error::Crypto(String::from("password inventory is missing KDF parameters"))
        })?;
        if kdf.algorithm != "argon2id" {
            return Err(Error::Crypto(format!(
                "unsupported KDF algorithm {}",
                kdf.algorithm
            )));
        }
        let salt = envelope::b64_decode(&kdf.salt)?;
        let key = crypto::derive_key(
            password.as_bytes(),
            &salt,
            kdf.memory_kib,
            kdf.time_cost,
            kdf.parallelism,
        )?;
        let inventory = decrypt_envelope(&envelope, &key)?;
        let session = UnlockedStore {
            key,
            path: self.path.clone(),
            protection: Protection::Password,
            kdf: envelope.kdf.clone(),
        };
        Ok(Unlocked { session, inventory })
    }

    /// Protect `inventory` with a new master password and write it.
    pub fn create_with_password(&self, inventory: &Inventory, password: &str) -> Result<Unlocked> {
        let salt = crypto::random_bytes::<SALT_LEN>()?;
        let kdf = envelope::default_kdf(&salt);
        let key = crypto::derive_key(
            password.as_bytes(),
            &salt,
            kdf.memory_kib,
            kdf.time_cost,
            kdf.parallelism,
        )?;
        let nonce = crypto::random_bytes::<NONCE_LEN>()?;
        let envelope = build_envelope(inventory, &key, &nonce, Protection::Password, Some(&kdf))?;
        write_atomic(&self.path, &envelope::to_json(&envelope)?)?;
        let session = UnlockedStore {
            key,
            path: self.path.clone(),
            protection: Protection::Password,
            kdf: Some(kdf),
        };
        Ok(Unlocked {
            session,
            inventory: inventory.clone(),
        })
    }

    fn first_run(&self) -> OpenOutcome {
        match self.keychain.get() {
            Ok(Some(key)) => self.create_keychain_file(key),
            Ok(None) => match crypto::random_bytes::<KEY_LEN>()
                .and_then(|key| self.keychain.set(&key).map(|()| key))
            {
                Ok(key) => self.create_keychain_file(key),
                Err(_) => OpenOutcome::NeedsSetup { pending: None },
            },
            Err(_) => OpenOutcome::NeedsSetup { pending: None },
        }
    }

    fn create_keychain_file(&self, key: [u8; KEY_LEN]) -> OpenOutcome {
        let inventory = Inventory::with_default_project();
        match self.write_keychain(&inventory, key) {
            Ok(session) => OpenOutcome::Unlocked(Unlocked { session, inventory }),
            Err(error) => OpenOutcome::Error(error.to_string()),
        }
    }

    fn open_encrypted(&self, bytes: &[u8]) -> OpenOutcome {
        let envelope = match envelope::from_json(bytes) {
            Ok(envelope) => envelope,
            Err(error) => {
                return OpenOutcome::Error(format!("inventory file is invalid: {error}"));
            }
        };
        match envelope.protection {
            Protection::Password => OpenOutcome::NeedsPassword,
            Protection::Keychain => match self.keychain.get() {
                Ok(Some(key)) => self.decrypt_keychain(&envelope, key),
                Ok(None) => OpenOutcome::KeychainUnavailable(String::from(
                    "the keychain key entry is missing",
                )),
                Err(error) => OpenOutcome::KeychainUnavailable(error.to_string()),
            },
        }
    }

    fn decrypt_keychain(&self, envelope: &Envelope, key: [u8; KEY_LEN]) -> OpenOutcome {
        let encryption_key = EncryptionKey::new(key);
        match decrypt_envelope(envelope, &encryption_key) {
            Ok(inventory) => {
                let session = UnlockedStore {
                    key: encryption_key,
                    path: self.path.clone(),
                    protection: Protection::Keychain,
                    kdf: None,
                };
                OpenOutcome::Unlocked(Unlocked { session, inventory })
            }
            Err(error) => OpenOutcome::Error(error.to_string()),
        }
    }

    fn migrate_legacy(&self, bytes: &[u8]) -> OpenOutcome {
        let inventory = match serde_json::from_slice::<Inventory>(bytes) {
            Ok(inventory) => inventory,
            Err(error) => {
                return OpenOutcome::Error(format!("inventory file is invalid: {error}"));
            }
        };
        match self.keychain.get() {
            Ok(Some(key)) => self.migrate_with_keychain(inventory, key),
            Ok(None) => match crypto::random_bytes::<KEY_LEN>()
                .and_then(|key| self.keychain.set(&key).map(|()| key))
            {
                Ok(key) => self.migrate_with_keychain(inventory, key),
                Err(_) => OpenOutcome::NeedsSetup {
                    pending: Some(inventory),
                },
            },
            Err(_) => OpenOutcome::NeedsSetup {
                pending: Some(inventory),
            },
        }
    }

    fn migrate_with_keychain(&self, inventory: Inventory, key: [u8; KEY_LEN]) -> OpenOutcome {
        match self.write_keychain(&inventory, key) {
            Ok(session) => OpenOutcome::Unlocked(Unlocked { session, inventory }),
            Err(error) => OpenOutcome::Error(error.to_string()),
        }
    }

    fn write_keychain(&self, inventory: &Inventory, key: [u8; KEY_LEN]) -> Result<UnlockedStore> {
        let encryption_key = EncryptionKey::new(key);
        let nonce = crypto::random_bytes::<NONCE_LEN>()?;
        let envelope = build_envelope(
            inventory,
            &encryption_key,
            &nonce,
            Protection::Keychain,
            None,
        )?;
        write_atomic(&self.path, &envelope::to_json(&envelope)?)?;
        Ok(UnlockedStore {
            key: encryption_key,
            path: self.path.clone(),
            protection: Protection::Keychain,
            kdf: None,
        })
    }
}

fn build_envelope(
    inventory: &Inventory,
    key: &EncryptionKey,
    nonce: &[u8; NONCE_LEN],
    protection: Protection,
    kdf: Option<&KdfParams>,
) -> Result<Envelope> {
    let nonce_b64 = envelope::b64_encode(nonce);
    let aad = envelope::associated_data(ENVELOPE_VERSION, &protection, kdf, &nonce_b64)?;
    let plaintext = serde_json::to_vec(inventory)?;
    let ciphertext = crypto::seal(key, nonce, &plaintext, &aad)?;
    Ok(Envelope {
        version: ENVELOPE_VERSION,
        protection,
        kdf: kdf.cloned(),
        nonce: nonce_b64,
        ciphertext: envelope::b64_encode(&ciphertext),
    })
}

fn decrypt_envelope(envelope: &Envelope, key: &EncryptionKey) -> Result<Inventory> {
    if envelope.version != ENVELOPE_VERSION {
        return Err(Error::Crypto(format!(
            "unsupported inventory format version {}",
            envelope.version
        )));
    }
    let nonce = envelope::decode_nonce(&envelope.nonce)?;
    let ciphertext = envelope::b64_decode(&envelope.ciphertext)?;
    let aad = envelope::associated_data(
        envelope.version,
        &envelope.protection,
        envelope.kdf.as_ref(),
        &envelope.nonce,
    )?;
    let plaintext = crypto::open(key, &nonce, &ciphertext, &aad)?;
    Ok(serde_json::from_slice(&plaintext)?)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
        restrict_dir_permissions(parent);
    }
    let temp = temp_path(path);
    {
        use std::io::Write;
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    restrict_file_permissions(&temp);
    std::fs::rename(&temp, path)?;
    Ok(())
}

fn temp_path(path: &Path) -> PathBuf {
    let mut os = path.as_os_str().to_os_string();
    os.push(".tmp");
    PathBuf::from(os)
}

#[cfg(unix)]
fn restrict_file_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
}

#[cfg(unix)]
fn restrict_dir_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn restrict_file_permissions(_path: &Path) {}

#[cfg(not(unix))]
fn restrict_dir_permissions(_path: &Path) {}

fn default_data_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| home::home_dir().map(|home| home.join("AppData").join("Roaming")))?;
        Some(base.join("Rovik"))
    }
    #[cfg(target_os = "macos")]
    {
        let home = home::home_dir()?;
        Some(
            home.join("Library")
                .join("Application Support")
                .join("Rovik"),
        )
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(xdg).join("rovik"));
        }
        let home = home::home_dir()?;
        Some(home.join(".local").join("share").join("rovik"))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let home = home::home_dir()?;
        Some(home.join(".rovik"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tempfile::tempdir;

    use super::*;
    use crate::keychain::MockKeychain;
    use crate::{AuthMode, ConnectionAuth, ConnectionDraft};

    fn sample_inventory() -> Inventory {
        let mut inventory = Inventory::with_default_project();
        let project = inventory
            .create_project_with_password("Production", None)
            .expect("project creates");
        inventory
            .create_connection(
                project.id,
                ConnectionDraft {
                    name: String::from("web-01"),
                    target: String::from("deploy@web-01.example.com"),
                    auth: ConnectionAuth {
                        mode: AuthMode::PublicKey,
                        key_path: Some(String::from("C:/keys/id_ed25519")),
                        openssh_cert_path: None,
                    },
                },
            )
            .expect("connection creates");
        inventory
    }

    fn mock_store(path: &Path) -> (Store, Arc<MockKeychain>) {
        let keychain = Arc::new(MockKeychain::new());
        let store = Store::with_keychain(path, keychain.clone());
        (store, keychain)
    }

    #[test]
    fn first_run_creates_an_encrypted_keychain_file() {
        let dir = tempdir().expect("temp dir");
        let path = dir.path().join("inventory.json");
        let (store, keychain) = mock_store(&path);

        let OpenOutcome::Unlocked(unlocked) = store.open() else {
            panic!("first run should unlock");
        };
        assert_eq!(unlocked.inventory, Inventory::with_default_project());
        assert!(path.exists());

        let bytes = std::fs::read(&path).expect("file reads");
        assert!(envelope::looks_encrypted(&bytes));
        let marker = b"Default project";
        assert!(
            !bytes
                .windows(marker.len())
                .any(|window| window == &marker[..]),
            "plaintext leaked into the encrypted file"
        );
        assert!(keychain.stored().is_some());
    }

    #[test]
    fn keychain_mode_reopens_and_persists_changes() {
        let dir = tempdir().expect("temp dir");
        let path = dir.path().join("inventory.json");
        let (store, keychain) = mock_store(&path);

        let OpenOutcome::Unlocked(mut unlocked) = store.open() else {
            panic!("first run unlocks");
        };
        unlocked.inventory = sample_inventory();
        unlocked.session.save(&unlocked.inventory).expect("save");

        // Reopen with the same keychain so the key is still available.
        let store2 = Store::with_keychain(&path, keychain.clone());
        let OpenOutcome::Unlocked(reopened) = store2.open() else {
            panic!("reopen unlocks");
        };
        assert_eq!(reopened.inventory, sample_inventory());
    }

    #[test]
    fn keychain_mode_with_a_missing_entry_is_unavailable() {
        let dir = tempdir().expect("temp dir");
        let path = dir.path().join("inventory.json");
        let (store_a, _) = mock_store(&path);
        assert!(matches!(store_a.open(), OpenOutcome::Unlocked(_)));

        // A different, empty keychain simulates a lost or deleted entry.
        let (store_b, _) = mock_store(&path);
        assert!(matches!(
            store_b.open(),
            OpenOutcome::KeychainUnavailable(_)
        ));
    }

    #[test]
    fn unavailable_keychain_falls_back_to_password_protection() {
        let dir = tempdir().expect("temp dir");
        let path = dir.path().join("inventory.json");
        let (store, keychain) = mock_store(&path);
        keychain.set_unavailable(true);

        assert!(matches!(
            store.open(),
            OpenOutcome::NeedsSetup { pending: None }
        ));
        assert!(!path.exists());

        let inventory = sample_inventory();
        let unlocked = store
            .create_with_password(&inventory, "correct horse battery")
            .expect("password store creates");
        assert_eq!(unlocked.inventory, inventory);
        assert!(path.exists());

        // Reopening with the keychain still down requires the password.
        let (store2, _) = mock_store(&path);
        assert!(matches!(store2.open(), OpenOutcome::NeedsPassword));
        assert!(matches!(
            store2.unlock_with_password("wrong password"),
            Err(Error::Authentication)
        ));
        let unlocked = store2
            .unlock_with_password("correct horse battery")
            .expect("correct password unlocks");
        assert_eq!(unlocked.inventory, inventory);
    }

    #[test]
    fn tampered_ciphertext_fails_authentication() {
        let dir = tempdir().expect("temp dir");
        let path = dir.path().join("inventory.json");
        let (store, _) = mock_store(&path);
        store
            .create_with_password(&sample_inventory(), "tamper test password")
            .expect("password store creates");

        let bytes = std::fs::read(&path).expect("read");
        let mut envelope = envelope::from_json(&bytes).expect("parse");
        let mut ciphertext = envelope::b64_decode(&envelope.ciphertext).expect("decode");
        ciphertext[0] ^= 0xff;
        envelope.ciphertext = envelope::b64_encode(&ciphertext);
        std::fs::write(&path, envelope::to_json(&envelope).expect("serialize")).expect("write");

        let (store2, _) = mock_store(&path);
        assert!(matches!(
            store2.unlock_with_password("tamper test password"),
            Err(Error::Authentication)
        ));
    }

    #[test]
    fn legacy_plaintext_migrates_to_the_keychain() {
        let dir = tempdir().expect("temp dir");
        let path = dir.path().join("inventory.json");
        let inventory = sample_inventory();
        std::fs::write(
            &path,
            serde_json::to_vec_pretty(&inventory).expect("serialize"),
        )
        .expect("write plaintext");

        let (store, keychain) = mock_store(&path);
        let OpenOutcome::Unlocked(unlocked) = store.open() else {
            panic!("migration unlocks");
        };
        assert_eq!(unlocked.inventory, inventory);
        assert!(envelope::looks_encrypted(
            &std::fs::read(&path).expect("read")
        ));

        let store2 = Store::with_keychain(&path, keychain.clone());
        let OpenOutcome::Unlocked(reopened) = store2.open() else {
            panic!("reopen unlocks");
        };
        assert_eq!(reopened.inventory, inventory);
    }

    #[test]
    fn legacy_plaintext_with_unavailable_keychain_requests_setup() {
        let dir = tempdir().expect("temp dir");
        let path = dir.path().join("inventory.json");
        let inventory = sample_inventory();
        let plaintext = serde_json::to_vec_pretty(&inventory).expect("serialize");
        std::fs::write(&path, &plaintext).expect("write plaintext");

        let (store, keychain) = mock_store(&path);
        keychain.set_unavailable(true);
        let OpenOutcome::NeedsSetup { pending } = store.open() else {
            panic!("expected setup");
        };
        assert_eq!(pending, Some(inventory.clone()));
        // The plaintext file is left untouched until a password protects it.
        assert_eq!(std::fs::read(&path).expect("read"), plaintext);

        let unlocked = store
            .create_with_password(&pending.expect("pending"), "recovery password")
            .expect("password store creates");
        assert_eq!(unlocked.inventory, inventory);
        assert!(envelope::looks_encrypted(
            &std::fs::read(&path).expect("read")
        ));
    }

    #[test]
    fn malformed_file_reports_an_error() {
        let dir = tempdir().expect("temp dir");
        let path = dir.path().join("inventory.json");
        std::fs::write(&path, b"this is definitely not a valid inventory").expect("write");

        let (store, _) = mock_store(&path);
        assert!(matches!(store.open(), OpenOutcome::Error(_)));
    }

    #[test]
    fn default_path_ends_with_inventory_json() {
        if let Some(path) = Store::default_path() {
            assert_eq!(
                path.file_name().and_then(|name| name.to_str()),
                Some("inventory.json")
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn inventory_file_is_owner_only_on_unix() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempdir().expect("temp dir");
        let path = dir.path().join("inventory.json");
        let (store, _) = mock_store(&path);
        let OpenOutcome::Unlocked(unlocked) = store.open() else {
            panic!("first run unlocks");
        };
        unlocked.session.save(&unlocked.inventory).expect("save");

        let mode = std::fs::metadata(&path)
            .expect("metadata")
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
