//! The arguments: the global options, the subcommands and what each takes.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

use crate::adapters::env::GlobalOptions;
use crate::cli::dupes;
use crate::question;

#[derive(Parser, Clone)]
#[command(
    name = "leyline",
    version,
    about = "Definitions with content-based identity"
)]
pub(crate) struct Cli {
    /// Find the repository starting from DIR instead of the current directory.
    #[arg(short = 'C', value_name = "DIR", global = true)]
    pub(crate) dir: Option<PathBuf>,
    /// Use this store file instead of `leyline/store.db` in the git directory. PATH
    /// is relative to the current directory, not to `-C DIR`.
    #[arg(long, value_name = "PATH", global = true)]
    pub(crate) store: Option<PathBuf>,
    /// Leave out the paths this file matches, in gitignore syntax, instead of those
    /// `.leyline/ignore` at the root of the working tree matches. PATH is relative to
    /// the current directory, not to `-C DIR`.
    #[arg(long, value_name = "PATH", global = true)]
    pub(crate) ignore_file: Option<PathBuf>,
    /// Fail when one file takes longer than this to analyse; 0 is no limit.
    #[arg(long, value_name = "SECONDS", global = true, default_value_t = 10.0,
          value_parser = parse_budget)]
    pub(crate) file_budget: f64,
    #[command(subcommand)]
    pub(crate) command: Command,
}

impl Cli {
    /// The four global options, as the environment a command runs in takes them.
    pub(crate) fn global_options(&self) -> GlobalOptions {
        GlobalOptions {
            dir: self.dir.clone(),
            store: self.store.clone(),
            ignore_file: self.ignore_file.clone(),
            file_budget: self.file_budget,
        }
    }
}

