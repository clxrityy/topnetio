//! Providers that observe and change real infrastructure: implementations of
//! the [`topnet_core::apply`] traits.
//!
//! | Feature | Provides |
//! | --- | --- |
//! | `local` (default) | [`local::LocalTransport`]: runs commands and writes files on this machine |
//! | `fake` | [`fake::FakeTransport`] and [`fake::FakeIngressApplier`], for tests |
//!
//! The SSH transport and the Cloudflare Tunnel applier arrive with `topnet
//! apply`, behind `ssh` and `cloudflare` features. To support another kind of
//! host or ingress, implement [`Transport`](topnet_core::apply::Transport) or
//! [`IngressApplier`](topnet_core::apply::IngressApplier).

#[cfg(feature = "fake")]
pub mod fake;
#[cfg(feature = "local")]
pub mod local;
