//! The built-in `cloudflare-tunnel` ingress provider.
//!
//! `cloudflared` runs in the host stack and dials out to Cloudflare, so the
//! host opens no inbound ports. One tunnel serves every project on a host. The
//! routing rules, DNS records and redirects are written to `_tunnel/`, which
//! stays on the machine running topnet; apply sends it to the Cloudflare API
//! with the token from [`CloudflareTunnelSettings::api_token`].

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::{Check, HostService, IngressContext, IngressProvider};
use crate::compile::{File, compose_str, tunnel};
use crate::model::{Ingress, Settings};
use crate::secret_ref::SecretRef;
use crate::yaml::Node;

/// The cloudflared image the host stack runs.
pub const IMAGE: &str = "docker.io/cloudflare/cloudflared:2026.12.0";

/// Directory of the tunnel artifacts, relative to the host's output. These
/// stay local; they are sent to the Cloudflare API, never to the host.
pub const TUNNEL_DIR: &str = "_tunnel";

/// Cloudflare Tunnel. Settings: `account_id` and `api_token`.
#[derive(Debug, Clone, Copy, Default)]
pub struct CloudflareTunnel;

/// The checked settings of a `cloudflare-tunnel` ingress.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CloudflareTunnelSettings {
    /// The 32-character hex Cloudflare account ID.
    pub account_id: String,
    /// Reference to a Cloudflare API token with Tunnel and DNS edit rights.
    pub api_token: SecretRef,
}

impl CloudflareTunnelSettings {
    /// Reads the settings of a validated `cloudflare-tunnel` ingress. `None`
    /// if the ingress uses another provider.
    pub fn from_ingress(ingress: &Ingress) -> Option<Self> {
        if ingress.provider != CloudflareTunnel.name() {
            return None;
        }
        let raw: RawSettings = toml::Value::Table(ingress.settings.clone())
            .try_into()
            .ok()?;
        Some(Self {
            account_id: raw.account_id,
            api_token: ingress.secrets.get("api_token")?.clone(),
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSettings {
    account_id: String,
    api_token: String,
}

impl IngressProvider for CloudflareTunnel {
    fn name(&self) -> &str {
        "cloudflare-tunnel"
    }

    fn check_settings(&self, settings: &Settings, check: &mut Check<'_>) {
        let Some(raw) = check.parse::<RawSettings>(settings) else {
            return;
        };
        if !(raw.account_id.len() == 32 && raw.account_id.chars().all(|c| c.is_ascii_hexdigit())) {
            check.error(
                "account_id",
                "must be the 32-character hex Cloudflare account ID",
            );
        }
        check.secret("api_token", &raw.api_token);
    }

    fn host_services(&self, _ctx: &IngressContext<'_>) -> Vec<HostService> {
        let node = Node::map()
            .with("image", compose_str(IMAGE))
            .with(
                "command",
                Node::Seq(
                    ["tunnel", "--no-autoupdate", "run"]
                        .into_iter()
                        .map(compose_str)
                        .collect(),
                ),
            )
            .with(
                "env_file",
                Node::Seq(vec![
                    Node::map()
                        .with("path", compose_str("secrets/cloudflared.env"))
                        .with("format", compose_str("raw")),
                ]),
            )
            .with("networks", Node::Seq(vec![compose_str("edge")]))
            .with("read_only", Node::Bool(true));
        vec![HostService::new("cloudflared", node)]
    }

    fn files(&self, ctx: &IngressContext<'_>) -> Vec<(PathBuf, File)> {
        let tunnel_dir = Path::new(TUNNEL_DIR);
        vec![
            (
                Path::new(crate::compile::HOST_DIR)
                    .join("secrets")
                    .join("cloudflared.env"),
                File::secret("TUNNEL_TOKEN=<from Cloudflare at apply>\n".to_owned()),
            ),
            (
                tunnel_dir.join("ingress.json"),
                File::public(tunnel::ingress(ctx.projects)),
            ),
            (
                tunnel_dir.join("dns.json"),
                File::public(tunnel::dns(&ctx.host.name, ctx.projects)),
            ),
            (
                tunnel_dir.join("redirects.json"),
                File::public(tunnel::redirects(ctx.projects)),
            ),
        ]
    }
}
