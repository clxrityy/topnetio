//! The compiler: turns a validated [`Estate`] into the files each host needs.
//!
//! Output is pure data, so the CLI decides where it goes: `topnet render`
//! writes it to disk for inspection, and `apply` uploads it. Paths are relative
//! to the host's directory and mirror the host's root (`/opt/topnetio` by
//! default). With the built-in `cloudflare-tunnel` ingress:
//!
//! ```text
//! _host/compose.yaml              cloudflared, and the shared `topnet-edge` network
//! _host/secrets/cloudflared.env   the tunnel token (a placeholder until apply)
//! <project>/compose.yaml          one compose project per project
//! <project>/secrets/<svc>.env     a service's secrets (placeholders until apply)
//! _tunnel/ingress.json            tunnel routing rules, sent to Cloudflare
//! _tunnel/dns.json                hostnames that need a DNS record
//! _tunnel/redirects.json          redirect routes, served by Cloudflare
//! ```
//!
//! `_host/compose.yaml` is written for every host with an ingress; the other
//! `_host` and `_tunnel` files come from the ingress provider
//! ([`IngressProvider::files`]). Project names start with a letter, so they
//! never clash with `_`-prefixed directories.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::model::{Estate, Project};
use crate::provider::{IngressContext, IngressProvider, Registry};
use crate::yaml::Node;

mod compose;
pub(crate) mod tunnel;

/// The Docker network shared by the ingress containers and every routed
/// service on a host.
pub const EDGE_NETWORK: &str = "topnet-edge";

/// The compose project name of the host stack.
pub const HOST_STACK: &str = "topnet-host";

/// Directory of the host stack, relative to the host root.
pub const HOST_DIR: &str = "_host";

/// Container label marking everything topnet manages.
pub const LABEL_MANAGED: &str = "io.topnet.managed";
/// Container label naming the project.
pub const LABEL_PROJECT: &str = "io.topnet.project";
/// Container label naming the service.
pub const LABEL_SERVICE: &str = "io.topnet.service";

/// A compose string value, with `$` escaped as `$$` so compose keeps it
/// literally. Use it for every string in a compose file.
pub fn compose_str(s: &str) -> Node {
    Node::Str(s.replace('$', "$$"))
}

/// Every host's generated files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    /// Output keyed by host name.
    pub hosts: BTreeMap<String, HostOutput>,
}

/// The generated files for one host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostOutput {
    /// Files keyed by path relative to the host's directory.
    pub files: BTreeMap<PathBuf, File>,
}

/// One generated file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    /// The file contents.
    pub contents: String,
    /// Unix permissions: `0o600` for secrets, `0o644` otherwise.
    pub mode: u32,
}

impl File {
    /// A file readable by everyone (`0o644`).
    pub fn public(contents: String) -> Self {
        Self {
            contents,
            mode: 0o644,
        }
    }

    /// A file only its owner can read (`0o600`), for secrets or their placeholders.
    pub fn secret(contents: String) -> Self {
        Self {
            contents,
            mode: 0o600,
        }
    }

    /// Whether the file holds secrets (or placeholders for them).
    pub fn is_secret(&self) -> bool {
        self.mode & 0o077 == 0
    }
}

impl HostOutput {
    fn add(&mut self, path: impl Into<PathBuf>, file: File) {
        self.files.insert(path.into(), file);
    }
}

/// Compiles every host in the estate with the built-in providers.
///
/// # Panics
///
/// If the estate names a provider that is not built in, which can only happen
/// for an estate loaded with [`crate::load_with`]; compile those with
/// [`compile_with`].
pub fn compile(estate: &Estate) -> Rendered {
    compile_with(estate, &Registry::builtin())
}

