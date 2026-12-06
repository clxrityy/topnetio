//! Core model for topnetio: the estate schema, validation, and the compiler
//! that turns a topology into concrete artifacts.
//!
//! This crate is pure: it performs no IO and holds no secret values. Parsing,
//! validation, interpolation, compilation and the change types in [`apply`]
//! live here so they can be tested without a host, a network or a secrets
//! manager.
//!
//! Start with [`load()`], which reads an estate through a [`Files`]
//! implementation and returns the validated [`Estate`] plus every
//! [`Diagnostic`]. The config format is documented in [`raw`]. [`compile()`]
//! turns an estate into the files each host runs.
//!
//! Secrets managers and ingress kinds are pluggable: implement a trait from
//! [`provider`], add it to a [`Registry`], and use [`load_with()`] and
//! [`compile_with()`]. The contracts for the parts that touch the world
//! (resolving secrets, reaching hosts, calling provider APIs) are in
//! [`apply`]; `topnet-secrets` and `topnet-providers` implement them.

pub mod apply;
pub mod compile;
pub mod diag;
pub mod interpolate;
pub mod load;
pub mod model;
pub mod provider;
pub mod raw;
pub mod secret_ref;
mod validate;
pub mod yaml;

pub use compile::{Rendered, compile, compile_with};
pub use diag::{Diagnostic, Severity};
pub use load::{Files, Loaded, MemFiles, load, load_with};
pub use model::Estate;
pub use provider::Registry;
pub use secret_ref::SecretRef;

/// The estate config schema version this build understands.
///
/// Every `topnet.toml` declares `version = N`; anything other than this value
/// is rejected.
pub const SCHEMA_VERSION: u32 = 1;
