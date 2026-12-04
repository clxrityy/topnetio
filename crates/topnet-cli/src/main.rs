//! `topnet`: declare a network topology, then plan and apply it.

use std::path::PathBuf;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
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

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("topnet=info")),
        )
        .with_writer(std::io::stderr)
        .init();

    let cli = Cli::parse();
    tracing::debug!(
        config = %cli.config.display(),
        schema = topnet_core::SCHEMA_VERSION,
        "starting"
    );

    let name = match cli.command {
        Command::Validate => "validate",
        Command::Render => "render",
        Command::Plan => "plan",
        Command::Apply { .. } => "apply",
        Command::Destroy { .. } => "destroy",
        Command::Doctor => "doctor",
        Command::Status => "status",
    };
    bail!("`topnet {name}` is not implemented yet")
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::Cli;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }
}
