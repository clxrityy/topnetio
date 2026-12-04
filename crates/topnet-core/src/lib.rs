//! Core model for topnetio: the estate schema, validation, and the compiler
//! that turns a topology into concrete artifacts.
//!
//! This crate is pure: it performs no IO and holds no secret values. Parsing,
//! validation, interpolation, compilation and plan/diff types live here so they
//! can be tested without a host, a network or a secrets manager.
//!
//! Start with [`load()`], which reads an estate through a [`Files`]
//! implementation and returns the validated [`Estate`] plus every
//! [`Diagnostic`]. The config format is documented in [`raw`].

pub mod diag;
pub mod interpolate;
pub mod load;
pub mod model;
pub mod raw;
pub mod secret_ref;
mod validate;

pub use diag::{Diagnostic, Severity};
pub use load::{Files, Loaded, MemFiles, load};
pub use model::Estate;
pub use secret_ref::SecretRef;

/// The estate config schema version this build understands.
///
/// Every `topnet.toml` declares `version = N`; anything other than this value
/// is rejected.
pub const SCHEMA_VERSION: u32 = 1;
