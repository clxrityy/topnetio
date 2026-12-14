//! Example estates, compiled once each, for the `render` directive.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use topnet_core::compile::{self, Rendered};
use topnet_core::{Files, Severity};

/// Reads config files from disk.
struct OsFiles;

impl Files for OsFiles {
    fn read_to_string(&self, path: &Path) -> io::Result<String> {
        fs::read_to_string(path)
    }

    fn list_dir(&self, dir: &Path) -> io::Result<Vec<PathBuf>> {
        let dir = if dir.as_os_str().is_empty() {
            Path::new(".")
        } else {
            dir
        };
        let mut files = Vec::new();
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_file() {
                files.push(path);
            }
        }
        Ok(files)
    }
}

/// Compiled estates, keyed by their directory relative to the repository.
pub struct Estates {
    repo: PathBuf,
    compiled: BTreeMap<String, Rendered>,
}

impl Estates {
    /// Estates are looked up under `repo`.
    pub fn new(repo: &Path) -> Self {
        Self {
            repo: repo.to_owned(),
            compiled: BTreeMap::new(),
        }
    }

    /// The contents `topnet render` writes to `<host>/<path>` for the estate
    /// in `dir` (which holds a `topnet.toml`). Fails if the estate has errors.
    pub fn file(&mut self, dir: &str, file: &str) -> Result<String> {
        if !self.compiled.contains_key(dir) {
            let rendered = self.compile(dir)?;
            self.compiled.insert(dir.to_owned(), rendered);
        }
        let rendered = &self.compiled[dir];
        let (host, path) = file
            .split_once('/')
            .ok_or_else(|| anyhow!("`{file}` should start with a host, e.g. vps1/{file}"))?;
        let output = rendered
            .hosts
            .get(host)
            .ok_or_else(|| anyhow!("{dir} has no host `{host}`"))?;
        let found = output.files.get(Path::new(path)).ok_or_else(|| {
            let names: Vec<String> = output
                .files
                .keys()
                .map(|p| p.display().to_string())
                .collect();
            anyhow!(
                "{dir} renders no `{path}` on {host}; it renders: {}",
                names.join(", ")
            )
        })?;
        Ok(found.contents.clone())
    }

    fn compile(&self, dir: &str) -> Result<Rendered> {
        let root = self.repo.join(dir).join("topnet.toml");
        let loaded = topnet_core::load(&root, &OsFiles);
        let errors: Vec<String> = loaded
            .diagnostics
            .iter()
            .filter(|d| d.severity == Severity::Error)
            .map(ToString::to_string)
            .collect();
        if !errors.is_empty() {
            bail!("{dir} does not validate:\n{}", errors.join("\n"));
        }
        let estate = loaded
            .estate
            .as_ref()
            .with_context(|| format!("{dir} did not load"))?;
        Ok(compile::compile(estate))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_files_of_the_example_estate() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut estates = Estates::new(&repo);
        let compose = estates
            .file("examples/estate", "vps1/site/compose.yaml")
            .unwrap();
        assert!(compose.contains("services:"), "{compose}");
        assert!(estates.file("examples/estate", "vps1/nope.yaml").is_err());
        assert!(estates.file("examples/estate", "nohost/x").is_err());
        assert!(estates.file("examples/missing", "vps1/x").is_err());
    }
}
