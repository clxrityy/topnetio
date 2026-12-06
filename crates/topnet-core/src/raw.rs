//! The config schema exactly as written in TOML.
//!
//! These types are the reference for `topnet.toml` (the estate root) and the
//! project files it includes. Unknown keys are rejected, so a typo is an error
//! rather than a silently ignored setting; in `[secrets]` and `[ingress.*]`
//! the provider rejects keys it doesn't know. Values are checked later by
//! validation, which turns them into the resolved [`crate::model`] types.
//!
//! # Estate root (`topnet.toml`)
//!
//! ```toml
//! version = 1
//! include = ["projects/*.toml"]
//!
//! [hosts.vps1]
//! ssh = "deploy@vps1"
//!
//! [secrets]
//! provider = "1password"
//!
//! [ingress.public]
//! provider = "cloudflare-tunnel"
//! host = "vps1"
//! account_id = "0123456789abcdef0123456789abcdef"
//! api_token = "op://infra/cloudflare/api-token"
//! ```
//!
//! # Project file
//!
//! ```toml
//! project = "demo"
//! host = "vps1"
//!
//! [services.web]
//! image = "docker.io/library/nginx:1.27"
//! ports = { http = { port = 8080, scheme = "http" } }
//! routes = [{ hostname = "demo.example.com" }]
//! connects = ["cache.redis"]
//! env = { CACHE_URL = "${cache.redis.url}" }
//!
//! [services.cache]
//! image = "docker.io/library/redis:7-alpine"
//! ports = { redis = { port = 6379, scheme = "redis" } }
//! ```

use std::collections::BTreeMap;

use serde::Deserialize;

/// The estate root: hosts, ingress, secrets, and which project files to load.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawEstate {
    /// Schema version. Must be `1`.
    pub version: u32,
    /// Project files to load, relative to this file. Each entry is a path, or a
    /// path whose file name contains `*` (for example `projects/*.toml`).
    #[serde(default)]
    pub include: Vec<String>,
    /// Machines that run projects, keyed by host name.
    #[serde(default)]
    pub hosts: BTreeMap<String, RawHost>,
    /// Where secret references are resolved. Required when any secret is used.
    pub secrets: Option<RawSecrets>,
    /// Public entry points, keyed by name. At most one per host.
    #[serde(default)]
    pub ingress: BTreeMap<String, RawIngress>,
}

/// `[hosts.<name>]`: a machine reached over SSH.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawHost {
    /// SSH destination, resolved through `~/.ssh/config` (for example `deploy@vps1`).
    pub ssh: String,
    /// Directory on the host that holds topnetio's files. Defaults to `/opt/topnetio`.
    pub root: Option<String>,
}

/// `[secrets]`: the secrets manager that resolves references.
///
/// `provider` names a registered [`SecretsProvider`](crate::provider::SecretsProvider).
/// Every other key is that provider's setting, checked by the provider. The
/// built-in `1password` provider takes no settings.
#[derive(Debug, Clone, Deserialize)]
pub struct RawSecrets {
    /// The secrets manager to use, such as `1password`.
    pub provider: String,
    /// The provider's own settings.
    #[serde(flatten)]
    pub settings: toml::Table,
}

/// `[ingress.<name>]`: how a host is reached from the public internet.
///
/// `provider` names a registered [`IngressProvider`](crate::provider::IngressProvider)
/// and `host` the host it serves. Every other key is that provider's setting.
/// The built-in `cloudflare-tunnel` provider takes:
///
/// - `account_id`: the 32-character hex Cloudflare account ID.
/// - `api_token`: a secret reference to a Cloudflare API token with Tunnel
///   and DNS edit rights.
#[derive(Debug, Clone, Deserialize)]
pub struct RawIngress {
    /// The ingress provider, such as `cloudflare-tunnel`.
    pub provider: String,
    /// The host this ingress serves.
    pub host: String,
    /// The provider's own settings.
    #[serde(flatten)]
    pub settings: toml::Table,
}