/// Compiles every host in the estate, using the providers in `registry`.
///
/// # Panics
///
/// If the estate names an ingress provider that `registry` doesn't have (pass
/// the registry the estate was loaded with), or a provider returns a file path
/// that is absolute or contains `..`.
pub fn compile_with(estate: &Estate, registry: &Registry) -> Rendered {
    let base = estate.root.parent().unwrap_or(Path::new(""));
    let mut hosts: BTreeMap<String, HostOutput> = estate
        .hosts
        .keys()
        .map(|name| (name.clone(), HostOutput::default()))
        .collect();

    for (name, out) in &mut hosts {
        let projects: Vec<&Project> = estate
            .projects
            .values()
            .filter(|p| &p.host == name)
            .collect();

        for project in &projects {
            let source = project.file.strip_prefix(base).unwrap_or(&project.file);
            let dir = PathBuf::from(&project.name);
            out.add(
                dir.join("compose.yaml"),
                File::public(compose::project(project, source)),
            );
            for (service, env) in compose::secret_env_files(project) {
                out.add(
                    dir.join("secrets").join(format!("{service}.env")),
                    File::secret(env),
                );
            }
        }

        if let Some(ingress) = estate.ingress_for_host(name) {
            let provider: &dyn IngressProvider =
                registry.ingress(&ingress.provider).unwrap_or_else(|| {
                    panic!(
                        "ingress provider `{}` is not in the registry; compile with the registry the estate was loaded with",
                        ingress.provider
                    )
                });
            let ctx = IngressContext {
                host: &estate.hosts[name],
                ingress,
                projects: &projects,
            };
            out.add(
                Path::new(HOST_DIR).join("compose.yaml"),
                File::public(compose::host_stack(provider.host_services(&ctx))),
            );
            for (path, file) in provider.files(&ctx) {
                assert!(
                    path.components().all(|c| matches!(c, Component::Normal(_))),
                    "ingress provider `{}` returned the unsafe path {}",
                    ingress.provider,
                    path.display()
                );
                out.add(path, file);
            }
        }
    }

    Rendered { hosts }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{File, Rendered, compile};
    use crate::load::{MemFiles, load};

    pub(super) const ESTATE: &str = r#"
version = 1
include = ["projects/*.toml"]

[hosts.vps1]
ssh = "deploy@vps1"

[hosts.spare]
ssh = "deploy@spare"

[secrets]
provider = "1password"

[ingress.public]
provider = "cloudflare-tunnel"
host = "vps1"
account_id = "0123456789abcdef0123456789abcdef"
api_token = "op://vault/cloudflare/token"
"#;

    /// Compiles `projects` (file name, contents) under [`ESTATE`].
    pub(super) fn render(projects: &[(&str, &str)]) -> Rendered {
        let mut files = MemFiles::new().with("estate/topnet.toml", ESTATE);
        for (name, text) in projects {
            files = files.with(format!("estate/projects/{name}"), *text);
        }
        let loaded = load(Path::new("estate/topnet.toml"), &files);
        let estate = loaded.estate.unwrap_or_else(|| {
            let diags: Vec<String> = loaded.diagnostics.iter().map(ToString::to_string).collect();
            panic!("invalid test estate:\n{}", diags.join("\n"))
        });
        compile(&estate)
    }

    /// The contents of one rendered file on `vps1`.
    pub(super) fn file<'a>(rendered: &'a Rendered, path: &str) -> &'a str {
        let host = &rendered.hosts["vps1"];
        match host.files.get(Path::new(path)) {
            Some(file) => &file.contents,
            None => panic!(
                "no file {path}; rendered: {:?}",
                host.files.keys().collect::<Vec<_>>()
            ),
        }
    }

    const PRIVATE_ONLY: &str = r#"
project = "quiet"
host = "spare"

