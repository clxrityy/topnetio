//! The validated, resolved estate.
//!
//! An [`Estate`] only exists when validation found no errors. Names are checked,
//! references resolve, routes point at real ports, env interpolation has been
//! applied, and secret references are parsed. Maps are ordered, so everything
//! built from an estate is deterministic.

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::secret_ref::SecretRef;

/// Provider settings: the keys of a `[secrets]` or `[ingress.*]` table other
/// than the ones topnet itself reads.
pub type Settings = toml::Table;

/// Everything topnetio manages: hosts, ingress and projects.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Estate {
    /// The estate root file this was loaded from.
    pub root: PathBuf,
    /// The secrets manager, if one is configured.
    pub secrets: Option<SecretsConfig>,
    /// Hosts keyed by name.
    pub hosts: BTreeMap<String, Host>,
    /// Ingress keyed by name.
    pub ingress: BTreeMap<String, Ingress>,
    /// Projects keyed by name.
    pub projects: BTreeMap<String, Project>,
}

impl Estate {
    /// The number of services across all projects.
    pub fn service_count(&self) -> usize {
        self.projects.values().map(|p| p.services.len()).sum()
    }

    /// The number of routes across all services.
    pub fn route_count(&self) -> usize {
        self.projects
            .values()
            .flat_map(|p| p.services.values())
            .map(|s| s.routes.len())
            .sum()
    }

    /// The ingress serving `host`, if it has one.
    pub fn ingress_for_host(&self, host: &str) -> Option<&Ingress> {
        self.ingress.values().find(|i| i.host == host)
    }
}

/// A machine reached over SSH.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Host {
    /// Host name.
    pub name: String,
    /// SSH destination.
    pub ssh: String,
    /// Absolute directory on the host for topnetio's files.
    pub root: String,
}

/// The configured secrets manager.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SecretsConfig {
    /// The registered provider name, such as `1password`.
    pub provider: String,
    /// The provider's settings, already checked by the provider.
    pub settings: Settings,
}

/// A public entry point for one host.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Ingress {
    /// Ingress name.
    pub name: String,
    /// The registered provider name, such as `cloudflare-tunnel`.
    pub provider: String,
    /// The host it serves.
    pub host: String,
    /// The provider's settings, already checked by the provider.
    pub settings: Settings,
    /// Secret references among the settings, keyed by setting name. Apply
    /// resolves these before calling the provider.
    pub secrets: BTreeMap<String, SecretRef>,
}

/// A deployable group of services on one host.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Project {
    /// Project name.
    pub name: String,
    /// The project file it was loaded from.
    pub file: PathBuf,
    /// The host it runs on.
    pub host: String,
    /// Services keyed by name.
    pub services: BTreeMap<String, Service>,
}

/// One container.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Service {
    /// Service name.
    pub name: String,
    /// Where the image comes from.
    pub source: Source,
    /// Command override, if any.
    pub command: Option<Vec<String>>,
    /// Ports keyed by name.
    pub ports: BTreeMap<String, Port>,
    /// Public routes. Empty for a private service.
    pub routes: Vec<Route>,
    /// Private ports of other services this service may reach.
    pub connects: Vec<Connect>,
    /// Environment variables with interpolation applied.
    pub env: BTreeMap<String, String>,
    /// Environment variables resolved from the secrets manager at apply time.
    pub secrets: BTreeMap<String, SecretRef>,
    /// Volume name to absolute mount path.
    pub volumes: BTreeMap<String, String>,
    /// HTTP health check, if any.
    pub health: Option<Health>,
    /// Whether a private service may reach the internet.
    pub egress: bool,
    /// Linux capabilities added back after dropping all, sorted.
    pub capabilities: Vec<String>,
}

impl Service {
    /// Whether any route sends traffic to this service (redirects do not).
    pub fn is_public(&self) -> bool {
        self.routes
            .iter()
            .any(|r| matches!(r.target, RouteTarget::Port { .. }))
    }
}

/// The hostname a service is reached by, on every network it joins:
/// `<project>--<service>`. Validation forbids `--` inside names, so it is
/// unique across the estate, unlike the bare service name.
pub fn service_alias(project: &str, service: &str) -> String {
    format!("{project}--{service}")
}

/// Where a service's image comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Source {
    /// A fully qualified registry image.
    Image(String),
    /// Built from a git repository.
    Git {
        /// `https://` repository URL.
        url: String,
        /// Commit SHA, tag or branch.
        reference: String,
        /// Subdirectory used as the build context.
        context: Option<String>,
        /// Dockerfile relative to the context.
        dockerfile: Option<String>,
    },
    /// Built from a local directory.
    Path {
        /// The build context, resolved relative to the project file.
        path: PathBuf,
        /// Dockerfile relative to the context.
        dockerfile: Option<String>,
    },
}

/// A port a service listens on.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Port {
    /// Container port number.
    pub number: u16,
    /// Protocol scheme, such as `http` or `nats`.
    pub scheme: String,
}

impl Port {
    /// Whether this port speaks HTTP or HTTPS, and so can be routed publicly.
    pub fn is_http(&self) -> bool {
        matches!(self.scheme.as_str(), "http" | "https")
    }
}

/// A public hostname (and optional path prefix) served by a service.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Route {
    /// Public hostname.
    pub hostname: String,
    /// Path prefix. `None` matches every path.
    pub path: Option<String>,
    /// Where matching traffic goes.
    pub target: RouteTarget,
}

/// Where a route sends traffic.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RouteTarget {
    /// One of the service's `http` or `https` ports.
    Port {
        /// Port name.
        name: String,
        /// Port number.
        number: u16,
        /// `http` or `https`.
        scheme: String,
    },
    /// A redirect to this `https://` URL.
    Redirect(String),
}

/// Permission for a service to reach another service's port.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub struct Connect {
    /// The target service.
    pub service: String,
    /// The target port name.
    pub port: String,
}

/// An HTTP health check.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Health {
    /// Request path.
    pub path: String,
    /// Port name.
    pub port: String,
    /// Port number.
    pub number: u16,
}
