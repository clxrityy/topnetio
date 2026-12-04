//! Core model for topnetio: the estate schema, validation, and the compiler
//! that turns a topology into concrete artifacts.
//!
//! This crate is pure: it performs no IO and holds no secret values. Parsing,
//! validation, interpolation, compilation and plan/diff types live here so they
//! can be tested without a host, a network or a secrets manager.

/// The estate config schema version this build understands.
///
/// Every `topnet.toml` declares `version = N`; anything other than this value
/// is rejected.
pub const SCHEMA_VERSION: u32 = 1;
