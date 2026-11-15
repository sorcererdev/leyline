//! The `montjoie` binary: `defs` and `show`.

mod defs;
mod render;
mod show;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use montjoie_history::{
    CommitId, DefAt, Error, IgnoreSet, IndexSummary, Options, Repo, defs_at, index_tree,
};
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
    /// Leave out the paths this file matches, in gitignore syntax, instead of those
    /// `.montjoie/ignore` at the root of the working tree matches.
    #[arg(long, value_name = "PATH", global = true)]
    ignore_file: Option<PathBuf>,
    /// Fail when one file takes longer than this to analyse; 0 is no limit.
    #[arg(long, value_name = "SECONDS", global = true, default_value_t = 10.0,
          value_parser = parse_budget)]
    file_budget: f64,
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

/// A number of seconds, finite and not negative.
fn parse_budget(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= 0.0 => Ok(v),
        _ => Err("expected a number of seconds, 0 or more".to_string()),
    }
}

/// The ignore set at `path`, which is named as given in an error.
fn read_ignore(path: &Path) -> Result<IgnoreSet, Error> {
    let shown = path.display().to_string();
    let text = std::fs::read_to_string(path)
        .map_err(|e| Error::IgnoreFile(shown.clone(), e.to_string()))?;
    IgnoreSet::parse(&text).map_err(|e| match e {
        Error::IgnoreFile(_, why) => Error::IgnoreFile(shown, why),
        e => e,
    })
}

/// The indexing options: `--ignore-file`, else `.montjoie/ignore` at the root of the
/// working tree when there is one; and `--file-budget`, where 0 is no limit.
fn options(repo: &Repo, ignore_file: Option<&Path>, file_budget: f64) -> Result<Options, Error> {
    let ignore = match ignore_file {
        Some(path) => read_ignore(path)?,
        None => match repo.work_dir().map(|w| w.join(".montjoie").join("ignore")) {
            Some(path) if path.exists() => read_ignore(&path)?,
            _ => IgnoreSet::empty(),
        },
    };
    let file_budget_seconds = if file_budget == 0.0 {
        f64::INFINITY
    } else {
        file_budget
    };
    Ok(Options {
        ignore,
        file_budget_seconds,
    })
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

fn load(cli: &Cli, rev: &str) -> Result<Indexed, Failure> {
    let start = cli
        .dir
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let repo = Repo::discover(&start)?;
    let commit = repo.resolve(rev)?;
    let options = options(&repo, cli.ignore_file.as_deref(), cli.file_budget)?;
    let store_path = cli
        .store
        .clone()
        .unwrap_or_else(|| repo.default_store_path());
    let languages: Vec<(&str, u32)> = montjoie_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version))
        .collect();
    let mut store = SqliteStore::open(&store_path, &languages)?;
    let summary = index_tree(&repo, &mut store, &commit, &options)?;
    eprintln!(
        "indexed {} files ({} parsed, {} cached); skipped {} large, {} with non-UTF-8 paths, \
         {} symlinks, {} submodules, {} ignored",
        summary.files,
        summary.parsed,
        summary.cached,
        summary.skipped_large,
        summary.skipped_non_utf8,
        summary.skipped_symlinks,
        summary.skipped_submodules,
        summary.skipped_ignored,
    );
    let defs = defs_at(&repo, &store, &commit, &options)?;
    Ok(Indexed {
        start,
        repo,
        commit,
        defs,
        summary,
    })
}

fn run(cli: Cli) -> Result<String, Failure> {
    match &cli.command {
        Command::Defs { path, at, json } => defs::run(load(&cli, at)?, path.as_deref(), *json),
        Command::Show { target, at, json } => show::run(load(&cli, at)?, target, *json),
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
