//! Pluggable providers: the secrets managers and ingress kinds an estate can
//! name.
//!
//! `[secrets] provider = "…"` and `[ingress.<name>] provider = "…"` are
//! looked up in a [`Registry`]. A provider checks its own settings during
//! [`load_with`](crate::load_with), and an ingress provider adds its files to
//! each host it serves during [`compile_with`](crate::compile_with).
//!
//! This module holds only the pure side: validation and compilation. The parts
//! that touch the world (resolving secrets, reaching hosts, calling provider
//! APIs) are the traits in [`crate::apply`].
//!
//! [`Registry::builtin()`] has `1password` and `cloudflare-tunnel`. To add your
//! own, implement a trait and register it:
//!
//! ```
//! use topnet_core::model::Settings;
//! use topnet_core::provider::{Check, Registry, SecretsProvider};
//! use topnet_core::SecretRef;
//!
//! /// Secrets from environment variables, written `env://NAME`.
//! struct EnvSecrets;
//!
//! impl SecretsProvider for EnvSecrets {
//!     fn name(&self) -> &str { "env" }
//!     fn scheme(&self) -> &str { "env" }
//!     fn example(&self) -> &str { "env://DATABASE_PASSWORD" }
//!     fn check_ref(&self, r: &SecretRef) -> Result<(), String> {
//!         if r.path().chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
//!             Ok(())
//!         } else {
//!             Err(format!("`{r}` should name an environment variable"))
//!         }
//!     }
//! }
//!
//! let registry = Registry::builtin().with_secrets(EnvSecrets);
//! assert!(registry.secrets("env").is_some());
//! ```

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::compile::File;
use crate::diag::Diagnostic;
use crate::model::{Host, Ingress, Project, Settings};
use crate::secret_ref::SecretRef;
use crate::yaml::Node;

pub mod cloudflare_tunnel;
pub mod onepassword;

/// A secrets manager that `[secrets] provider = "<name>"` can select.
///
/// It owns one reference scheme: every secret reference in an estate that uses
/// it must start with `<scheme>://`. Resolving values is a separate trait,
/// [`crate::apply::SecretResolver`], so validation never needs credentials.
pub trait SecretsProvider: Send + Sync {
    /// The name written in config, such as `1password`.
    fn name(&self) -> &str;

    /// The name shown in messages, such as `1Password`. Defaults to [`name`](Self::name).
    fn label(&self) -> &str {
        self.name()
    }

    /// The reference scheme, without `://`, such as `op`.
    fn scheme(&self) -> &str;

    /// An example reference for help messages, such as `op://vault/item/field`.
    fn example(&self) -> &str;

    /// Checks the `[secrets]` keys other than `provider`. The default accepts
    /// no settings at all.
    fn check_settings(&self, settings: &Settings, check: &mut Check<'_>) {
        check.no_settings(self.name(), settings);
    }

    /// Checks the path of a reference whose scheme is [`scheme`](Self::scheme).
    /// The default accepts any path.
    ///
    /// The message may quote the reference, but must never quote anything else
    /// from config.
    fn check_ref(&self, reference: &SecretRef) -> Result<(), String> {
        let _ = reference;
        Ok(())
    }
}

/// A way of reaching a host from the public internet, selected by
/// `[ingress.<name>] provider = "<name>"`.
///
/// Every host with an ingress gets a host stack, `_host/compose.yaml`, which
/// owns the `topnet-edge` network ([`crate::compile::EDGE_NETWORK`]) that
/// routed services join as `<project>--<service>`
/// ([`crate::model::service_alias`]). The provider adds the containers that
/// receive public traffic and forward it over that network, plus any other
/// files the host or its own apply step needs.
pub trait IngressProvider: Send + Sync {
    /// The name written in config, such as `cloudflare-tunnel`.
    fn name(&self) -> &str;