[services.worker]
image = "docker.io/library/busybox:1.37"
secrets = { API_TOKEN = "op://vault/quiet/token" }
"#;

    #[test]
    fn lays_out_files_per_host() {
        let rendered = render(&[
            ("quiet.toml", PRIVATE_ONLY),
            (
                "site.toml",
                r#"
project = "site"
host = "vps1"

[services.web]
image = "docker.io/library/nginx:1.27"
ports = { http = { port = 8080, scheme = "http" } }
routes = [{ hostname = "example.com" }]
"#,
            ),
        ]);

        let paths = |host: &str| -> Vec<String> {
            rendered.hosts[host]
                .files
                .keys()
                .map(|p| p.display().to_string())
                .collect()
        };
        assert_eq!(
            paths("vps1"),
            [
                "_host/compose.yaml",
                "_host/secrets/cloudflared.env",
                "_tunnel/dns.json",
                "_tunnel/ingress.json",
                "_tunnel/redirects.json",
                "site/compose.yaml",
            ]
        );
        // No ingress on `spare`: no host stack and no tunnel files.
        assert_eq!(
            paths("spare"),
            ["quiet/compose.yaml", "quiet/secrets/worker.env"]
        );

        let host = &rendered.hosts["spare"];
        let env = &host.files[Path::new("quiet/secrets/worker.env")];
        assert!(env.is_secret());
        assert_eq!(env.contents, "API_TOKEN=<op://vault/quiet/token>\n");
        assert!(!host.files[Path::new("quiet/compose.yaml")].is_secret());
    }

    #[test]
    fn a_registered_ingress_provider_supplies_the_host_files() {
        use crate::compile::compose_str;
        use crate::model::Settings;
        use crate::provider::{Check, HostService, IngressContext, IngressProvider, Registry};

        struct Caddy;
        impl IngressProvider for Caddy {
            fn name(&self) -> &str {
                "caddy"
            }
            fn check_settings(&self, settings: &Settings, check: &mut Check<'_>) {
                check.no_settings("caddy", settings);
            }
            fn host_services(&self, _ctx: &IngressContext<'_>) -> Vec<HostService> {
                let node = crate::yaml::Node::map()
                    .with("image", compose_str("docker.io/library/caddy:2"))
                    .with(
                        "networks",
                        crate::yaml::Node::Seq(vec![compose_str("edge")]),
                    );
                vec![HostService::new("caddy", node)]
            }
            fn files(&self, ctx: &IngressContext<'_>) -> Vec<(PathBuf, File)> {
                let sites: Vec<String> = ctx.projects.iter().map(|p| p.name.clone()).collect();
                vec![(
                    PathBuf::from("_host/Caddyfile"),
                    File::public(format!("# {}\n", sites.join(" "))),
                )]
            }
        }

        let estate_toml = ESTATE.replace(
            "provider = \"cloudflare-tunnel\"\nhost = \"vps1\"\naccount_id = \"0123456789abcdef0123456789abcdef\"\napi_token = \"op://vault/cloudflare/token\"",
            "provider = \"caddy\"\nhost = \"vps1\"",
        );
        let files = MemFiles::new()
            .with("estate/topnet.toml", estate_toml)
            .with(
                "estate/projects/site.toml",
                r#"
project = "site"
host = "vps1"

[services.web]
image = "docker.io/library/nginx:1.27"
ports = { http = { port = 8080, scheme = "http" } }
routes = [{ hostname = "example.com" }]
"#,
            );
        let registry = Registry::builtin().with_ingress(Caddy);
        let loaded = crate::load::load_with(Path::new("estate/topnet.toml"), &files, &registry);
        let estate = loaded.estate.expect("valid");
        let rendered = super::compile_with(&estate, &registry);

        let host = &rendered.hosts["vps1"];
        let paths: Vec<String> = host.files.keys().map(|p| p.display().to_string()).collect();
        assert_eq!(
            paths,
            ["_host/Caddyfile", "_host/compose.yaml", "site/compose.yaml"]
        );
        assert_eq!(file(&rendered, "_host/Caddyfile"), "# site\n");
        let stack = file(&rendered, "_host/compose.yaml");
        assert!(stack.contains("caddy:\n"), "{stack}");
        assert!(stack.contains("\"no-new-privileges:true\""), "{stack}");
        assert!(stack.contains("io.topnet.service: \"caddy\""), "{stack}");
        assert!(!stack.contains("cloudflared"), "{stack}");
    }
}
