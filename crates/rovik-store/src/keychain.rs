//! OS keychain access for the inventory encryption key.
//!
//! The [`Keychain`] trait isolates the store from the platform keychain so
//! tests can inject an in-memory backend. [`OsKeychain`] is the production
//! backend, backed by Windows Credential Manager, the macOS Keychain, and the
//! Linux Secret Service through the `keyring` crate. Secret Service is the
//! only Linux backend that persists across reboots; keyutils is an in-memory
//! cache and would silently lose the key, so it is not used.

use crate::crypto::KEY_LEN;
use crate::{Error, Result};

/// Keychain service name for the Rovik inventory key.
const SERVICE: &str = "rovik";
/// Keychain account name for the inventory key.
const ACCOUNT: &str = "inventory-key";

/// A source of the inventory encryption key from a secure store.
///
/// Implementations must be safe to share across threads. `get` returns
/// `Ok(None)` when no key has been stored yet; any platform failure is an
/// `Err`, which callers treat as "keychain unavailable" and fall back to
/// password protection.
pub(crate) trait Keychain: Send + Sync {
    /// Fetch the stored key, or `None` when the entry does not exist.
    fn get(&self) -> Result<Option<[u8; KEY_LEN]>>;
    /// Store the key, replacing any existing entry.
    fn set(&self, key: &[u8; KEY_LEN]) -> Result<()>;
}

/// The production OS keychain backend.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct OsKeychain;

impl OsKeychain {
    /// Create a handle to the platform keychain entry for the inventory key.
    pub(crate) fn new() -> Self {
        Self
    }

    fn entry(&self) -> std::result::Result<keyring::Entry, Error> {
        keyring::Entry::new(SERVICE, ACCOUNT).map_err(|error| Error::Keychain(error.to_string()))
    }
}

impl Keychain for OsKeychain {
    fn get(&self) -> Result<Option<[u8; KEY_LEN]>> {
        let entry = self.entry()?;
        match entry.get_secret() {
            Ok(secret) => Ok(Some(parse_key(&secret)?)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(Error::Keychain(error.to_string())),
        }
    }

    fn set(&self, key: &[u8; KEY_LEN]) -> Result<()> {
        let entry = self.entry()?;
        entry
            .set_secret(key)
            .map_err(|error| Error::Keychain(error.to_string()))
    }
}

fn parse_key(secret: &[u8]) -> Result<[u8; KEY_LEN]> {
    secret
        .try_into()
        .map_err(|_| Error::Keychain(String::from("keychain key has the wrong length")))
}

/// An in-memory keychain for tests. Each instance is isolated, so parallel
/// tests never share state and CI never touches a real keychain.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct MockKeychain {
    state: std::sync::Mutex<MockState>,
}

#[cfg(test)]
#[derive(Default)]
struct MockState {
    key: Option<[u8; KEY_LEN]>,
    unavailable: bool,
}

#[cfg(test)]
impl MockKeychain {
    /// Create an empty, available mock keychain.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Toggle simulated platform unavailability.
    pub(crate) fn set_unavailable(&self, unavailable: bool) {
        self.lock().unavailable = unavailable;
    }

    /// The currently stored key, for assertions.
    pub(crate) fn stored(&self) -> Option<[u8; KEY_LEN]> {
        self.lock().key
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, MockState> {
        self.state.lock().expect("mock keychain lock")
    }
}

#[cfg(test)]
impl Keychain for MockKeychain {
    fn get(&self) -> Result<Option<[u8; KEY_LEN]>> {
        let state = self.lock();
        if state.unavailable {
            return Err(Error::Keychain(String::from("mock keychain unavailable")));
        }
        Ok(state.key)
    }

    fn set(&self, key: &[u8; KEY_LEN]) -> Result<()> {
        let mut state = self.lock();
        if state.unavailable {
            return Err(Error::Keychain(String::from("mock keychain unavailable")));
        }
        state.key = Some(*key);
        Ok(())
    }
}