/// A project file: one deployable group of services on one host.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawProject {
    /// Project name, unique across the estate.
    pub project: String,
    /// The host that runs this project.
    pub host: String,
    /// Services keyed by name.
    #[serde(default)]
    pub services: BTreeMap<String, RawService>,
}

/// `[services.<name>]`: one container.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawService {
    /// A fully qualified registry image, such as `docker.io/library/nats:2.10-alpine`.
    /// Set this or `build`.
    pub image: Option<String>,
    /// Build the image from source. Set this or `image`.
    pub build: Option<RawBuild>,
    /// Overrides the image's default command.
    pub command: Option<Vec<String>>,
    /// Ports the service listens on, keyed by name.
    #[serde(default)]
    pub ports: BTreeMap<String, RawPort>,
    /// Public routes to this service. A service without routes is private.
    #[serde(default)]
    pub routes: Vec<RawRoute>,
    /// Private ports of other services in this project that this service may
    /// reach, written `service.port` (for example `nats.client`).
    #[serde(default)]
    pub connects: Vec<String>,
    /// Plain environment variables. Values may use `${service.port.url}`,
    /// `${service.port.host}` or `${service.port.port}`; write `$$` for a literal `$`.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Environment variables read from the secrets manager, as references
    /// such as `op://vault/item/field`.
    #[serde(default)]
    pub secrets: BTreeMap<String, String>,
    /// Persistent volumes, keyed by name, mapped to an absolute mount path.
    #[serde(default)]
    pub volumes: BTreeMap<String, String>,
    /// An HTTP health check.
    pub health: Option<RawHealth>,
    /// Lets a private service reach the internet. Off by default: a service
    /// without routes can only reach the services it `connects` to. Routed
    /// services always have internet access through the tunnel's network.
    #[serde(default)]
    pub egress: bool,
    /// Linux capabilities to add back, such as `CHOWN` or `SETUID`. Every
    /// container starts with all capabilities dropped; list only what the image
    /// needs (many official images need `CHOWN`, `SETUID` and `SETGID` to switch
    /// to an unprivileged user).
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// `build = { ... }`: where the image source comes from.
///
/// Set `git` (with `ref`) for a repository, or `path` for a directory next to
/// the project file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawBuild {
    /// An `https://` git repository URL.
    pub git: Option<String>,
    /// The commit SHA (recommended), tag or branch to build. Required with `git`.
    #[serde(rename = "ref")]
    pub reference: Option<String>,
    /// A subdirectory of the repository to use as the build context.
    pub context: Option<String>,
    /// A local directory, relative to the project file, to use as the build context.
    pub path: Option<String>,
    /// The Dockerfile, relative to the build context. Defaults to `Dockerfile`.
    pub dockerfile: Option<String>,
}

/// `ports.<name> = { ... }`: a port the service listens on.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawPort {
    /// The container port.
    pub port: u16,
    /// The protocol, such as `http`, `https`, `nats` or `redis`. Defaults to `tcp`.
    /// Only `http` and `https` ports can be routed publicly.
    pub scheme: Option<String>,
}

/// `routes = [{ ... }]`: a public hostname (and optional path) served by this service.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawRoute {
    /// The public hostname, such as `docs.topnetio.com`.
    pub hostname: String,
    /// A path prefix, such as `/ws`. Omit to match every path.
    pub path: Option<String>,
    /// The port to send traffic to. May be omitted when the service has exactly
    /// one `http` or `https` port.
    pub port: Option<String>,
    /// Redirect to this `https://` URL instead of serving the service.
    pub redirect: Option<String>,
}

/// `health = { ... }`: an HTTP health check.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RawHealth {
    /// The path to request, such as `/health`.
    pub path: String,
    /// The `http` or `https` port to check.
    pub port: String,
}
