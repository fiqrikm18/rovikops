//! Core domain model and provider contracts shared by every omnissh client.
//!
//! This crate owns the vocabulary of the system: hosts, credentials,
//! clusters, and the interface a remote provider must implement. It knows
//! nothing about transports, storage, or user interfaces, so every client
//! and every protocol adapter can depend on it without cycles.
//!
//! Modules planned here, in the order the first features will need them:
//!
//! - `inventory`: hosts, clusters, containers, and database targets
//! - `provider`: the trait every protocol adapter implements

mod error;

pub use error::{Error, Result};