#[derive(Subcommand, Clone)]
pub(crate) enum Command {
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
    /// Show one definition: its fields and normalised text, and what it uses and what
    /// uses it when the dependency half of the revision is stored.
    Show {
        /// An address, a name, or a hex prefix (6 or more) of a shape or skeleton.
        target: String,
        /// The revision to read.
        #[arg(long, default_value = "HEAD")]
        at: String,
        /// Write JSON.
        #[arg(long)]
        json: bool,
        /// Run the indexer when the dependency half of the revision is not stored.
        #[arg(long)]
        deps: bool,
        /// Stop the indexer after this many seconds, a whole number of 1 or more.
        #[arg(long, value_name = "SECONDS", default_value_t = 600,
              value_parser = clap::value_parser!(u64).range(1..))]
        indexer_budget: u64,
    },
    /// Index the history reachable from some revisions, so lineages can be read.
    Index {
        /// The revisions whose history to index; `HEAD` when none.
        #[arg(value_name = "REV")]
        revs: Vec<String>,
        /// Write JSON.
        #[arg(long)]
        json: bool,
        /// Also run the dependency half for the revisions themselves (not their
        /// history).
        #[arg(long)]
        deps: bool,
        /// Forget the indexer's failures remembered for the revisions' trees, and run
        /// it again.
        #[arg(long, requires = "deps")]
        retry: bool,
        /// Stop the indexer after this many seconds, a whole number of 1 or more.
        #[arg(long, value_name = "SECONDS", default_value_t = 600,
              value_parser = clap::value_parser!(u64).range(1..))]
        indexer_budget: u64,
    },
    /// Show the events in the life of one definition: edits, renames, moves.
    Lineage {
        /// An address, a name, or a hex prefix (6 or more) of a shape or skeleton.
        target: String,
        /// The revision to read.
        #[arg(long, default_value = "HEAD")]
        at: String,
        /// Also show the `references updated`, `members changed` and `moved with its
        /// container` events that rest on no guess (those that do are always shown).
        #[arg(long)]
        all: bool,
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
    /// Compare two revisions: what was added, removed, changed, reordered or moved, and
    /// what changed through a dependency.
    Diff {
        /// The revision to compare from.
        a: String,
        /// The revision to compare to.
        #[arg(default_value = "HEAD")]
        b: String,
        /// Also list the definitions whose references alone were updated and whose
        /// pairing rests on no guess (those that rest on one are always listed).
        #[arg(long)]
        all: bool,
        /// Write JSON.
        #[arg(long)]
        json: bool,
        /// Do not look for changes through a dependency: the indexer is not run.
        #[arg(long)]
        no_deps: bool,
        /// Stop the indexer after this many seconds, a whole number of 1 or more.
        #[arg(long, value_name = "SECONDS", default_value_t = 600,
              value_parser = clap::value_parser!(u64).range(1..))]
        indexer_budget: u64,
    },
    /// List copies and near copies of definitions at a revision.
    Dupes {
        /// Only families with a member in this file or under this directory, relative
        /// to the directory the command runs from (`-C DIR`, or the current directory).
        path: Option<String>,
        /// The revision to read.
        #[arg(long, default_value = "HEAD")]
        at: String,
        /// The loosest level reported.
        #[arg(long, value_enum, default_value = "alike")]
        level: dupes::LevelArg,
        /// Also report the parts of data and prose languages, which are left out
        /// otherwise.
        #[arg(long)]
        data: bool,
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the definitions that use one: those that write a name resolved to it, with
    /// the places that write its name and were not settled.
    Users {
        /// An address or a name.
        target: String,
        /// Only uses in this file or under this directory, relative to the directory the
        /// command runs from (`-C DIR`, or the current directory).
        path: Option<String>,
        #[command(flatten)]
        asked: QuestionArgs,
    },
    /// List the definitions one uses: those its names are resolved to, with the names it
    /// writes that were not settled.
    Uses {
        /// An address or a name.
        target: String,
        #[command(flatten)]
        asked: QuestionArgs,
    },
    /// Say whether one definition reaches another through the definitions each uses, and
    /// by which chain.
    Reach {
        /// An address or a name: where the chain starts.
        a: String,
        /// An address or a name: where the chain ends.
        b: String,
        #[command(flatten)]
        asked: QuestionArgs,
    },
    /// List the definitions that were added, removed, changed, reordered or moved between
    /// two revisions, and how each changed. With no revision, between HEAD and the
    /// working folder (`HEAD WORKTREE`).
    Changed {
        /// The revision to compare from.
        #[arg(requires = "b")]
        a: Option<String>,
        /// The revision to compare to.
        b: Option<String>,
        /// Only definitions whose file, at either revision, is this file or under this
        /// directory, relative to the directory the command runs from (`-C DIR`, or the
        /// current directory).
        path: Option<String>,
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
    /// Draw what changed between two revisions as a map: a page to open in a browser, and
    /// its description. With no revision, between HEAD and the working folder
    /// (`HEAD WORKTREE`).
    City {
        /// The revision to compare from.
        #[arg(requires = "b")]
        a: Option<String>,
        /// The revision to compare to.
        b: Option<String>,
        /// Only definitions whose file, at either revision, is this file or under this
        /// directory, relative to the directory the command runs from (`-C DIR`, or the
        /// current directory).
        path: Option<String>,
        /// Write the page and its description in this directory, relative to the current
        /// directory, instead of in `city` beside the store file.
        #[arg(long, value_name = "DIR", conflicts_with = "json")]
        out: Option<PathBuf>,
        /// Write the description on stdout and no file.
        #[arg(long)]
        json: bool,
        /// Also say what uses what changed, directly or through others: the indexer may
        /// run.
        #[arg(long)]
        deps: bool,
        /// Stop the indexer after this many seconds, a whole number of 1 or more.
        #[arg(long, value_name = "SECONDS", default_value_t = 600,
              value_parser = clap::value_parser!(u64).range(1..))]
        indexer_budget: u64,
        /// Leave the code of each change out of the description and the page.
        #[arg(long, conflicts_with = "code_limit")]
        no_code: bool,
        /// Fail when the code is more than this many bytes of line text, a whole number
        /// of 1 or more.
        #[arg(long, value_name = "BYTES", default_value_t = 2_000_000,
              value_parser = clap::value_parser!(u64).range(1..))]
        code_limit: u64,
        /// Keep running: watch the working folder against HEAD and serve the page on this
        /// machine. PATH as for the command without it.
        #[arg(long, value_name = "PATH", num_args = 0..=1,
              conflicts_with_all = ["a", "b", "path", "out", "json"])]
        watch: Option<Option<String>>,
        /// The port to listen on, on the loopback address; a free one when not given.
        #[arg(long, value_name = "PORT", requires = "watch")]
        port: Option<u16>,
    },
    /// List the commits that changed one definition, and how each changed it.
    Changes {
        /// An address, a name, or a hex prefix (6 or more) of a shape or skeleton.
        target: String,
        /// Leave out the commits that are in the history of this revision.
        #[arg(long, value_name = "REV")]
        since: Option<String>,
        /// The revision to read.
        #[arg(long, default_value = "HEAD")]
        at: String,
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
    /// Say where and as what one definition was first created, and each rename and move
    /// since.
    Origin {
        /// An address, a name, or a hex prefix (6 or more) of a shape or skeleton.
        target: String,
        /// The revision to read.
        #[arg(long, default_value = "HEAD")]
        at: String,
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the definitions with the same code as one, apart from formatting, comments
    /// and their own names.
    Copies {
        /// An address, a name, or a hex prefix (6 or more) of a shape or skeleton.
        target: String,
        /// The revision to read.
        #[arg(long, default_value = "HEAD")]
        at: String,
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
    /// Rename a definition and every reference to it that the index settled, in the
    /// working folder, and list what was not updated.
    Rename {
        /// An address or a name.
        target: String,
        /// The new name.
        new: String,
        /// Say what would be edited, and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
    /// Say what leyline finds: the repository, the state of the store and of the
    /// dependency file, and each language's indexer. Creates and changes nothing.
    Doctor {
        /// Write JSON.
        #[arg(long)]
        json: bool,
    },
    /// Install each language's pinned indexer into the user's folder (`LEYLINE_HOME`,
    /// else the platform's cache folder), from where its installer fetches. The only
    /// command that installs or fetches anything; it needs no repository.
    Setup,
}

/// What `users`, `uses` and `reach` take besides their targets.
#[derive(Args, Clone)]
pub(crate) struct QuestionArgs {
    /// The revision to read.
    #[arg(long, default_value = "HEAD")]
    pub(crate) at: String,
    /// Write JSON.
    #[arg(long)]
    pub(crate) json: bool,
    /// List every place not settled and every directory, not the first 50.
    #[arg(long)]
    pub(crate) all: bool,
    /// List the places not settled, in text.
    #[arg(long)]
    pub(crate) remainder: bool,
    /// Derive the table of names again instead of reading the one kept.
    #[arg(long)]
    pub(crate) fresh: bool,
    /// Stop the indexer after this many seconds, a whole number of 1 or more.
    #[arg(long, value_name = "SECONDS", default_value_t = 600,
          value_parser = clap::value_parser!(u64).range(1..))]
    pub(crate) indexer_budget: u64,
}

impl QuestionArgs {
    pub(crate) fn asked(&self) -> question::Asked {
        question::Asked {
            at: self.at.clone(),
            json: self.json,
            all: self.all,
            remainder: self.remainder,
            fresh: self.fresh,
            indexer_budget: self.indexer_budget,
        }
    }
}

/// A number of seconds, finite and not negative.
fn parse_budget(s: &str) -> Result<f64, String> {
    match s.parse::<f64>() {
        Ok(v) if v.is_finite() && v >= 0.0 => Ok(v),
        _ => Err("expected a number of seconds, 0 or more".to_string()),
    }
}
