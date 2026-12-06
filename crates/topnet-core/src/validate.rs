//! Validation: turns raw config into a resolved [`Estate`], reporting every
//! problem it finds instead of stopping at the first.
//!
//! When a value is invalid a placeholder is kept so checks can continue. The
//! caller ([`crate::load()`]) discards the estate whenever any error was reported,
//! so a placeholder never escapes.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};

use crate::SCHEMA_VERSION;
use crate::diag::Diagnostic;
use crate::interpolate::{self, Field, Segment};
use crate::model::{
    Connect, Estate, Health, Host, Ingress, Port, Project, Route, RouteTarget, SecretsConfig,
    Service, Source, service_alias,
};
use crate::provider::{Check, Registry, SecretsProvider, check_secret_ref};
use crate::raw::{RawBuild, RawEstate, RawProject, RawSecrets, RawService};

const DEFAULT_HOST_ROOT: &str = "/opt/topnetio";

/// `_`-separated words that mark an env var as secret-looking.
const SECRET_WORDS: &[&str] = &[
    "SECRET",
    "SECRETS",
    "TOKEN",
    "PASSWORD",
    "PASSWD",
    "KEY",
    "APIKEY",
    "CREDENTIAL",
    "CREDENTIALS",
    "PRIVATE",
];

/// Linux capabilities a service may add back, without the `CAP_` prefix.
const CAPABILITIES: &[&str] = &[
    "AUDIT_CONTROL",
    "AUDIT_READ",
    "AUDIT_WRITE",
    "BLOCK_SUSPEND",
    "BPF",
    "CHECKPOINT_RESTORE",
    "CHOWN",
    "DAC_OVERRIDE",
    "DAC_READ_SEARCH",
    "FOWNER",
    "FSETID",
    "IPC_LOCK",
    "IPC_OWNER",
    "KILL",
    "LEASE",
    "LINUX_IMMUTABLE",
    "MAC_ADMIN",
    "MAC_OVERRIDE",
    "MKNOD",
    "NET_ADMIN",
    "NET_BIND_SERVICE",
    "NET_BROADCAST",
    "NET_RAW",
    "PERFMON",
    "SETFCAP",
    "SETGID",
    "SETPCAP",
    "SETUID",
    "SYSLOG",
    "SYS_ADMIN",
    "SYS_BOOT",
    "SYS_CHROOT",
    "SYS_MODULE",
    "SYS_NICE",
    "SYS_PACCT",
    "SYS_PTRACE",
    "SYS_RAWIO",
    "SYS_RESOURCE",
    "SYS_TIME",
    "SYS_TTY_CONFIG",
    "WAKE_ALARM",
];

/// Capabilities that let a container affect the host or other containers.
const DANGEROUS_CAPABILITIES: &[&str] = &["NET_ADMIN", "SYS_ADMIN", "SYS_MODULE", "SYS_PTRACE"];

/// The longest DNS label; `<project>--<service>` aliases must fit in one.
const MAX_ALIAS_LEN: usize = 63;

/// Validates a parsed estate and its projects, appending diagnostics.
///
/// Returns an estate even when errors were reported; [`crate::load()`] drops it
/// in that case.
pub(crate) fn validate(
    root: &Path,
    raw: RawEstate,
    projects: Vec<(PathBuf, RawProject)>,
    registry: &Registry,
    diags: &mut Vec<Diagnostic>,
) -> Option<Estate> {
    let mut v = Validator {
        diags,
        registry,
        secrets: None,
    };

    if raw.version != SCHEMA_VERSION {
        v.error(
            root,
            "version",
            format!(
                "unsupported schema version {}; this topnet understands version {SCHEMA_VERSION}",
                raw.version
            ),
        );
    }
    if raw.include.is_empty() {
        v.warn(root, "include", "no project files are included");
    }

    let hosts = v.hosts(root, raw.hosts);
    let secrets_declared = raw.secrets.is_some();
    let secrets = raw.secrets.and_then(|s| v.secrets(root, s));
    let mut uses_secrets = false;
    let (ingress, ingress_hosts) = v.ingress(root, raw.ingress, &hosts, &mut uses_secrets);

    let mut out = BTreeMap::new();
    let mut project_files: BTreeMap<String, PathBuf> = BTreeMap::new();
    let mut routes_seen: HashMap<(String, String), String> = HashMap::new();
    for (file, project) in projects {
        if let Err(m) = check_name(&project.project) {
            v.error(&file, "project", m);
        }
        if let Some(previous) = project_files.get(&project.project) {
            v.error(
                &file,
                "project",
                format!(
                    "project `{}` is already defined in {}",
                    project.project,
                    previous.display()
                ),
            );
            continue;
        }
        project_files.insert(project.project.clone(), file.clone());
        if !hosts.contains_key(&project.host) {
            v.error(
                &file,
                "host",
                format!("unknown host `{}` ({})", project.host, known(hosts.keys())),
            );
        }
        let has_ingress = ingress_hosts.contains(&project.host);
        let project = v.project(
            file,
            project,
            has_ingress,
            &mut routes_seen,
            &mut uses_secrets,
        );
        out.insert(project.name.clone(), project);
    }

    if uses_secrets && !secrets_declared {
        let help = match registry.secrets_names().next() {
            Some(name) => format!("add `[secrets]` with `provider = \"{name}\"`"),
            None => "add `[secrets]` with a `provider`".to_owned(),
        };
        v.diags.push(
            Diagnostic::error(
                root,
                "secrets",
                "secret references are used, but no secrets provider is configured",
            )
            .with_help(help),
        );
    }

    Some(Estate {
        root: root.to_path_buf(),
        secrets,
        hosts,
        ingress,
        projects: out,
    })
}

struct Validator<'a> {
    diags: &'a mut Vec<Diagnostic>,
    registry: &'a Registry,
    /// The configured secrets provider, once `[secrets]` is checked.
    secrets: Option<&'a dyn SecretsProvider>,
}

/// A service after its own fields are checked, before cross-service checks.
struct Pending {
    service: Service,
    connects: Vec<String>,
    env: BTreeMap<String, String>,
}

