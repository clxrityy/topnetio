//! Secret resolution for topnetio.
//!
//! Config files only ever hold *references* to secrets (for example
//! `op://vault/item/field`). This crate turns references into values at apply
//! time, through a resolver trait with a 1Password (`op` CLI) implementation
//! and an in-memory fake for tests.
