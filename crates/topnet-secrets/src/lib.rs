//! Secret resolvers for topnet: implementations of
//! [`topnet_core::apply::SecretResolver`].
//!
//! Config files only ever hold *references* to secrets (for example
//! `op://vault/item/field`). A resolver turns references into values at apply
//! time.
//!
//! | Feature | Resolver |
//! | --- | --- |
//! | `onepassword` (default) | [`onepassword::OpResolver`]: 1Password through the `op` CLI |
//! | `fake` | [`fake::FakeResolver`]: fixed values, for tests |
//!
//! To support another secrets manager, implement
//! [`SecretResolver`](topnet_core::apply::SecretResolver) for it, and
//! [`SecretsProvider`](topnet_core::provider::SecretsProvider) so estates can
//! name it.

#[cfg(feature = "fake")]
pub mod fake;
#[cfg(feature = "onepassword")]
pub mod onepassword;