impl Validator<'_> {
    fn error(&mut self, file: &Path, key: impl Into<String>, message: impl Into<String>) {
        self.diags.push(Diagnostic::error(file, key, message));
    }

    fn error_help(
        &mut self,
        file: &Path,
        key: impl Into<String>,
        message: impl Into<String>,
        help: impl Into<String>,
    ) {
        self.diags
            .push(Diagnostic::error(file, key, message).with_help(help));
    }

    fn warn(&mut self, file: &Path, key: impl Into<String>, message: impl Into<String>) {
        self.diags.push(Diagnostic::warning(file, key, message));
    }

    fn hosts(
        &mut self,
        root: &Path,
        raw: BTreeMap<String, crate::raw::RawHost>,
    ) -> BTreeMap<String, Host> {
        let mut hosts = BTreeMap::new();
        for (name, host) in raw {
            let key = format!("hosts.{name}");
            if let Err(m) = check_name(&name) {
                self.error(root, &key, m);
            }
            if host.ssh.trim().is_empty() || host.ssh.contains(char::is_whitespace) {
                self.error(
                    root,
                    format!("{key}.ssh"),
                    "must be an SSH destination such as `deploy@vps1`",
                );
            }
            let dir = host.root.unwrap_or_else(|| DEFAULT_HOST_ROOT.to_owned());
            if !dir.starts_with('/') {
                self.error(root, format!("{key}.root"), "must be an absolute path");
            }
            hosts.insert(
                name.clone(),
                Host {
                    name,
                    ssh: host.ssh,
                    root: dir,
                },
            );
        }
        hosts
    }

    /// Checks `[secrets]` and remembers its provider for checking references.
    fn secrets(&mut self, root: &Path, raw: RawSecrets) -> Option<SecretsConfig> {
        let registry = self.registry;
        let Some(provider) = registry.secrets(&raw.provider) else {
            let names: Vec<String> = registry.secrets_names().map(str::to_owned).collect();
            self.error(
                root,
                "secrets.provider",
                format!(
                    "unknown secrets provider `{}` ({})",
                    raw.provider,
                    known(names.iter())
                ),
            );
            return None;
        };
        let mut check = Check::new(root, "secrets", self.diags, None);
        provider.check_settings(&raw.settings, &mut check);
        self.secrets = Some(provider);
        Some(SecretsConfig {
            provider: raw.provider,
            settings: raw.settings,
        })
    }

    fn ingress(
        &mut self,
        root: &Path,
        raw: BTreeMap<String, crate::raw::RawIngress>,
        hosts: &BTreeMap<String, Host>,
        uses_secrets: &mut bool,
    ) -> (BTreeMap<String, Ingress>, BTreeSet<String>) {
        let mut ingress = BTreeMap::new();
        let mut by_host: BTreeMap<String, String> = BTreeMap::new();
        for (name, ing) in raw {
            let key = format!("ingress.{name}");
            if let Err(m) = check_name(&name) {
                self.error(root, &key, m);
            }
            if !hosts.contains_key(&ing.host) {
                self.error(
                    root,
                    format!("{key}.host"),
                    format!("unknown host `{}` ({})", ing.host, known(hosts.keys())),
                );
            } else if let Some(other) = by_host.get(&ing.host) {
                self.error(
                    root,
                    format!("{key}.host"),
                    format!(
                        "host `{}` already has ingress `{other}`; one ingress per host is supported",
                        ing.host
                    ),
                );
            } else {
                by_host.insert(ing.host.clone(), name.clone());
            }
            let Some(provider) = self.registry.ingress(&ing.provider) else {
                let names: Vec<String> = self.registry.ingress_names().map(str::to_owned).collect();
                self.error(
                    root,
                    format!("{key}.provider"),
                    format!(
                        "unknown ingress provider `{}` ({})",
                        ing.provider,
                        known(names.iter())
                    ),
                );
                continue;
            };
            let mut check = Check::new(root, &key, self.diags, self.secrets);
            provider.check_settings(&ing.settings, &mut check);
            let refs = check.into_refs();
            *uses_secrets |= !refs.is_empty();
            ingress.insert(
                name.clone(),
                Ingress {
                    name,
                    provider: ing.provider,
                    host: ing.host,
                    settings: ing.settings,
                    secrets: refs,
                },
            );
        }
        (ingress, by_host.into_keys().collect())
    }

    fn project(
        &mut self,
        file: PathBuf,
        raw: RawProject,
        has_ingress: bool,
        routes_seen: &mut HashMap<(String, String), String>,
        uses_secrets: &mut bool,
    ) -> Project {
        let mut pending = Vec::new();
        let mut reported_missing_ingress = false;
        for (name, service) in raw.services {
            if !service.routes.is_empty() && !has_ingress && !reported_missing_ingress {
                reported_missing_ingress = true;
                self.error_help(
                    &file,
                    format!("services.{name}.routes"),
                    format!(
                        "host `{}` has no ingress, so this project's routes cannot be served",
                        raw.host
                    ),
                    format!(
                        "add an `[ingress.<name>]` with `host = \"{}\"` to the estate root",
                        raw.host
                    ),
                );
            }
            pending.push(self.service(
                &file,
                &raw.project,
                name,
                service,
                routes_seen,
                uses_secrets,
            ));
        }

        // Cross-service checks need every service's ports.
        let ports: BTreeMap<String, BTreeMap<String, Port>> = pending
            .iter()
            .map(|p| (p.service.name.clone(), p.service.ports.clone()))
            .collect();
        let mut services = BTreeMap::new();
        for p in pending {
            let service = self.link(&file, &raw.project, p, &ports);
            services.insert(service.name.clone(), service);
        }

        Project {
            name: raw.project,
            file,
            host: raw.host,
            services,
        }
    }

    /// Checks one service's own fields.
    fn service(
        &mut self,
        file: &Path,
        project: &str,
        name: String,
        raw: RawService,
        routes_seen: &mut HashMap<(String, String), String>,
        uses_secrets: &mut bool,
    ) -> Pending {
        let key = format!("services.{name}");
        if let Err(m) = check_name(&name) {
            self.error(file, &key, m);
        } else if service_alias(project, &name).len() > MAX_ALIAS_LEN {
            self.error(
                file,
                &key,
                format!(
                    "`{}` is longer than {MAX_ALIAS_LEN} characters; shorten the project or service name",
                    service_alias(project, &name)
                ),
            );
        }
        let RawService {
            image,
            build,
            command,
            ports: raw_ports,
            routes: raw_routes,
            connects,
            env,
            secrets: raw_secrets,
            volumes,
            health,
            egress,
            capabilities,
        } = raw;

        let source = match (image, build) {
            (Some(_), Some(_)) => {
                self.error(file, &key, "set either `image` or `build`, not both");
                None
            }
            (None, None) => {
                self.error(
                    file,
                    &key,
                    "set `image` (a registry image) or `build` (a git repository or local directory)",
                );
                None
            }
            (Some(image), None) => {
                self.image(file, &format!("{key}.image"), &image);
                Some(Source::Image(image))
            }
            (None, Some(build)) => self.build(file, &format!("{key}.build"), build),
        };

        if command.as_ref().is_some_and(Vec::is_empty) {
            self.error(
                file,
                format!("{key}.command"),
                "is empty; omit `command` to use the image's default",
            );
        }

        let ports = self.ports(file, &key, raw_ports);
        let routes = self.routes(file, project, &name, &key, raw_routes, &ports, routes_seen);
        let health = health.and_then(|h| {
            let hkey = format!("{key}.health");
            if !h.path.starts_with('/') {
                self.error(file, format!("{hkey}.path"), "must start with `/`");
            }
            match ports.get(&h.port) {
                None => {
                    self.error(
                        file,
                        format!("{hkey}.port"),
                        format!("unknown port `{}` ({})", h.port, known(ports.keys())),
                    );
                    None
                }
                Some(p) if !p.is_http() => {
                    self.error(
                        file,
                        format!("{hkey}.port"),
                        format!(
                            "port `{}` uses scheme `{}`; health checks need an `http` or `https` port",
                            h.port, p.scheme
                        ),
                    );
                    None
                }
                Some(p) => Some(Health {
                    path: h.path,
                    port: h.port,
                    number: p.number,
                }),
            }
        });

        let mut mounts = BTreeSet::new();
        for (volume, mount) in &volumes {
            let vkey = format!("{key}.volumes.{volume}");
            if let Err(m) = check_name(volume) {
                self.error(file, &vkey, m);
            }
            if !mount.starts_with('/') {
                self.error(file, &vkey, "must be an absolute path inside the container");
            } else if !mounts.insert(mount.as_str()) {
                self.error(
                    file,
                    &vkey,
                    format!("`{mount}` is already mounted by another volume"),
                );
            }
        }

        let mut secrets = BTreeMap::new();
        for (var, reference) in raw_secrets {
            let skey = format!("{key}.secrets.{var}");
            *uses_secrets = true;
            if !is_env_name(&var) {
                self.error(file, &skey, "is not a valid environment variable name");
            }
            if env.contains_key(&var) {
                self.error(
                    file,
                    &skey,
                    format!("`{var}` is also set in `env`; each variable comes from one place"),
                );
            }
            match check_secret_ref(self.secrets, &reference) {
                Ok(r) => {
                    secrets.insert(var, r);
                }
                Err(m) => self.error(file, &skey, m),
            }
        }

        let capabilities = self.capabilities(file, &key, capabilities);
        if egress
            && routes
                .iter()
                .any(|r| matches!(r.target, RouteTarget::Port { .. }))
        {
            self.warn(
                file,
                format!("{key}.egress"),
                "has no effect: routed services already reach the internet through the tunnel's network",
            );
        }

        Pending {
            service: Service {
                name,
                // Placeholder only reached when an error was already reported.
                source: source.unwrap_or_else(|| Source::Image(String::new())),
                command,
                ports,
                routes,
                connects: Vec::new(),
                env: BTreeMap::new(),
                secrets,
                volumes,
                health,
                egress,
                capabilities,
            },
            connects,
            env,
        }
    }

    fn capabilities(&mut self, file: &Path, key: &str, raw: Vec<String>) -> Vec<String> {
        let mut out = BTreeSet::new();
        for (i, cap) in raw.into_iter().enumerate() {
            let ckey = format!("{key}.capabilities[{i}]");
            if cap == "ALL" {
                self.error(
                    file,
                    &ckey,
                    "`ALL` would undo dropping capabilities; list the ones the image needs",
                );
            } else if let Some(bare) = cap.strip_prefix("CAP_") {
                self.error_help(
                    file,
                    &ckey,
                    "write capabilities without the `CAP_` prefix",
                    format!("write `{bare}`"),
                );
            } else if !CAPABILITIES.contains(&cap.as_str()) {
                self.error(
                    file,
                    &ckey,
                    format!(
                        "`{cap}` is not a Linux capability, such as `CHOWN` or `NET_BIND_SERVICE`"
                    ),
                );
            } else {
                if DANGEROUS_CAPABILITIES.contains(&cap.as_str()) {
                    self.warn(
                        file,
                        &ckey,
                        format!("`{cap}` lets the container affect the host or other containers"),
                    );
                }
                if !out.insert(cap.clone()) {
                    self.warn(file, &ckey, format!("`{cap}` is listed more than once"));
                }
            }
        }
        out.into_iter().collect()
    }

    fn image(&mut self, file: &Path, key: &str, image: &str) {
        if image.is_empty() || image.contains(char::is_whitespace) {
            self.error(file, key, "must be an image reference");
            return;
        }
        let (name, pinned_by_digest) = match image.split_once('@') {
            Some((name, _digest)) => (name, true),
            None => (image, false),
        };
        let registry = name.split('/').next().unwrap_or_default();
        let qualified = name.contains('/')
            && (registry.contains('.') || registry.contains(':') || registry == "localhost");
        if !qualified {
            let suggestion = if name.contains('/') {
                format!("docker.io/{image}")
            } else {
                format!("docker.io/library/{image}")
            };
            self.error_help(
                file,
                key,
                format!("image `{image}` is not fully qualified"),
                format!("write `{suggestion}` so the registry is explicit"),
            );
        }
        if !pinned_by_digest {
            let last = name.rsplit('/').next().unwrap_or(name);
            match last.split_once(':') {
                None => self.warn(file, key, "has no tag; pin a version tag or digest"),
                Some((_, "latest")) => {
                    self.warn(file, key, "uses `latest`; pin a version tag or digest");
                }
                Some(_) => {}
            }
        }
    }

    fn build(&mut self, file: &Path, key: &str, build: RawBuild) -> Option<Source> {
        let RawBuild {
            git,
            reference,
            context,
            path,
            dockerfile,
        } = build;
        if let Some(d) = &dockerfile {
            self.relative(file, &format!("{key}.dockerfile"), d);
        }
        match (git, path) {
            (Some(_), Some(_)) => {
                self.error(file, key, "set either `git` or `path`, not both");
                None
            }
            (None, None) => {
                self.error(
                    file,
                    key,
                    "set `git` (a repository URL) or `path` (a directory relative to this file)",
                );
                None
            }
            (Some(url), None) => {
                if !url.starts_with("https://") {
                    self.error(file, format!("{key}.git"), "must be an `https://` URL");
                }
                if let Some(c) = &context {
                    self.relative(file, &format!("{key}.context"), c);
                }
                let reference = match reference {
                    Some(r) if !r.trim().is_empty() => {
                        if !(r.len() == 40 && r.chars().all(|c| c.is_ascii_hexdigit())) {
                            self.warn(
                                file,
                                format!("{key}.ref"),
                                format!(
                                    "`{r}` is not a commit SHA; pin a full 40-character SHA so deploys are reproducible"
                                ),
                            );
                        }
                        r
                    }
                    _ => {
                        self.error(
                            file,
                            format!("{key}.ref"),
                            "is required with `git`: a commit SHA (recommended), tag or branch",
                        );
                        String::new()
                    }
                };
                Some(Source::Git {
                    url,
                    reference,
                    context,
                    dockerfile,
                })
            }
            (None, Some(path)) => {
                if reference.is_some() {
                    self.error(file, format!("{key}.ref"), "is only valid with `git`");
                }
                if context.is_some() {
                    self.error(
                        file,
                        format!("{key}.context"),
                        "is only valid with `git`; `path` is already the build context",
                    );
                }
                if Path::new(&path).is_absolute() {
                    self.error(file, format!("{key}.path"), "must be relative to this file");
                }
                let base = file.parent().unwrap_or(Path::new(""));
                Some(Source::Path {
                    path: base.join(path),
                    dockerfile,
                })
            }
        }
    }

    fn relative(&mut self, file: &Path, key: &str, value: &str) {
        let path = Path::new(value);
        let escapes = path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir));
        if value.is_empty() || escapes {
            self.error(
                file,
                key,
                "must be a relative path inside the build context, without `..`",
            );
        }
    }

    fn ports(
        &mut self,
        file: &Path,
        key: &str,
        raw: BTreeMap<String, crate::raw::RawPort>,
    ) -> BTreeMap<String, Port> {
        let mut ports = BTreeMap::new();
        let mut numbers: BTreeMap<u16, String> = BTreeMap::new();
        for (name, port) in raw {
            let pkey = format!("{key}.ports.{name}");
            if let Err(m) = check_name(&name) {
                self.error(file, &pkey, m);
            }
            if port.port == 0 {
                self.error(file, format!("{pkey}.port"), "must be between 1 and 65535");
            } else if let Some(previous) = numbers.insert(port.port, name.clone()) {
                self.error(
                    file,
                    format!("{pkey}.port"),
                    format!("port {} is already used by `{previous}`", port.port),
                );
            }
            let scheme = port.scheme.unwrap_or_else(|| "tcp".to_owned());
            if !is_scheme(&scheme) {
                self.error(
                    file,
                    format!("{pkey}.scheme"),
                    "must be a lowercase scheme such as `http`, `https`, `tcp` or `nats`",
                );
            }
            ports.insert(
                name,
                Port {
                    number: port.port,
                    scheme,
                },
            );
        }
        ports
    }

    #[allow(clippy::too_many_arguments)]
    fn routes(
        &mut self,
        file: &Path,
        project: &str,
        service: &str,
        key: &str,
        raw: Vec<crate::raw::RawRoute>,
        ports: &BTreeMap<String, Port>,
        routes_seen: &mut HashMap<(String, String), String>,
    ) -> Vec<Route> {
        let http_ports: Vec<(&String, &Port)> = ports.iter().filter(|(_, p)| p.is_http()).collect();
        let mut routes = Vec::new();
        for (i, route) in raw.into_iter().enumerate() {
            let rkey = format!("{key}.routes[{i}]");
            if let Err(m) = check_hostname(&route.hostname) {
                self.error(file, format!("{rkey}.hostname"), m);
            }
            let path = match route.path {
                Some(p) if p == "/" => None,
                Some(p) => {
                    if !p.starts_with('/')
                        || p.contains(|c: char| c.is_whitespace() || c == '?' || c == '#')
                    {
                        self.error(
                            file,
                            format!("{rkey}.path"),
                            "must start with `/` and contain no spaces, `?` or `#`",
                        );
                    }
                    Some(p)
                }
                None => None,
            };

            let to_target = |name: &str, port: &Port| RouteTarget::Port {
                name: name.to_owned(),
                number: port.number,
                scheme: port.scheme.clone(),
            };
            let target = match (route.redirect, route.port) {
                (Some(_), Some(_)) => {
                    self.error(file, &rkey, "set either `port` or `redirect`, not both");
                    None
                }
                (Some(url), None) => {
                    if !url.starts_with("https://") {
                        self.error(
                            file,
                            format!("{rkey}.redirect"),
                            "must be an `https://` URL",
                        );
                    }
                    Some(RouteTarget::Redirect(url))
                }
                (None, Some(name)) => match ports.get(&name) {
                    None => {
                        self.error(
                            file,
                            format!("{rkey}.port"),
                            format!("unknown port `{name}` ({})", known(ports.keys())),
                        );
                        None
                    }
                    Some(p) if !p.is_http() => {
                        self.error_help(
                            file,
                            format!("{rkey}.port"),
                            format!(
                                "port `{name}` uses scheme `{}`; routes can only target `http` or `https` ports",
                                p.scheme
                            ),
                            "Cloudflare Tunnel carries HTTP(S) and WebSocket traffic publicly; keep other protocols private and reach them with `connects`",
                        );
                        None
                    }
                    Some(p) => Some(to_target(&name, p)),
                },
                (None, None) => match http_ports.as_slice() {
                    [(name, p)] => Some(to_target(name, p)),
                    [] => {
                        self.error(
                            file,
                            &rkey,
                            "the service has no `http` or `https` port to route to",
                        );
                        None
                    }
                    many => {
                        let names = many.iter().map(|(n, _)| format!("`{n}`"));
                        self.error(
                            file,
                            &rkey,
                            format!(
                                "the service has several http ports; set `port` to one of: {}",
                                names.collect::<Vec<_>>().join(", ")
                            ),
                        );
                        None
                    }
                },
            };

            let shown_path = path.as_deref().unwrap_or("/");
            let route_key = (route.hostname.clone(), shown_path.to_owned());
            if let Some(owner) = routes_seen.get(&route_key) {
                self.error(
                    file,
                    &rkey,
                    format!(
                        "`{}{shown_path}` is already routed by {owner}",
                        route.hostname
                    ),
                );
            } else {
                routes_seen.insert(
                    route_key,
                    format!(
                        "project `{project}` service `{service}` ({}: {rkey})",
                        file.display()
                    ),
                );
            }

            if let Some(target) = target {
                routes.push(Route {
                    hostname: route.hostname,
                    path,
                    target,
                });
            }
        }
        routes
    }

    /// Checks `connects` and env interpolation, which need other services' ports.
    fn link(
        &mut self,
        file: &Path,
        project: &str,
        pending: Pending,
        ports: &BTreeMap<String, BTreeMap<String, Port>>,
    ) -> Service {
        let Pending {
            mut service,
            connects,
            env,
        } = pending;
        let name = service.name.clone();
        let key = format!("services.{name}");

        let mut allowed = BTreeSet::new();
        for (i, entry) in connects.iter().enumerate() {
            let ckey = format!("{key}.connects[{i}]");
            let Some((target, port)) = entry.split_once('.').filter(|(_, p)| !p.contains('.'))
            else {
                self.error(
                    file,
                    &ckey,
                    format!("`{entry}` should be `service.port`, like `nats.client`"),
                );
                continue;
            };
            if target == name {
                self.error(file, &ckey, "a service does not need to connect to itself");
                continue;
            }
            let Some(target_ports) = ports.get(target) else {
                self.error(
                    file,
                    &ckey,
                    format!(
                        "unknown service `{target}` in project `{project}` ({})",
                        known(ports.keys())
                    ),
                );
                continue;
            };
            if !target_ports.contains_key(port) {
                self.error(
                    file,
                    &ckey,
                    format!(
                        "service `{target}` has no port `{port}` ({})",
                        known(target_ports.keys())
                    ),
                );
                continue;
            }
            let connect = Connect {
                service: target.to_owned(),
                port: port.to_owned(),
            };
            if !allowed.insert(connect.clone()) {
                self.warn(file, &ckey, format!("`{entry}` is listed more than once"));
                continue;
            }
            service.connects.push(connect);
        }

        for (var, value) in env {
            let ekey = format!("{key}.env.{var}");
            if !is_env_name(&var) {
                self.error(file, &ekey, "is not a valid environment variable name");
            }
            let segments = match interpolate::parse(&value) {
                Ok(segments) => segments,
                Err(m) => {
                    self.error(file, &ekey, m);
                    continue;
                }
            };
            let has_reference = segments.iter().any(|s| matches!(s, Segment::Ref(_)));
            if looks_secret(&var) && !value.is_empty() && !has_reference {
                self.error_help(
                    file,
                    &ekey,
                    "looks like a secret but has a literal value (not shown)",
                    match self.secrets {
                        Some(p) => format!(
                            "move it to `[services.{name}.secrets]` as a `{}://` reference",
                            p.scheme()
                        ),
                        None => {
                            format!("move it to `[services.{name}.secrets]` as a secret reference")
                        }
                    },
                );
                continue;
            }

            let mut resolved = String::new();
            let mut ok = true;
            for segment in segments {
                let reference = match segment {
                    Segment::Literal(text) => {
                        resolved.push_str(&text);
                        continue;
                    }
                    Segment::Ref(reference) => reference,
                };
                let port = ports
                    .get(&reference.service)
                    .and_then(|p| p.get(&reference.port));
                let Some(port) = port else {
                    ok = false;
                    self.error(
                        file,
                        &ekey,
                        format!(
                            "`{reference}` refers to `{}.{}`, which does not exist in project `{project}`",
                            reference.service, reference.port
                        ),
                    );
                    continue;
                };
                let target = Connect {
                    service: reference.service.clone(),
                    port: reference.port.clone(),
                };
                if reference.service != name && !allowed.contains(&target) {
                    ok = false;
                    self.error_help(
                        file,
                        &ekey,
                        format!(
                            "`{reference}` refers to `{}.{}`, which `{name}` does not connect to",
                            target.service, target.port
                        ),
                        format!(
                            "add \"{}.{}\" to `services.{name}.connects`",
                            target.service, target.port
                        ),
                    );
                    continue;
                }
                let host = service_alias(project, &reference.service);
                match reference.field {
                    Field::Url => {
                        resolved.push_str(&format!("{}://{host}:{}", port.scheme, port.number));
                    }
                    Field::Host => resolved.push_str(&host),
                    Field::Port => resolved.push_str(&port.number.to_string()),
                }
            }
            if ok {
                service.env.insert(var, resolved);
            }
        }

        service
    }
}

