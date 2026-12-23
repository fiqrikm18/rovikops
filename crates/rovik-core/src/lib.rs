//! Core domain model and provider contracts shared by every Rovik client
//! and integration crate.
//!
//! This crate owns the vocabulary of the system without knowing about
//! transports, protocols, storage, or user interfaces. Integration crates
//! such as `rovik-ssh` implement its contracts and wrap their protocol
//! failures in its error type.
//!
//! Modules:
//!
//! - `error`: transport-agnostic error type and result alias
//! - `provider`: metadata contract and capability list every integration
//!   exposes

mod error;
mod provider;

pub use error::{Error, Result};
pub use provider::{Capability, Provider};
