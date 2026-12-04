//! Problems found while loading and validating an estate.

use std::fmt;
use std::path::{Path, PathBuf};

/// How serious a diagnostic is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// The estate cannot be used until this is fixed.
    Error,
    /// The estate is usable, but something is likely wrong or fragile.
    Warning,
}

/// One problem in the config, located by file and TOML key path.
///
/// Displays as, for example,
/// `error: projects/demo.toml: services.web.routes[0].port: unknown port "web"`,
/// followed by an indented `help:` line when there is a suggested fix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Whether this blocks the estate from being used.
    pub severity: Severity,
    /// The file the problem is in.
    pub file: PathBuf,
    /// The TOML key path, such as `services.web.routes[0].port`. Empty when the
    /// problem is about the file as a whole.
    pub key_path: String,
    /// What is wrong.
    pub message: String,
    /// How to fix it, when there is a clear suggestion.
    pub help: Option<String>,
}

impl Diagnostic {
    /// An error at `file` / `key_path`.
    pub fn error(file: &Path, key_path: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, file, key_path, message)
    }

    /// A warning at `file` / `key_path`.
    pub fn warning(file: &Path, key_path: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, file, key_path, message)
    }

    /// Adds a suggested fix.
    #[must_use]
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Whether this is an error (as opposed to a warning).
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    fn new(
        severity: Severity,
        file: &Path,
        key_path: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            file: file.to_path_buf(),
            key_path: key_path.into(),
            message: message.into(),
            help: None,
        }
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{severity}: {}", self.file.display())?;
        if !self.key_path.is_empty() {
            write!(f, ": {}", self.key_path)?;
        }
        write!(f, ": {}", self.message)?;
        if let Some(help) = &self.help {
            write!(f, "\n  help: {help}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::Diagnostic;

    #[test]
    fn displays_file_key_message_and_help() {
        let d = Diagnostic::error(Path::new("p.toml"), "services.web.image", "bad image")
            .with_help("use docker.io/library/nginx");
        assert_eq!(
            d.to_string(),
            "error: p.toml: services.web.image: bad image\n  help: use docker.io/library/nginx"
        );
    }

    #[test]
    fn omits_an_empty_key_path() {
        let d = Diagnostic::warning(Path::new("p.toml"), "", "empty");
        assert_eq!(d.to_string(), "warning: p.toml: empty");
    }
}