/// Project, service, host, ingress, port and volume names.
fn check_name(name: &str) -> Result<(), String> {
    let valid = (1..=40).contains(&name.len())
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.ends_with('-')
        && !name.contains("--");
    if valid {
        Ok(())
    } else {
        Err(format!(
            "`{name}` is not a valid name: use up to 40 lowercase letters, digits and single hyphens, starting with a letter"
        ))
    }
}

fn check_hostname(hostname: &str) -> Result<(), String> {
    if hostname.contains('*') {
        return Err("wildcard hostnames are not supported yet".to_owned());
    }
    let labels: Vec<&str> = hostname.split('.').collect();
    let valid = hostname.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        });
    if valid {
        Ok(())
    } else {
        Err(format!(
            "`{hostname}` is not a valid lowercase hostname such as `docs.example.com`"
        ))
    }
}

fn is_env_name(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_scheme(scheme: &str) -> bool {
    scheme.starts_with(|c: char| c.is_ascii_lowercase())
        && scheme
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '+' | '.' | '-'))
}

fn looks_secret(var: &str) -> bool {
    var.to_ascii_uppercase()
        .split('_')
        .any(|word| SECRET_WORDS.contains(&word))
}

/// "known: a, b" or "none defined", for error messages.
fn known<'a>(names: impl Iterator<Item = &'a String>) -> String {
    let names: Vec<String> = names.map(|n| format!("`{n}`")).collect();
    if names.is_empty() {
        "none are defined".to_owned()
    } else {
        format!("known: {}", names.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::load::{Loaded, MemFiles, load};
    use crate::model::RouteTarget;

    const ESTATE: &str = r#"
version = 1
include = ["projects/*.toml"]

[hosts.vps1]
ssh = "deploy@vps1"

[secrets]
provider = "1password"

[ingress.public]
provider = "cloudflare-tunnel"
host = "vps1"
account_id = "0123456789abcdef0123456789abcdef"
api_token = "op://vault/cloudflare/token"
"#;

    const DEMO: &str = r#"
project = "demo"
host = "vps1"

[services.web]
image = "docker.io/library/nginx:1.27"
ports = { http = { port = 8080, scheme = "http" } }
routes = [{ hostname = "demo.example.com" }, { hostname = "www.demo.example.com", redirect = "https://demo.example.com" }]
connects = ["cache.redis"]
health = { path = "/health", port = "http" }
env = { CACHE_URL = "${cache.redis.url}", CACHE_HOST = "${cache.redis.host}", PORT = "${web.http.port}", PRICE = "$$5" }
secrets = { API_TOKEN = "op://vault/demo/token" }

[services.cache]
image = "docker.io/library/redis:7-alpine"
ports = { redis = { port = 6379, scheme = "redis" } }
volumes = { data = "/data" }
"#;

    fn run_with(estate: &str, projects: &[(&str, &str)]) -> Loaded {
        let mut files = MemFiles::new().with("estate/topnet.toml", estate);
        for (name, text) in projects {
            files = files.with(format!("estate/projects/{name}"), *text);
        }
        load(Path::new("estate/topnet.toml"), &files)
    }

    fn run(projects: &[(&str, &str)]) -> Loaded {
        run_with(ESTATE, projects)
    }

    fn output(loaded: &Loaded) -> String {
        loaded
            .diagnostics
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[track_caller]
    fn assert_error(loaded: &Loaded, needle: &str) {
        let out = output(loaded);
        assert!(
            loaded.estate.is_none(),
            "expected an error, got none:\n{out}"
        );
        assert!(
            loaded
                .diagnostics
                .iter()
                .any(|d| d.is_error() && d.to_string().contains(needle)),
            "expected an error containing `{needle}` in:\n{out}"
        );
    }

    #[track_caller]
    fn assert_warning(loaded: &Loaded, needle: &str) {
        let out = output(loaded);
        assert!(
            loaded
                .diagnostics
                .iter()
                .any(|d| !d.is_error() && d.to_string().contains(needle)),
            "expected a warning containing `{needle}` in:\n{out}"
        );
    }

    #[test]
    fn valid_estate_resolves() {
        let loaded = run(&[("demo.toml", DEMO)]);
        assert_eq!(loaded.diagnostics, [], "{}", output(&loaded));
        let estate = loaded.estate.expect("valid");
        assert_eq!(estate.hosts["vps1"].root, "/opt/topnetio");

        let web = &estate.projects["demo"].services["web"];
        assert_eq!(web.env["CACHE_URL"], "redis://demo--cache:6379");
        assert_eq!(web.env["CACHE_HOST"], "demo--cache");
        assert_eq!(web.env["PORT"], "8080");
        assert_eq!(web.env["PRICE"], "$5");
        assert_eq!(web.secrets["API_TOKEN"].as_str(), "op://vault/demo/token");
        assert_eq!(web.routes.len(), 2);
        assert!(matches!(
            &web.routes[0].target,
            RouteTarget::Port { number: 8080, .. }
        ));
        assert!(matches!(&web.routes[1].target, RouteTarget::Redirect(_)));
        assert_eq!(estate.service_count(), 2);
        assert_eq!(estate.route_count(), 2);
    }

    #[test]
    fn rejects_an_unsupported_version() {
        let loaded = run_with(&ESTATE.replace("version = 1", "version = 2"), &[]);
        assert_error(&loaded, "version: unsupported schema version 2");
    }

    #[test]
    fn rejects_unknown_keys() {
        let loaded = run(&[(
            "demo.toml",
            &DEMO.replace("host = \"vps1\"", "host = \"vps1\"\nhots = 1"),
        )]);
        assert_error(&loaded, "unknown field `hots`");
    }

    #[test]
    fn rejects_a_duplicate_route_across_projects() {
        let other = DEMO.replace("project = \"demo\"", "project = \"other\"");
        let loaded = run(&[("demo.toml", DEMO), ("other.toml", &other)]);
        assert_error(
            &loaded,
            "other.toml: services.web.routes[0]: `demo.example.com/` is already routed by project `demo` service `web`",
        );
    }

    #[test]
    fn allows_the_same_hostname_on_different_paths() {
        let other = DEMO
            .replace("project = \"demo\"", "project = \"other\"")
            .replace(
                "routes = [{ hostname = \"demo.example.com\" }, { hostname = \"www.demo.example.com\", redirect = \"https://demo.example.com\" }]",
                "routes = [{ hostname = \"demo.example.com\", path = \"/ws\" }]",
            );
        let loaded = run(&[("demo.toml", DEMO), ("other.toml", &other)]);
        assert!(loaded.estate.is_some(), "{}", output(&loaded));
    }

    #[test]
    fn rejects_a_literal_secret_without_echoing_it() {
        let project = DEMO.replace("PRICE = \"$$5\"", "API_KEY = \"hunter2\"");
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(&loaded, "services.web.env.API_KEY: looks like a secret");
        assert!(!output(&loaded).contains("hunter2"));
    }

    #[test]
    fn rejects_interpolation_without_connects() {
        let project = DEMO.replace("connects = [\"cache.redis\"]\n", "");
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(&loaded, "which `web` does not connect to");
        assert_error(&loaded, "add \"cache.redis\" to `services.web.connects`");
    }

    #[test]
    fn rejects_bad_connects() {
        let project = DEMO.replace(
            "connects = [\"cache.redis\"]",
            "connects = [\"cache.nope\", \"db.x\", \"web.http\", \"cache\"]",
        );
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(&loaded, "connects[0]: service `cache` has no port `nope`");
        assert_error(&loaded, "connects[1]: unknown service `db`");
        assert_error(
            &loaded,
            "connects[2]: a service does not need to connect to itself",
        );
        assert_error(&loaded, "connects[3]: `cache` should be `service.port`");
    }

    #[test]
    fn rejects_a_route_to_a_non_http_port() {
        let project =
            format!("{DEMO}routes = [{{ hostname = \"cache.example.com\", port = \"redis\" }}]\n");
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(
            &loaded,
            "services.cache.routes[0].port: port `redis` uses scheme `redis`",
        );
    }

    #[test]
    fn requires_a_port_when_several_are_http() {
        let project = DEMO.replace(
            "ports = { http = { port = 8080, scheme = \"http\" } }",
            "ports = { http = { port = 8080, scheme = \"http\" }, admin = { port = 9090, scheme = \"http\" } }",
        );
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(
            &loaded,
            "several http ports; set `port` to one of: `admin`, `http`",
        );
    }

    #[test]
    fn rejects_redirect_with_port_and_bad_hostnames() {
        let project = DEMO
            .replace(
                "redirect = \"https://demo.example.com\"",
                "redirect = \"http://demo.example.com\", port = \"http\"",
            )
            .replace(
                "hostname = \"demo.example.com\"",
                "hostname = \"Demo.Example.com\"",
            );
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(
            &loaded,
            "routes[1]: set either `port` or `redirect`, not both",
        );
        assert_error(
            &loaded,
            "routes[0].hostname: `Demo.Example.com` is not a valid lowercase hostname",
        );
    }

    #[test]
    fn rejects_an_unqualified_image_with_a_suggestion() {
        let project = DEMO.replace("docker.io/library/redis:7-alpine", "redis:7-alpine");
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(
            &loaded,
            "services.cache.image: image `redis:7-alpine` is not fully qualified",
        );
        assert_error(&loaded, "help: write `docker.io/library/redis:7-alpine`");
    }

    #[test]
    fn warns_about_unpinned_images_and_refs() {
        let project = DEMO
            .replace(
                "docker.io/library/redis:7-alpine",
                "docker.io/library/redis",
            )
            .replace(
                "image = \"docker.io/library/nginx:1.27\"",
                "build = { git = \"https://github.com/example/web.git\", ref = \"main\" }",
            );
        let loaded = run(&[("demo.toml", &project)]);
        assert!(loaded.estate.is_some(), "{}", output(&loaded));
        assert_warning(&loaded, "services.cache.image: has no tag");
        assert_warning(
            &loaded,
            "services.web.build.ref: `main` is not a commit SHA",
        );
    }

    #[test]
    fn requires_exactly_one_image_source() {
        let both = DEMO.replace(
            "image = \"docker.io/library/nginx:1.27\"",
            "image = \"docker.io/library/nginx:1.27\"\nbuild = { path = \"web\" }",
        );
        assert_error(
            &run(&[("demo.toml", &both)]),
            "set either `image` or `build`, not both",
        );
        let neither = DEMO.replace("image = \"docker.io/library/nginx:1.27\"\n", "");
        assert_error(
            &run(&[("demo.toml", &neither)]),
            "services.web: set `image`",
        );
    }

    #[test]
    fn rejects_bad_builds() {
        let project = DEMO.replace(
            "image = \"docker.io/library/nginx:1.27\"",
            "build = { git = \"git@github.com:x/y.git\", context = \"../up\" }",
        );
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(&loaded, "build.git: must be an `https://` URL");
        assert_error(&loaded, "build.ref: is required with `git`");
        assert_error(&loaded, "build.context: must be a relative path");
    }

    #[test]
    fn rejects_double_hyphen_names() {
        let project = DEMO.replace("project = \"demo\"", "project = \"my--demo\"");
        assert_error(
            &run(&[("demo.toml", &project)]),
            "project: `my--demo` is not a valid name",
        );
    }

    #[test]
    fn rejects_duplicate_project_names() {
        let loaded = run(&[("a.toml", DEMO), ("b.toml", DEMO)]);
        assert_error(
            &loaded,
            "b.toml: project: project `demo` is already defined in estate/projects/a.toml",
        );
    }

    #[test]
    fn rejects_two_ingresses_on_one_host() {
        let estate = format!(
            "{ESTATE}\n[ingress.second]\nprovider = \"cloudflare-tunnel\"\nhost = \"vps1\"\naccount_id = \"0123456789abcdef0123456789abcdef\"\napi_token = \"op://vault/cloudflare/token\"\n"
        );
        let loaded = run_with(&estate, &[("demo.toml", DEMO)]);
        assert_error(
            &loaded,
            "ingress.second.host: host `vps1` already has ingress `public`",
        );
    }

    #[test]
    fn rejects_routes_on_a_host_without_ingress() {
        let estate = format!("{ESTATE}\n[hosts.vps2]\nssh = \"deploy@vps2\"\n");
        let project = DEMO.replace("host = \"vps1\"", "host = \"vps2\"");
        let loaded = run_with(&estate, &[("demo.toml", &project)]);
        assert_error(&loaded, "services.web.routes: host `vps2` has no ingress");
    }

    #[test]
    fn rejects_an_unknown_host() {
        let project = DEMO.replace("host = \"vps1\"", "host = \"vps9\"");
        assert_error(
            &run(&[("demo.toml", &project)]),
            "host: unknown host `vps9` (known: `vps1`)",
        );
    }

    #[test]
    fn requires_a_secrets_provider_when_secrets_are_used() {
        let estate = ESTATE.replace("[secrets]\nprovider = \"1password\"\n", "");
        let loaded = run_with(&estate, &[("demo.toml", DEMO)]);
        assert_error(
            &loaded,
            "secrets: secret references are used, but no secrets provider",
        );
    }

    #[test]
    fn rejects_secret_and_env_overlap_and_bad_references() {
        let project = DEMO.replace(
            "secrets = { API_TOKEN = \"op://vault/demo/token\" }",
            "secrets = { PORT = \"op://vault/demo/port\", API_TOKEN = \"vault/demo/token\" }",
        );
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(&loaded, "secrets.PORT: `PORT` is also set in `env`");
        assert_error(&loaded, "secrets.API_TOKEN: expected a 1Password reference");
    }

    #[test]
    fn checks_capabilities() {
        let project = r#"
project = "caps"
host = "vps1"

[services.cache]
image = "docker.io/library/redis:7-alpine"
capabilities = ["SETUID", "CHOWN", "SETGID", "SETUID"]
"#;
        let loaded = run(&[("caps.toml", project)]);
        assert_warning(&loaded, "`SETUID` is listed more than once");
        let estate = loaded.estate.expect("warnings only");
        assert_eq!(
            estate.projects["caps"].services["cache"].capabilities,
            ["CHOWN", "SETGID", "SETUID"]
        );

        let bad = project.replace(
            r#"["SETUID", "CHOWN", "SETGID", "SETUID"]"#,
            r#"["ALL", "CAP_CHOWN", "FLY", "SYS_ADMIN"]"#,
        );
        let loaded = run(&[("caps.toml", &bad)]);
        assert_error(&loaded, "capabilities[0]: `ALL` would undo");
        assert_error(
            &loaded,
            "capabilities[1]: write capabilities without the `CAP_` prefix",
        );
        assert_error(&loaded, "capabilities[2]: `FLY` is not a Linux capability");
        assert_warning(&loaded, "capabilities[3]: `SYS_ADMIN` lets the container");
    }

    #[test]
    fn warns_that_egress_on_a_routed_service_does_nothing() {
        let project = DEMO.replace("[services.web]\n", "[services.web]\negress = true\n");
        let loaded = run(&[("demo.toml", &project)]);
        assert_warning(&loaded, "services.web.egress: has no effect");
    }

    #[test]
    fn rejects_an_alias_longer_than_a_dns_label() {
        let long = "a".repeat(40);
        let project = format!(
            "project = \"{long}\"\nhost = \"vps1\"\n\n[services.{long}]\nimage = \"docker.io/library/redis:7\"\n"
        );
        let loaded = run(&[("long.toml", &project)]);
        assert_error(&loaded, "is longer than 63 characters");
    }

    #[test]
    fn rejects_bad_ports_volumes_and_health() {
        let project = DEMO
            .replace(
                "ports = { redis = { port = 6379, scheme = \"redis\" } }",
                "ports = { redis = { port = 6379, scheme = \"redis\" }, again = { port = 6379, scheme = \"Bad\" } }",
            )
            .replace("volumes = { data = \"/data\" }", "volumes = { data = \"data\" }")
            .replace("health = { path = \"/health\", port = \"http\" }", "health = { path = \"health\", port = \"nope\" }");
        let loaded = run(&[("demo.toml", &project)]);
        assert_error(
            &loaded,
            "ports.redis.port: port 6379 is already used by `again`",
        );
        assert_error(&loaded, "ports.again.scheme: must be a lowercase scheme");
        assert_error(&loaded, "volumes.data: must be an absolute path");
        assert_error(&loaded, "health.path: must start with `/`");
        assert_error(&loaded, "health.port: unknown port `nope`");
    }

    #[test]
    fn rejects_unknown_providers_and_lists_the_known_ones() {
        let estate = ESTATE
            .replace("provider = \"1password\"", "provider = \"vault\"")
            .replace("provider = \"cloudflare-tunnel\"", "provider = \"caddy\"");
        let loaded = run_with(&estate, &[("demo.toml", DEMO)]);
        assert_error(
            &loaded,
            "secrets.provider: unknown secrets provider `vault` (known: `1password`)",
        );
        assert_error(
            &loaded,
            "ingress.public.provider: unknown ingress provider `caddy` (known: `cloudflare-tunnel`)",
        );
        // An unknown provider is not also reported as a missing one.
        assert!(
            !output(&loaded).contains("no secrets provider is configured"),
            "{}",
            output(&loaded)
        );
    }

    #[test]
    fn rejects_references_the_secrets_provider_cannot_read() {
        let project = DEMO.replace("op://vault/demo/token", "vault://kv/demo#token");
        assert_error(
            &run(&[("demo.toml", &project)]),
            "secrets.API_TOKEN: `vault://` references can't be resolved: the `1password` secrets provider reads `op://` references",
        );
    }

    #[test]
    fn cloudflare_tunnel_checks_its_settings() {
        let estate = ESTATE.replace(
            "account_id = \"0123456789abcdef0123456789abcdef\"",
            "account_id = \"nope\"\nzone = \"example.com\"",
        );
        let loaded = run_with(&estate, &[("demo.toml", DEMO)]);
        assert_error(&loaded, "ingress.public: unknown field `zone`");

        let estate = ESTATE.replace(
            "account_id = \"0123456789abcdef0123456789abcdef\"",
            "account_id = \"nope\"",
        );
        let loaded = run_with(&estate, &[("demo.toml", DEMO)]);
        assert_error(
            &loaded,
            "ingress.public.account_id: must be the 32-character hex",
        );

        let estate = ESTATE.replace("api_token = \"op://vault/cloudflare/token\"", "");
        let loaded = run_with(&estate, &[("demo.toml", DEMO)]);
        assert_error(&loaded, "ingress.public: missing field `api_token`");

        let estate = ESTATE.replace("op://vault/cloudflare/token", "hunter2");
        let loaded = run_with(&estate, &[("demo.toml", DEMO)]);
        assert_error(
            &loaded,
            "ingress.public.api_token: expected a 1Password reference",
        );
        assert!(!output(&loaded).contains("hunter2"));
    }

    #[test]
    fn records_ingress_settings_and_secrets() {
        use crate::provider::cloudflare_tunnel::CloudflareTunnelSettings;

        let loaded = run(&[("demo.toml", DEMO)]);
        let estate = loaded.estate.expect("valid");
        let ingress = &estate.ingress["public"];
        assert_eq!(ingress.provider, "cloudflare-tunnel");
        assert_eq!(
            ingress.secrets["api_token"].as_str(),
            "op://vault/cloudflare/token"
        );
        let settings = CloudflareTunnelSettings::from_ingress(ingress).expect("cloudflare");
        assert_eq!(settings.account_id, "0123456789abcdef0123456789abcdef");
        assert_eq!(settings.api_token.scheme(), "op");
        assert_eq!(estate.secrets.expect("configured").provider, "1password");
    }

    #[test]
    fn a_registered_secrets_provider_is_used() {
        use crate::provider::{Registry, SecretsProvider};

        struct Env;
        impl SecretsProvider for Env {
            fn name(&self) -> &str {
                "env"
            }
            fn scheme(&self) -> &str {
                "env"
            }
            fn example(&self) -> &str {
                "env://NAME"
            }
        }

        let estate = ESTATE
            .replace(
                "provider = \"1password\"",
                "provider = \"env\"\nprefix = \"X\"",
            )
            .replace("op://vault/cloudflare/token", "env://CF_TOKEN");
        let project = DEMO.replace("op://vault/demo/token", "env://DEMO_TOKEN");
        let files = MemFiles::new()
            .with("estate/topnet.toml", estate)
            .with("estate/projects/demo.toml", project);
        let registry = Registry::builtin().with_secrets(Env);
        let loaded = crate::load::load_with(Path::new("estate/topnet.toml"), &files, &registry);
        // `Env` takes no settings, so `prefix` is the only problem.
        assert_eq!(
            output(&loaded),
            "error: estate/topnet.toml: secrets.prefix: unknown setting; the `env` provider takes none"
        );
    }
}
