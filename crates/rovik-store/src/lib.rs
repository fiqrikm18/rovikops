//! Local, project-scoped inventory for Rovik.
//!
//! The store owns projects, saved SSH connection metadata, and the active
//! project selection, and persists them as an AES-256-GCM encrypted JSON
//! document on the local machine. The encryption key lives in the OS keychain
//! by default, with a master-password (Argon2id) fallback when the keychain is
//! unavailable. It never stores passwords, passphrases, or private key
//! material: connection records keep only the target, display name,
//! authentication mode, and optional paths to key and certificate files.

mod crypto;
mod envelope;
mod error;
mod inventory;
mod keychain;
mod store;

pub use error::{Error, Result};
pub use inventory::{
    AuthMode, Connection, ConnectionAuth, ConnectionDraft, DEFAULT_PROJECT_NAME, Inventory, Project,
};
pub use store::{OpenOutcome, Store, Unlocked, UnlockedStore};
