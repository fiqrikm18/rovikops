//! Local, project-scoped inventory for Rovik.
//!
//! The store owns projects, saved SSH connection metadata, and the active
//! project selection, and persists them as JSON on the local machine. It never
//! stores passwords, passphrases, or private key material: connection records
//! keep only the target, display name, authentication mode, and optional paths
//! to key and certificate files.

mod error;
mod inventory;
mod store;

pub use error::{Error, Result};
pub use inventory::{
    AuthMode, Connection, ConnectionAuth, ConnectionDraft, DEFAULT_PROJECT_NAME, Inventory, Project,
};
pub use store::Store;