    /// Checks the `[ingress.<name>]` keys other than `provider` and `host`.
    /// Use [`Check::secret`] for settings that hold secret references, so they
    /// are validated and recorded in [`Ingress::secrets`].
    fn check_settings(&self, settings: &Settings, check: &mut Check<'_>);

    /// Containers to run in the host stack. Each should join the `edge`
    /// network. topnet adds the same hardening every service gets (restart
    /// policy, all capabilities dropped, `no-new-privileges`, log rotation)
    /// and its labels, so leave those out.
    fn host_services(&self, ctx: &IngressContext<'_>) -> Vec<HostService>;

    /// Other files for this host, at paths relative to the host's directory.
    /// Put files the host needs under `_host/`, and files only the apply
    /// step reads in a directory of your own starting with `_`, such as
    /// `_tunnel/`. Paths must be relative and must not contain `..`.
    fn files(&self, ctx: &IngressContext<'_>) -> Vec<(PathBuf, File)>;
}

/// What an [`IngressProvider`] sees while compiling one host.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct IngressContext<'a> {
    /// The host being compiled.
    pub host: &'a Host,
    /// The ingress serving it.
    pub ingress: &'a Ingress,
    /// The projects on this host, in name order.
    pub projects: &'a [&'a Project],
}

/// A container an ingress provider adds to the host stack.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct HostService {
    /// The compose service name, such as `cloudflared`.
    pub name: String,
    /// The compose service definition. Build strings with
    /// [`crate::compile::compose_str`] so `$` is escaped.
    pub node: Node,
}

impl HostService {
    /// A host-stack container.
    pub fn new(name: impl Into<String>, node: Node) -> Self {
        Self {
            name: name.into(),
            node,
        }
    }
}

/// Collects a provider's findings about its settings.
///
/// Messages are attached to the config file and to the provider's table, so a
/// provider names only the setting: `check.error("account_id", "…")` is
/// reported as `ingress.public.account_id: …`.
pub struct Check<'a> {
    file: &'a Path,
    key: &'a str,
    diags: &'a mut Vec<Diagnostic>,
    secrets: Option<&'a dyn SecretsProvider>,
    refs: BTreeMap<String, SecretRef>,
}

impl<'a> Check<'a> {
    pub(crate) fn new(
        file: &'a Path,
        key: &'a str,
        diags: &'a mut Vec<Diagnostic>,
        secrets: Option<&'a dyn SecretsProvider>,
    ) -> Self {
        Self {
            file,
            key,
            diags,
            secrets,
            refs: BTreeMap::new(),
        }
    }

    fn key(&self, setting: &str) -> String {
        if setting.is_empty() {
            self.key.to_owned()
        } else {
            format!("{}.{setting}", self.key)
        }
    }

    /// Reports an error about `setting` (empty for the whole table).
    pub fn error(&mut self, setting: &str, message: impl Into<String>) {
        let key = self.key(setting);
        self.diags.push(Diagnostic::error(self.file, key, message));
    }

    /// Reports an error with a suggested fix.
    pub fn error_help(
        &mut self,
        setting: &str,
        message: impl Into<String>,
        help: impl Into<String>,
    ) {
        let key = self.key(setting);
        self.diags
            .push(Diagnostic::error(self.file, key, message).with_help(help));
    }

    /// Reports a warning about `setting`.
    pub fn warn(&mut self, setting: &str, message: impl Into<String>) {
        let key = self.key(setting);
        self.diags
            .push(Diagnostic::warning(self.file, key, message));
    }

    /// Deserializes the settings into `T`, reporting a parse error on the
    /// table if they don't fit. Add `#[serde(deny_unknown_fields)]` to `T` so
    /// a misspelled key is an error.
    pub fn parse<T: DeserializeOwned>(&mut self, settings: &Settings) -> Option<T> {
        match toml::Value::Table(settings.clone()).try_into::<T>() {
            Ok(value) => Some(value),
            Err(e) => {
                self.error("", e.message().trim().to_owned());
                None
            }
        }
    }

    /// Reports every key as unknown, for a provider that takes no settings.
    pub fn no_settings(&mut self, provider: &str, settings: &Settings) {
        for key in settings.keys() {
            self.error(
                key,
                format!("unknown setting; the `{provider}` provider takes none"),
            );
        }
    }

    /// Checks that `value`, the value of `setting`, is a secret reference the
    /// configured secrets provider can resolve, and records it in
    /// [`Ingress::secrets`]. Never quotes `value` unless it parsed as a
    /// reference.
    pub fn secret(&mut self, setting: &str, value: &str) -> Option<SecretRef> {
        match check_secret_ref(self.secrets, value) {
            Ok(r) => {
                self.refs.insert(setting.to_owned(), r.clone());
                Some(r)
            }
            Err(m) => {
                self.error(setting, m);
                None
            }
        }
    }

    pub(crate) fn into_refs(self) -> BTreeMap<String, SecretRef> {
        self.refs
    }
}

