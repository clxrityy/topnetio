//! `topnet render`: write the compiled estate to a directory.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write as _;
use std::path::{Component, Path};

use anyhow::{Context, Result, bail};
use topnet_core::Estate;
use topnet_core::compile::{self, File};

/// Marks a directory as render output, so it may be replaced.
pub const MARKER: &str = ".topnet-render";

/// Limits what is written.
pub struct Filter<'a> {
    /// Only this host.
    pub host: Option<&'a str>,
    /// Only this project. The host stack and tunnel files are always written.
    pub project: Option<&'a str>,
}

/// Compiles the estate and writes each selected host to `out/<host>/`,
/// replacing what a previous render wrote there. Returns the number of files
/// written per host.
pub fn write(estate: &Estate, out: &Path, filter: &Filter<'_>) -> Result<BTreeMap<String, usize>> {
    if let Some(host) = filter.host
        && !estate.hosts.contains_key(host)
    {
        bail!("unknown host `{host}`");
    }
    if let Some(project) = filter.project {
        match estate.projects.get(project) {
            None => bail!("unknown project `{project}`"),
            Some(p) if filter.host.is_some_and(|h| h != p.host) => {
                bail!("project `{project}` runs on host `{}`", p.host)
            }
            Some(_) => {}
        }
    }

    prepare(out)?;
    let rendered = compile::compile(estate);
    let mut written = BTreeMap::new();
    for (host, output) in &rendered.hosts {
        if filter.host.is_some_and(|h| h != host) {
            continue;
        }
        let dir = out.join(host);
        if dir.exists() {
            fs::remove_dir_all(&dir).with_context(|| format!("remove {}", dir.display()))?;
        }
        fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;

        let mut n = 0;
        for (path, file) in &output.files {
            if let Some(project) = filter.project
                && !is_shared(path)
                && !path.starts_with(project)
            {
                continue;
            }
            write_file(&dir.join(path), file)?;
            n += 1;
        }
        written.insert(host.clone(), n);
    }
    Ok(written)
}

/// Host-wide files, written whatever `--project` says.
fn is_shared(path: &Path) -> bool {
    matches!(
        path.components().next(),
        Some(Component::Normal(first)) if first.to_string_lossy().starts_with('_')
    )
}

/// Creates `out`, or checks that an existing `out` is ours to overwrite.
fn prepare(out: &Path) -> Result<()> {
    let marker = out.join(MARKER);
    if out.exists() {
        let empty = fs::read_dir(out)
            .with_context(|| format!("read {}", out.display()))?
            .next()
            .is_none();
        if !empty && !marker.exists() {
            bail!(
                "{} already has files that topnet did not render (there is no `{MARKER}` file); \
                 choose another --out",
                out.display()
            );
        }
    }
    fs::create_dir_all(out).with_context(|| format!("create {}", out.display()))?;
    fs::write(
        &marker,
        "Written by `topnet render`. Directories here are replaced on each render.\n",
    )
    .with_context(|| format!("write {}", marker.display()))?;
    Ok(())
}

fn write_file(path: &Path, file: &File) -> Result<()> {
    let parent = path.parent().expect("files live in a directory");
    create_dir(parent, file.is_secret())?;
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(file.mode);
    }
    let mut handle = options
        .open(path)
        .with_context(|| format!("create {}", path.display()))?;
    handle
        .write_all(file.contents.as_bytes())
        .with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

/// Creates `dir` and its parents. A directory holding secrets is `0700`.
fn create_dir(dir: &Path, private: bool) -> Result<()> {
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
            .with_context(|| format!("restrict {}", dir.display()))?;
    }
    #[cfg(not(unix))]
    let _ = private;
    Ok(())
}
