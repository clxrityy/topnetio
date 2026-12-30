//! 1Password, through the `op` CLI.
//!
//! Each reference is read with `op read --no-newline <reference>`, so any way
//! `op` can sign in works: the desktop app integration, `op signin`, or a
//! service account through `OP_SERVICE_ACCOUNT_TOKEN` (the usual choice in
//! CI).

use std::ffi::OsString;
use std::process::{Command, Stdio};

use topnet_core::SecretRef;
use topnet_core::apply::{ProviderError, SecretResolver, SecretValue, Secrets};
use zeroize::Zeroizing;

/// Reads `op://` references with the 1Password CLI.
#[derive(Debug, Clone)]
pub struct OpResolver {
    program: OsString,
    account: Option<String>,
}

impl Default for OpResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl OpResolver {
    /// A resolver that runs `op` from `PATH`, with its default account.
    pub fn new() -> Self {
        Self {
            program: "op".into(),
            account: None,
        }
    }

    /// Runs this program instead of `op` from `PATH`.
    #[must_use]
    pub fn program(mut self, program: impl Into<OsString>) -> Self {
        self.program = program.into();
        self
    }

    /// Uses this 1Password account (`op --account`), for people signed in to
    /// several.
    #[must_use]
    pub fn account(mut self, account: impl Into<String>) -> Self {
        self.account = Some(account.into());
        self
    }

    fn read(&self, reference: &SecretRef) -> Result<SecretValue, ProviderError> {
        let mut command = Command::new(&self.program);
        command.arg("read").arg("--no-newline");
        if let Some(account) = &self.account {
            command.arg("--account").arg(account);
        }
        let output = command
            .arg(reference.as_str())
            .stdin(Stdio::null())
            .output()
            .map_err(|e| {
                ProviderError::new(format!(
                    "cannot run `{}`; is the 1Password CLI installed?",
                    self.program.to_string_lossy()
                ))
                .with_source(e)
            })?;
        let stdout = Zeroizing::new(output.stdout);
        if !output.status.success() {
            // op's error output names the reference, never a value.
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(ProviderError::new(format!(
                "`op read {reference}` failed: {}",
                stderr.trim()
            )));
        }
        let Ok(value) = std::str::from_utf8(&stdout) else {
            return Err(ProviderError::new(format!(
                "`{reference}` is not valid UTF-8"
            )));
        };
        if value.contains(['\n', '\r']) {
            return Err(ProviderError::new(format!(
                "`{reference}` spans several lines; env files hold one line per variable"
            )));
        }
        Ok(SecretValue::new(value.to_owned()))
    }
}

impl SecretResolver for OpResolver {
    fn scheme(&self) -> &str {
        "op"
    }

    fn resolve(&self, references: &[SecretRef]) -> Result<Secrets, ProviderError> {
        let mut secrets = Secrets::new();
        for reference in references {
            if reference.scheme() != "op" {
                return Err(ProviderError::new(format!(
                    "`{reference}` is not a 1Password reference"
                )));
            }
            if !secrets.contains_key(reference) {
                let value = self.read(reference)?;
                secrets.insert(reference.clone(), value);
            }
        }
        Ok(secrets)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    use topnet_core::apply::SecretResolver;

    use super::OpResolver;

    /// A stand-in `op` that answers a few references and fails like `op` does
    /// for anything else.
    ///
    /// Written once and shared. If each test wrote its own, a process that
    /// another test starts meanwhile would inherit the open file, and Linux
    /// refuses to run a file that is open for writing ("text file busy").
    fn fake_op() -> &'static Path {
        static OP: OnceLock<PathBuf> = OnceLock::new();
        OP.get_or_init(write_fake_op)
    }

    fn write_fake_op() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("topnet-op-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("op");
        fs::write(
            &path,
            r#"#!/bin/sh
# Arguments: read --no-newline [--account A] REF
[ "$1" = read ] && [ "$2" = --no-newline ] || exit 64
if [ "$3" = --account ]; then ref="$5"; acct="$4"; else ref="$3"; acct=""; fi
case "$ref" in
  op://v/app/token) printf 's3cret%s' "$acct" ;;
  op://v/app/multi) printf 'a\nb' ;;
  *) echo "[ERROR] could not read secret '$ref': item not found" >&2; exit 1 ;;
esac
"#,
        )
        .unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn reads_references_with_op() {
        let op = OpResolver::new().program(fake_op());
        let token = "op://v/app/token".parse().unwrap();
        let secrets = op.resolve(&[token]).unwrap();
        assert_eq!(secrets.values().next().unwrap().expose(), "s3cret");

        let op = op.account("work");
        let secrets = op.resolve(&["op://v/app/token".parse().unwrap()]).unwrap();
        assert_eq!(secrets.values().next().unwrap().expose(), "s3cretwork");
    }

    #[test]
    fn reports_failures_without_values() {
        let op = OpResolver::new().program(fake_op());
        let err = op
            .resolve(&["op://v/app/missing".parse().unwrap()])
            .unwrap_err()
            .to_string();
        assert!(err.contains("item not found"), "{err}");

        let err = op
            .resolve(&["op://v/app/multi".parse().unwrap()])
            .unwrap_err()
            .to_string();
        assert!(err.contains("spans several lines"), "{err}");
        assert!(!err.contains("a\nb"), "{err}");

        let missing = OpResolver::new().program("/nonexistent/op");
        let err = missing
            .resolve(&["op://v/app/token".parse().unwrap()])
            .unwrap_err()
            .to_string();
        assert!(err.contains("is the 1Password CLI installed"), "{err}");
    }
}