impl fmt::Debug for Check<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Check")
            .field("file", &self.file)
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// Parses `value` as a reference for the configured secrets provider. With no
/// provider (or an unknown one, already reported) only the shape is checked.
pub(crate) fn check_secret_ref(
    provider: Option<&dyn SecretsProvider>,
    value: &str,
) -> Result<SecretRef, String> {
    let Some(provider) = provider else {
        return value.parse();
    };
    let reference: SecretRef = value.parse().map_err(|_| {
        format!(
            "expected a {} reference like `{}` (value not shown)",
            provider.label(),
            provider.example()
        )
    })?;
    if reference.scheme() != provider.scheme() {
        return Err(format!(
            "`{}://` references can't be resolved: the `{}` secrets provider reads `{}://` references",
            reference.scheme(),
            provider.name(),
            provider.scheme()
        ));
    }
    provider.check_ref(&reference)?;
    Ok(reference)
}

/// The providers an estate may name, keyed by name.
///
/// [`Registry::builtin()`] is what [`crate::load()`] and [`crate::compile()`]
/// use. Registering a provider under a name that is already taken replaces the
/// earlier one, so a built-in can be overridden.
#[derive(Default)]
pub struct Registry {
    secrets: BTreeMap<String, Box<dyn SecretsProvider>>,
    ingress: BTreeMap<String, Box<dyn IngressProvider>>,
}

impl Registry {
    /// A registry with no providers.
    pub fn new() -> Self {
        Self::default()
    }

    /// A registry with the built-in providers: `1password` and `cloudflare-tunnel`.
    pub fn builtin() -> Self {
        Self::new()
            .with_secrets(onepassword::OnePassword)
            .with_ingress(cloudflare_tunnel::CloudflareTunnel)
    }

    /// Adds a secrets provider.
    #[must_use]
    pub fn with_secrets(mut self, provider: impl SecretsProvider + 'static) -> Self {
        self.secrets
            .insert(provider.name().to_owned(), Box::new(provider));
        self
    }

    /// Adds an ingress provider.
    #[must_use]
    pub fn with_ingress(mut self, provider: impl IngressProvider + 'static) -> Self {
        self.ingress
            .insert(provider.name().to_owned(), Box::new(provider));
        self
    }

    /// The secrets provider registered as `name`.
    pub fn secrets(&self, name: &str) -> Option<&dyn SecretsProvider> {
        self.secrets.get(name).map(AsRef::as_ref)
    }

    /// The ingress provider registered as `name`.
    pub fn ingress(&self, name: &str) -> Option<&dyn IngressProvider> {
        self.ingress.get(name).map(AsRef::as_ref)
    }

    /// Registered secrets provider names, sorted.
    pub fn secrets_names(&self) -> impl Iterator<Item = &str> {
        self.secrets.keys().map(String::as_str)
    }

    /// Registered ingress provider names, sorted.
    pub fn ingress_names(&self) -> impl Iterator<Item = &str> {
        self.ingress.keys().map(String::as_str)
    }
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registry")
            .field("secrets", &self.secrets.keys().collect::<Vec<_>>())
            .field("ingress", &self.ingress.keys().collect::<Vec<_>>())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_has_the_default_providers() {
        let r = Registry::builtin();
        assert_eq!(r.secrets_names().collect::<Vec<_>>(), ["1password"]);
        assert_eq!(r.ingress_names().collect::<Vec<_>>(), ["cloudflare-tunnel"]);
    }

    #[test]
    fn secret_refs_are_checked_against_the_provider() {
        let op = onepassword::OnePassword;
        let p: Option<&dyn SecretsProvider> = Some(&op);
        assert!(check_secret_ref(p, "op://vault/item/field").is_ok());
        let err = check_secret_ref(p, "vault://kv/item").unwrap_err();
        assert!(
            err.contains("`vault://` references can't be resolved"),
            "{err}"
        );
        let err = check_secret_ref(p, "op://vault/item").unwrap_err();
        assert!(err.contains("op://vault/item/field"), "{err}");
        let err = check_secret_ref(p, "hunter2").unwrap_err();
        assert!(err.contains("expected a 1Password reference"), "{err}");
        assert!(!err.contains("hunter2"), "{err}");
        // Without a provider only the shape is checked.
        assert!(check_secret_ref(None, "vault://kv/item").is_ok());
    }
}
