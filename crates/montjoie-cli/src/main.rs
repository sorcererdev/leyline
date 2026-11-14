//! The `montjoie` binary: `defs` and `show`.

mod defs;
mod render;
mod show;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use montjoie_history::{CommitId, DefAt, IndexSummary, Repo, defs_at, index_tree};
use montjoie_store::SqliteStore;

#[derive(Parser)]
#[command(
    name = "montjoie",
    version,
    about = "Definitions with content-based identity"
)]
struct Cli {
    /// Find the repository starting from DIR instead of the current directory.
    #[arg(short = 'C', value_name = "DIR", global = true)]
    dir: Option<PathBuf>,
    /// Use this store file instead of `montjoie/store.db` in the git directory.
    #[arg(long, value_name = "PATH", global = true)]
    store: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the definitions at a revision.
    Defs {
        /// Only definitions in this file or under this directory, relative to the
        /// directory the command runs from (`-C DIR`, or the current directory).
        path: Option<String>,
        /// The revision to read.
        #[arg(long, default_value = "HEAD")]
        at: String,
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
    /// Show one definition: its fields and normalised text.
    Show {
        /// An address, a name, or a hex prefix (6 or more) of a shape or skeleton.
        target: String,
        /// The revision to read.
        #[arg(long, default_value = "HEAD")]
        at: String,
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
}

/// What a command reports besides its output.
pub struct Failure {
    pub code: u8,
    pub message: String,
}

impl Failure {
    /// Exit code 1 with `montjoie: ` and the error's text, made safe by [`render::clean`].
    fn error(e: impl std::fmt::Display) -> Failure {
        Failure {
            code: 1,
            message: format!("montjoie: {}", render::clean(&e.to_string())),
        }
    }
}

impl<E: std::fmt::Display> From<E> for Failure {
    fn from(e: E) -> Failure {
        Failure::error(e)
    }
}

/// A repository with its commit's definitions, indexed.
pub struct Indexed {
    /// The directory the command runs from: `-C DIR`, or the current directory.
    pub start: PathBuf,
    pub repo: Repo,
    pub commit: CommitId,
    pub defs: Vec<DefAt>,
    pub summary: IndexSummary,
}

fn load(dir: Option<PathBuf>, store: Option<PathBuf>, rev: &str) -> Result<Indexed, Failure> {
    let start = dir
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let repo = Repo::discover(&start)?;
    let commit = repo.resolve(rev)?;
    let store_path = store.unwrap_or_else(|| repo.default_store_path());
    let languages: Vec<(&str, u32)> = montjoie_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version))
        .collect();
    let mut store = SqliteStore::open(&store_path, &languages)?;
    let summary = index_tree(&repo, &mut store, &commit)?;
    eprintln!(
        "indexed {} files ({} parsed, {} cached); skipped {} large, {} with non-UTF-8 paths, \
         {} symlinks, {} submodules",
        summary.files,
        summary.parsed,
        summary.cached,
        summary.skipped_large,
        summary.skipped_non_utf8,
        summary.skipped_symlinks,
        summary.skipped_submodules,
    );
    let defs = defs_at(&repo, &store, &commit)?;
    Ok(Indexed {
        start,
        repo,
        commit,
        defs,
        summary,
    })
}

fn run(cli: Cli) -> Result<String, Failure> {
    match cli.command {
        Command::Defs { path, at, json } => {
            defs::run(load(cli.dir, cli.store, &at)?, path.as_deref(), json)
        }
        Command::Show { target, at, json } => {
            show::run(load(cli.dir, cli.store, &at)?, &target, json)
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(out) => {
            let mut stdout = std::io::stdout().lock();
            match stdout
                .write_all(out.as_bytes())
                .and_then(|()| stdout.flush())
            {
                Ok(()) => ExitCode::SUCCESS,
                // A reader that stops early (`| head -1`) is not an error worth a message.
                Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!(
                        "{}",
                        Failure::error(format!("cannot write output: {e}")).message
                    );
                    ExitCode::FAILURE
                }
            }
        }
        Err(f) => {
            eprintln!("{}", f.message);
            ExitCode::from(f.code)
        }
    }
}
