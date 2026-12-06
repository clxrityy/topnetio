//! `topnet init`: write a starter estate.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// The starter files, relative to the estate directory.
const FILES: &[(&str, &str)] = &[
    ("topnet.toml", include_str!("../templates/topnet.toml")),
    (
        "projects/hello.toml",
        include_str!("../templates/projects/hello.toml"),
    ),
];

/// Writes the starter estate into `dir`, refusing to overwrite any file.
/// Returns the paths written.
pub fn write(dir: &Path) -> Result<Vec<PathBuf>> {
    let existing: Vec<PathBuf> = FILES
        .iter()
        .map(|(rel, _)| dir.join(rel))
        .filter(|p| p.exists())
        .collect();
    if !existing.is_empty() {
        let names: Vec<String> = existing.iter().map(|p| p.display().to_string()).collect();
        bail!("not overwriting {}", names.join(", "));
    }

    let mut written = Vec::new();
    for (rel, contents) in FILES {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .with_context(|| format!("cannot create {}", path.display()))?;
        file.write_all(contents.as_bytes())
            .with_context(|| format!("cannot write {}", path.display()))?;
        written.push(path);
    }
    Ok(written)
}

/// Prints what was written and what to do next.
pub fn report(dir: &Path, written: &[PathBuf]) -> io::Result<()> {
    let mut out = io::stdout().lock();
    for path in written {
        writeln!(out, "created {}", path.display())?;
    }
    let config = dir.join("topnet.toml");
    writeln!(out)?;
    writeln!(out, "Next:")?;
    writeln!(
        out,
        "  1. Edit {} (your host, Cloudflare account and token reference).",
        config.display()
    )?;
    writeln!(
        out,
        "  2. Describe your services in {}.",
        dir.join("projects").display()
    )?;
    writeln!(out, "  3. topnet -c {} validate", config.display())?;
    writeln!(out, "  4. topnet -c {} render", config.display())
}
