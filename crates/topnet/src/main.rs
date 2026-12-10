//! `topnet`: declare a network topology, then plan and apply it.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result};
use clap::{CommandFactory, Parser, Subcommand};
use clap_complete::Shell;
use topnet_core::{Estate, Files, Loaded};
use tracing_subscriber::EnvFilter;

mod init;
mod render;

// `about` is the package description in Cargo.toml.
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
    /// Write a starter estate (topnet.toml and one project) into a directory.
    Init {
        /// Where to write it. Existing files are never overwritten.
        #[arg(default_value = ".")]
        dir: PathBuf,
    },
    /// Parse and validate the estate config.
    Validate,
    /// Compile the estate and write the generated files for inspection.
    Render {
        /// Output directory. Each host gets a subdirectory.
        #[arg(long, default_value = ".topnet/out")]
        out: PathBuf,
    },
    /// Show what `apply` would change. Read-only. (Not available yet.)
    Plan,
    /// Apply the plan to hosts and providers. (Not available yet.)
    Apply {
        /// Skip the confirmation prompt.
        #[arg(long)]
        auto_approve: bool,
    },
    /// Remove a project's stack, routes and DNS records. (Not available yet.)
    Destroy {
        /// Also delete the project's volumes.
        #[arg(long)]
        volumes: bool,
    },
    /// Check local tools, credentials and hosts. Changes nothing. (Not available yet.)
    Doctor,
    /// Show what is running on each host. (Not available yet.)
    Status,
    /// Print a shell completion script, e.g. `topnet completions zsh > _topnet`.
    Completions {
        /// The shell to generate for.
        shell: Shell,
    },
    /// Print the man page (roff) to stdout.
    #[command(hide = true)]
    Man,
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Self::Init { .. } => "init",
            Self::Validate => "validate",
            Self::Render { .. } => "render",
            Self::Plan => "plan",
            Self::Apply { .. } => "apply",
            Self::Destroy { .. } => "destroy",
            Self::Doctor => "doctor",
            Self::Status => "status",
            Self::Completions { .. } => "completions",
            Self::Man => "man",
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
    match &cli.command {
        Command::Init { dir } => {
            let written = init::write(dir)?;
            init::report(dir, &written)?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Completions { shell } => {
            clap_complete::generate(*shell, &mut Cli::command(), "topnet", &mut io::stdout());
            Ok(ExitCode::SUCCESS)
        }
        Command::Man => {
            clap_mangen::Man::new(Cli::command()).render(&mut io::stdout())?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Validate => Ok(validate(&cli.config)),
        Command::Render { out } => {
            let loaded = topnet_core::load(&cli.config, &OsFiles);
            let Some(estate) = report(&loaded) else {
                return Ok(ExitCode::FAILURE);
            };
            let filter = render::Filter {
                host: cli.host.as_deref(),
                project: cli.project.as_deref(),
            };
            let written = render::write(estate, out, &filter)
                .with_context(|| format!("cannot render into {}", out.display()))?;
            for (host, files) in written {
                println!(
                    "rendered {host}: {} -> {}",
                    count(files, "file"),
                    out.join(&host).display()
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        other => {
            eprintln!(
                "`topnet {}` is not available yet: this release can `validate` and `render`. \
                 Follow https://topnetio.com for the release that adds it.",
                other.name()
            );
            Ok(ExitCode::from(2))
        }
    }
}

fn validate(config: &Path) -> ExitCode {
    let loaded = topnet_core::load(config, &OsFiles);
    match report(&loaded) {
        Some(estate) => {
            println!(
                "ok: {}, {}, {}, {}{}",
                count(estate.hosts.len(), "host"),
                count(estate.projects.len(), "project"),
                count(estate.service_count(), "service"),
                count(estate.route_count(), "route"),
                warnings(&loaded),
            );
            ExitCode::SUCCESS
        }
        None => ExitCode::FAILURE,
    }
}

/// Prints every diagnostic to stderr. Returns the estate if it is valid;
/// otherwise prints a failure summary.
fn report(loaded: &Loaded) -> Option<&Estate> {
    for diagnostic in &loaded.diagnostics {
        eprintln!("{diagnostic}");
    }
    if loaded.estate.is_none() {
        eprintln!(
            "failed: {}{}",
            count(loaded.errors(), "error"),
            warnings(loaded)
        );
    }
    loaded.estate.as_ref()
}

fn warnings(loaded: &Loaded) -> String {
    match loaded.warnings() {
        0 => String::new(),
        n => format!(" ({})", count(n, "warning")),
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
    fn man_page_renders() {
        let mut out = Vec::new();
        clap_mangen::Man::new(Cli::command())
            .render(&mut out)
            .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with(".ie"), "{text}");
        assert!(text.contains("validate"));
    }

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
