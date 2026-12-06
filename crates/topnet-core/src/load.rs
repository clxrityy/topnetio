//! Loading an estate: read the root, expand `include`, parse projects, validate.
//!
//! Core performs no IO itself. Callers pass a [`Files`] implementation: the CLI
//! reads the real filesystem, and tests use [`MemFiles`].

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::diag::Diagnostic;
use crate::model::Estate;
use crate::provider::Registry;
use crate::raw::{RawEstate, RawProject};
use crate::validate::validate;

/// Read access to config files.
pub trait Files {
    /// Reads a whole file as UTF-8.
    fn read_to_string(&self, path: &Path) -> io::Result<String>;

    /// Lists the files directly inside `dir` (not subdirectories). An empty
    /// `dir` means the current directory. Returned paths are `dir` joined with
    /// each file name.
    fn list_dir(&self, dir: &Path) -> io::Result<Vec<PathBuf>>;
}

/// An in-memory [`Files`], for tests.
#[derive(Debug, Clone, Default)]
pub struct MemFiles {
    files: BTreeMap<PathBuf, String>,
}

impl MemFiles {
    /// An empty set of files.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a file.
    #[must_use]
    pub fn with(mut self, path: impl Into<PathBuf>, contents: impl Into<String>) -> Self {
        self.files.insert(path.into(), contents.into());
        self
    }
}

impl Files for MemFiles {
    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        self.files
            .get(path)
            .cloned()
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    }

    fn list_dir(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        if !self.files.keys().any(|p| p.starts_with(dir)) {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        Ok(self
            .files
            .keys()
            .filter(|p| p.parent() == Some(dir))
            .cloned()
            .collect())
    }
}

/// The result of [`load`]: the estate if it is valid, plus every diagnostic.
#[derive(Debug, Clone)]
pub struct Loaded {
    /// The validated estate. `None` when there is at least one error.
    pub estate: Option<Estate>,
    /// All errors and warnings, in the order they were found.
    pub diagnostics: Vec<Diagnostic>,
}

impl Loaded {
    /// The number of errors.
    pub fn errors(&self) -> usize {
        self.diagnostics.iter().filter(|d| d.is_error()).count()
    }

    /// The number of warnings.
    pub fn warnings(&self) -> usize {
        self.diagnostics.len() - self.errors()
    }
}

/// Loads and validates the estate whose root config is at `root`, with the
/// built-in providers ([`Registry::builtin()`]).
pub fn load(root: &Path, files: &dyn Files) -> Loaded {
    load_with(root, files, &Registry::builtin())
}

/// Loads and validates the estate whose root config is at `root`. Provider
/// names in `[secrets]` and `[ingress.*]` are looked up in `registry`.
pub fn load_with(root: &Path, files: &dyn Files, registry: &Registry) -> Loaded {
    let mut diagnostics = Vec::new();
    let Some(raw) = parse_file::<RawEstate>(root, files, &mut diagnostics) else {
        return Loaded {
            estate: None,
            diagnostics,
        };
    };

    let base = root.parent().unwrap_or(Path::new(""));
    let paths = expand_includes(root, base, &raw.include, files, &mut diagnostics);
    let projects: Vec<(PathBuf, RawProject)> = paths
        .into_iter()
        .filter_map(|path| {
            parse_file::<RawProject>(&path, files, &mut diagnostics).map(|p| (path, p))
        })
        .collect();

    let estate = validate(root, raw, projects, registry, &mut diagnostics);
    let estate = estate.filter(|_| !diagnostics.iter().any(Diagnostic::is_error));
    Loaded {
        estate,
        diagnostics,
    }
}

