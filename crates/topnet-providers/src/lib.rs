//! Providers that observe and change real infrastructure.
//!
//! - **Transport**: runs commands and moves files on a host, over the system
//!   `ssh` client or locally.
//! - **HostDocker**: applies compiled Docker Compose stacks to a host.
//! - **CloudflareTunnel**: reconciles tunnel ingress rules and DNS records.
