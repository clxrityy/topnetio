//! `topnet-site`: builds topnetio.com from `docs/`.
//!
//! ```sh
//! topnet-site build                    # docs/ -> target/site
//! topnet-site build --out /tmp/site
//! ```
//!
//! Pages and their order come from `docs/SUMMARY.md`. The page template and
//! static files come from `site/`. Fenced blocks tagged `include <path>` inline
//! a repository file, and `render <estate dir> <host>/<file>` inlines what
//! `topnet render` produces for an example estate, so examples never drift
//! from the compiler.

mod estates;
mod highlight;
mod markdown;
mod site;
mod summary;

use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::{Result, bail};

const USAGE: &str = "usage: topnet-site build [--repo DIR] [--out DIR]";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("build") => {}
        Some("-h" | "--help") | None => {
            println!("{USAGE}");
            return Ok(());
        }
        Some(other) => bail!("unknown command `{other}`\n{USAGE}"),
    }
    let mut repo = PathBuf::from(".");
    let mut out = None;
    while let Some(arg) = args.next() {
        let value = args.next();
        match (arg.as_str(), value) {
            ("--repo", Some(v)) => repo = v.into(),
            ("--out", Some(v)) => out = Some(PathBuf::from(v)),
            _ => bail!("unexpected argument `{arg}`\n{USAGE}"),
        }
    }
    let mut opts = site::Options::for_repo(&repo);
    if let Some(out) = out {
        opts.out = out;
    }
    let pages = site::build(&opts)?;
    println!("built {pages} pages -> {}", opts.out.display());
    Ok(())
}
