//! `topnet`: declare a network topology, then plan and apply it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use topnet_core::Files;
use tracing_subscriber::EnvFilter;

/// Declare service topologies once; plan and apply them to your hosts.
#[derive(Debug, Parser)]
#[command(name = "topnet", version, about)]
struct Cli {
    /// Path to the estate root config.
    #[arg(short, long, global = true, default_value = "topnet.toml")]
    config: PathBuf,

    /// Limit the command to one host.
    #[arg(long, global = true)]
    host: Option<String>,

    /// Limit container changes to one project.
    #[arg(long, global = true)]
    project: Option<String>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Parse and validate the estate config.
    Validate,
    /// Compile the estate and write artifacts to `.topnet/out/` for inspection.
    Render,
    /// Show what `apply` would change. Read-only.
    Plan,
    /// Apply the plan to hosts and providers.
    Apply {
        /// Skip the confirmation prompt.
        #[arg(long)]
        auto_approve: bool,
    },
    /// Remove a project's stack, routes and DNS records.
    Destroy {
        /// Also delete the project's volumes.
        #[arg(long)]
        volumes: bool,
    },
    /// Check local tools, credentials and hosts. Changes nothing.
    Doctor,
    /// Show what is running on each host.
    Status,
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Self::Validate => "validate",
            Self::Render => "render",
            Self::Plan => "plan",
            Self::Apply { .. } => "apply",
            Self::Destroy { .. } => "destroy",
            Self::Doctor => "doctor",
            Self::Status => "status",
        }
    }
}

/// Reads config files from the local filesystem.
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

fn main() -> Result<ExitCode> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("topnet=info")),
        )
        .with_writer(io::stderr)
        .init();

    let cli = Cli::parse();
    match cli.command {
        Command::Validate => Ok(validate(&cli.config)),
        other => bail!("`topnet {}` is not implemented yet", other.name()),
    }
}

fn validate(config: &Path) -> ExitCode {
    let loaded = topnet_core::load(config, &OsFiles);
    for diagnostic in &loaded.diagnostics {
        eprintln!("{diagnostic}");
    }
    let warnings = match loaded.warnings() {
        0 => String::new(),
        n => format!(" ({})", count(n, "warning")),
    };
    match &loaded.estate {
        Some(estate) => {
            println!(
                "ok: {}, {}, {}, {}{warnings}",
                count(estate.hosts.len(), "host"),
                count(estate.projects.len(), "project"),
                count(estate.service_count(), "service"),
                count(estate.route_count(), "route"),
            );
            ExitCode::SUCCESS
        }
        None => {
            eprintln!("failed: {}{warnings}", count(loaded.errors(), "error"));
            ExitCode::FAILURE
        }
    }
}

fn count(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::{Cli, count};

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn counts_are_pluralised() {
        assert_eq!(count(1, "host"), "1 host");
        assert_eq!(count(0, "route"), "0 routes");
        assert_eq!(count(3, "project"), "3 projects");
    }
}