fn parse_file<T: DeserializeOwned>(
    path: &Path,
    files: &dyn Files,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<T> {
    let text = match files.read_to_string(path) {
        Ok(text) => text,
        Err(e) => {
            diagnostics.push(Diagnostic::error(
                path,
                "",
                format!("cannot read file: {e}"),
            ));
            return None;
        }
    };
    match toml::from_str(&text) {
        Ok(value) => Some(value),
        Err(e) => {
            // Report the position and message only. toml's own Display quotes the
            // offending source line, which could contain a secret.
            let message = e.message().trim();
            let message = match e.span() {
                Some(span) => {
                    let (line, column) = line_col(&text, span.start);
                    format!("line {line}, column {column}: {message}")
                }
                None => message.to_owned(),
            };
            diagnostics.push(Diagnostic::error(path, "", message));
            None
        }
    }
}

fn line_col(text: &str, offset: usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;
    (line, column)
}

fn expand_includes(
    root: &Path,
    base: &Path,
    patterns: &[String],
    files: &dyn Files,
    diagnostics: &mut Vec<Diagnostic>,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let push = |path: PathBuf, out: &mut Vec<PathBuf>| {
        if path != root && !out.contains(&path) {
            out.push(path);
        }
    };

    for (i, pattern) in patterns.iter().enumerate() {
        let key = format!("include[{i}]");
        let rel = Path::new(pattern);
        let dir = rel.parent().unwrap_or(Path::new(""));
        let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or("");

        if dir.to_string_lossy().contains('*') {
            diagnostics.push(Diagnostic::error(
                root,
                key,
                format!("`{pattern}`: `*` is only supported in the file name, not in directories"),
            ));
            continue;
        }
        if !name.contains('*') {
            push(base.join(rel), &mut out);
            continue;
        }

        let dir = base.join(dir);
        match files.list_dir(&dir) {
            Ok(entries) => {
                let mut matches: Vec<PathBuf> = entries
                    .into_iter()
                    .map(|p| p.strip_prefix(".").map(Path::to_path_buf).unwrap_or(p))
                    .filter(|p| {
                        p.file_name()
                            .and_then(|f| f.to_str())
                            .is_some_and(|f| wildcard_match(name, f))
                    })
                    .collect();
                matches.sort();
                if matches.is_empty() {
                    diagnostics.push(Diagnostic::warning(
                        root,
                        key,
                        format!("`{pattern}` matches no files"),
                    ));
                }
                for path in matches {
                    push(path, &mut out);
                }
            }
            Err(e) => diagnostics.push(Diagnostic::error(
                root,
                key,
                format!("cannot list `{}`: {e}", dir.display()),
            )),
        }
    }
    out
}

/// Matches `text` against `pattern`, where `*` matches any run of characters.
fn wildcard_match(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if let Some((sp, st)) = star {
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{MemFiles, expand_includes, load, wildcard_match};

    #[test]
    fn wildcards() {
        assert!(wildcard_match("*.toml", "a.toml"));
        assert!(wildcard_match("*", "anything"));
        assert!(wildcard_match("web-*.toml", "web-1.toml"));
        assert!(!wildcard_match("*.toml", "a.yaml"));
        assert!(!wildcard_match("web-*.toml", "api-1.toml"));
    }

    #[test]
    fn expands_relative_to_the_root_sorted_without_the_root_itself() {
        let files = MemFiles::new()
            .with("estate/topnet.toml", "")
            .with("estate/b.toml", "")
            .with("estate/a.toml", "")
            .with("estate/notes.md", "")
            .with("estate/projects/c.toml", "");
        let root = Path::new("estate/topnet.toml");
        let mut diags = Vec::new();
        let paths = expand_includes(
            root,
            Path::new("estate"),
            &["*.toml".into(), "projects/c.toml".into(), "a.toml".into()],
            &files,
            &mut diags,
        );
        assert!(diags.is_empty(), "{diags:?}");
        let expected: Vec<PathBuf> = ["estate/a.toml", "estate/b.toml", "estate/projects/c.toml"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(paths, expected);
    }

    #[test]
    fn rejects_wildcard_directories_and_warns_on_empty_matches() {
        let files = MemFiles::new()
            .with("topnet.toml", "")
            .with("projects/x.yaml", "");
        let mut diags = Vec::new();
        let paths = expand_includes(
            Path::new("topnet.toml"),
            Path::new(""),
            &["*/x.toml".into(), "projects/*.toml".into()],
            &files,
            &mut diags,
        );
        assert!(paths.is_empty());
        assert!(
            diags[0].is_error() && diags[0].message.contains("only supported in the file name")
        );
        assert!(!diags[1].is_error() && diags[1].message.contains("matches no files"));
    }

    #[test]
    fn reports_toml_syntax_errors_with_line_and_column() {
        let files = MemFiles::new().with("topnet.toml", "version = 1\nhosts = [\n");
        let loaded = load(Path::new("topnet.toml"), &files);
        assert!(loaded.estate.is_none());
        let message = &loaded.diagnostics[0].message;
        assert!(message.starts_with("line "), "{message}");
    }

    #[test]
    fn reports_a_missing_included_file() {
        let files =
            MemFiles::new().with("topnet.toml", "version = 1\ninclude = [\"missing.toml\"]\n");
        let loaded = load(Path::new("topnet.toml"), &files);
        assert!(loaded.estate.is_none());
        let d = &loaded.diagnostics[0];
        assert_eq!(d.file, Path::new("missing.toml"));
        assert!(d.message.contains("cannot read file"), "{}", d.message);
    }
}
