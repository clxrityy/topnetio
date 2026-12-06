//! Contracts for the parts of topnet that touch the world: resolving secrets,
//! reaching hosts, and calling ingress provider APIs.
//!
//! Core only defines these traits; it performs no IO. `topnet-secrets` and
//! `topnet-providers` implement them, and an embedder can supply their own.
//! They are synchronous and object-safe, so core needs no async runtime and a
//! caller can hold any implementation as `Box<dyn …>`. Implementations that
//! use async IO block on it internally.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use zeroize::Zeroizing;

use crate::compile::HostOutput;
use crate::model::Ingress;
use crate::secret_ref::SecretRef;

/// An error from a provider: a message for the user, and optionally its cause.
#[derive(Debug)]
pub struct ProviderError {
    message: String,
    source: Option<Box<dyn Error + Send + Sync>>,
}

impl ProviderError {
    /// An error with a message. Never include a secret value.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            source: None,
        }
    }

    /// Attaches the underlying error.
    #[must_use]
    pub fn with_source(mut self, source: impl Error + Send + Sync + 'static) -> Self {
        self.source = Some(Box::new(source));
        self
    }
}

impl fmt::Display for ProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl Error for ProviderError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.source.as_deref().map(|e| e as &(dyn Error + 'static))
    }
}

/// A resolved secret. Its memory is zeroed when dropped, and `Debug` never
/// shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretValue(Zeroizing<String>);

impl SecretValue {
    /// Wraps a value.
    pub fn new(value: String) -> Self {
        Self(Zeroizing::new(value))
    }

    /// The value. Keep the borrow short, and never log it.
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretValue(<redacted>)")
    }
}

/// Resolved secrets, keyed by reference.
pub type Secrets = BTreeMap<SecretRef, SecretValue>;

/// Reads secret values from a secrets manager.
pub trait SecretResolver: Send + Sync {
    /// The reference scheme this resolver reads, such as `op`. Matches the
    /// [`crate::provider::SecretsProvider::scheme`] it pairs with.
    fn scheme(&self) -> &str;

    /// Resolves every reference, or fails as a whole. Values may not contain
    /// a newline, because they are written to env files.
    fn resolve(&self, references: &[SecretRef]) -> Result<Secrets, ProviderError>;
}

/// A command to run on a host: a program and its arguments, never a shell
/// string, so arguments need no quoting by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Command {
    /// The program, such as `docker`.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
}

impl Command {
    /// A command with no arguments.
    pub fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
        }
    }

    /// Adds an argument.
    #[must_use]
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.args.push(arg.into());
        self
    }
}

/// What a finished [`Command`] produced.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct Output {
    /// The exit code, or `None` if it was killed by a signal.
    pub status: Option<i32>,
    /// Standard output.
    pub stdout: Vec<u8>,
    /// Standard error.
    pub stderr: Vec<u8>,
}

impl Output {
    /// An output with the given exit code and streams.
    pub fn new(status: Option<i32>, stdout: Vec<u8>, stderr: Vec<u8>) -> Self {
        Self {
            status,
            stdout,
            stderr,
        }
    }

    /// Whether the command exited with code 0.
    pub fn success(&self) -> bool {
        self.status == Some(0)
    }
}

/// Runs commands and moves files on one host. Paths are absolute POSIX paths
/// on that host.
pub trait Transport: Send + Sync {
    /// Who this transport reaches, for messages, such as `deploy@vps1`.
    fn target(&self) -> &str;

    /// Runs a command, feeding it `stdin` if given, and waits for it.
    fn run(&self, command: &Command, stdin: Option<&[u8]>) -> Result<Output, ProviderError>;

    /// Writes a whole file atomically with the given Unix mode, creating
    /// parent directories (mode `0o700` if `mode` hides the file from
    /// others, `0o755` otherwise).
    fn put_file(&self, path: &str, contents: &[u8], mode: u32) -> Result<(), ProviderError>;

    /// Reads a whole file, or `None` if it doesn't exist.
    fn read_file(&self, path: &str) -> Result<Option<Vec<u8>>, ProviderError>;
}

/// What an [`IngressApplier`] would do, or did, to one remote resource.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Change {
    /// Whether it is created, updated or deleted.
    pub action: Action,
    /// The resource, such as `dns topnetio.com`.
    pub resource: String,
    /// A one-line description of the difference. Never a secret value.
    pub summary: String,
}

impl Change {
    /// A change to `resource`.
    pub fn new(action: Action, resource: impl Into<String>, summary: impl Into<String>) -> Self {
        Self {
            action,
            resource: resource.into(),
            summary: summary.into(),
        }
    }
}

/// The kind of a [`Change`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[non_exhaustive]
pub enum Action {
    /// The resource will be created.
    Create,
    /// The resource exists and will be changed.
    Update,
    /// The resource will be removed.
    Delete,
}

/// What an [`IngressApplier`] works from.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct IngressInput<'a> {
    /// The ingress, with its checked settings.
    pub ingress: &'a Ingress,
    /// The compiled files for its host, including the provider's own.
    pub files: &'a HostOutput,
    /// Every reference in [`Ingress::secrets`], resolved.
    pub secrets: &'a Secrets,
}

impl<'a> IngressInput<'a> {
    /// The input for one ingress.
    pub fn new(ingress: &'a Ingress, files: &'a HostOutput, secrets: &'a Secrets) -> Self {
        Self {
            ingress,
            files,
            secrets,
        }
    }
}

/// Makes an ingress provider's remote state (routing, DNS, certificates…)
/// match the compiled files. The API-calling side of a
/// [`crate::provider::IngressProvider`] with the same name.
pub trait IngressApplier: Send + Sync {
    /// The provider name this applies, such as `cloudflare-tunnel`.
    fn provider(&self) -> &str;

    /// Compares the remote state with `input` and lists the changes, without
    /// making any.
    fn plan(&self, input: &IngressInput<'_>) -> Result<Vec<Change>, ProviderError>;

    /// Makes the changes [`plan`](Self::plan) would list, and returns the ones
    /// it made. Running it again with the same input changes nothing.
    fn apply(&self, input: &IngressInput<'_>) -> Result<Vec<Change>, ProviderError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_values_never_print() {
        let v = SecretValue::new("hunter2".to_owned());
        assert_eq!(format!("{v:?}"), "SecretValue(<redacted>)");
        assert_eq!(v.expose(), "hunter2");
    }

    #[test]
    fn provider_errors_keep_their_source() {
        let io = std::io::Error::other("refused");
        let e = ProviderError::new("cannot reach vps1").with_source(io);
        assert_eq!(e.to_string(), "cannot reach vps1");
        assert_eq!(e.source().unwrap().to_string(), "refused");
    }
}
