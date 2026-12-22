//! The `leyline` binary: `defs`, `show`, `index`, `lineage`, `diff`, `dupes`, `users`,
//! `uses`, `reach`, `changed`, `city`, `changes`, `origin`, `copies`, `rename`, `doctor`
//! and `setup`.

mod answer;
mod city;
mod defs;
mod deps;
mod diff;
mod doctor;
mod dupes;
mod history_questions;
mod index;
mod lineage;
mod live;
mod question;
mod rename;
mod render;
mod setup;
mod show;

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};
use serde::Serialize;
use sorcerer_leyline_history::{
    CommitId, DefAt, Error, Folder, IgnoreSet, IndexSummary, Options, Repo, defs_at,
    index_folder_step, index_tree, lineages_at,
};
use sorcerer_leyline_store::{LineageId, Oid, SqliteDepsStore, SqliteStore};

#[derive(Parser, Clone)]
#[command(
    name = "leyline",
    version,
    about = "Definitions with content-based identity"
)]
struct Cli {
    /// Find the repository starting from DIR instead of the current directory.
    #[arg(short = 'C', value_name = "DIR", global = true)]
    dir: Option<PathBuf>,
    /// Use this store file instead of `leyline/store.db` in the git directory. PATH
    /// is relative to the current directory, not to `-C DIR`.
    #[arg(long, value_name = "PATH", global = true)]
    store: Option<PathBuf>,
    /// Leave out the paths this file matches, in gitignore syntax, instead of those
    /// `.leyline/ignore` at the root of the working tree matches. PATH is relative to
    /// the current directory, not to `-C DIR`.
    #[arg(long, value_name = "PATH", global = true)]
    ignore_file: Option<PathBuf>,
    /// Fail when one file takes longer than this to analyse; 0 is no limit.
    #[arg(long, value_name = "SECONDS", global = true, default_value_t = 10.0,
          value_parser = parse_budget)]
    file_budget: f64,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Clone)]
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
struct QuestionArgs {
    /// The revision to read.
    #[arg(long, default_value = "HEAD")]
    at: String,
    /// Write JSON.
    #[arg(long)]
    json: bool,
    /// List every place not settled and every directory, not the first 50.
    #[arg(long)]
    all: bool,
    /// List the places not settled, in text.
    #[arg(long)]
    remainder: bool,
    /// Derive the table of names again instead of reading the one kept.
    #[arg(long)]
    fresh: bool,
    /// Stop the indexer after this many seconds, a whole number of 1 or more.
    #[arg(long, value_name = "SECONDS", default_value_t = 600,
          value_parser = clap::value_parser!(u64).range(1..))]
    indexer_budget: u64,
}

impl QuestionArgs {
    fn asked(&self) -> question::Asked {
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

/// What a command reports besides its output.
pub struct Failure {
    pub code: u8,
    pub message: String,
}

impl Failure {
    /// Exit code 1 with `leyline: ` and the error's text, made safe by [`render::clean`].
    fn error(e: impl std::fmt::Display) -> Failure {
        Failure {
            code: 1,
            message: format!("leyline: {}", render::clean(&e.to_string())),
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

/// The most an ignore file may hold: more is refused, not read.
const MAX_IGNORE_BYTES: u64 = 1_048_576;

/// The ignore set at `path`, which is named as given in an error. At most
/// [`MAX_IGNORE_BYTES`] are read, whatever the file is. The file a repository carries
/// (`in_tree`) is read only when it is a regular file: a repository can commit a
/// symbolic link to anything on the machine, and it is not followed. `Ok(None)` when
/// `in_tree` and nothing is there.
fn read_ignore(path: &Path, in_tree: bool) -> Result<Option<IgnoreSet>, Error> {
    let shown = path.display().to_string();
    let refuse = |why: String| Error::IgnoreFile(shown.clone(), why);
    if in_tree {
        match std::fs::symlink_metadata(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(refuse(e.to_string())),
            Ok(m) if m.file_type().is_symlink() => {
                return Err(refuse(
                    "it is a symbolic link, which is not followed".to_string(),
                ));
            }
            Ok(m) if !m.is_file() => return Err(refuse("it is not a regular file".to_string())),
            Ok(_) => {}
        }
    }
    let file = std::fs::File::open(path).map_err(|e| refuse(e.to_string()))?;
    let mut bytes = Vec::new();
    file.take(MAX_IGNORE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| refuse(e.to_string()))?;
    if bytes.len() as u64 > MAX_IGNORE_BYTES {
        return Err(refuse(format!(
            "it is larger than {MAX_IGNORE_BYTES} bytes"
        )));
    }
    let text = String::from_utf8(bytes).map_err(|_| refuse("it is not UTF-8".to_string()))?;
    IgnoreSet::parse(&text).map(Some).map_err(|e| match e {
        Error::IgnoreFile(_, why) => Error::IgnoreFile(shown, why),
        e => e,
    })
}

/// The engine's ignore file: `ignore_file` (`--ignore-file`), else `.leyline/ignore` at
/// the root of the working tree; `None` for a bare repository without the option.
pub fn engine_ignore_file(repo: &Repo, ignore_file: Option<&Path>) -> Option<PathBuf> {
    match ignore_file {
        Some(path) => Some(path.to_path_buf()),
        None => repo.work_dir().map(|w| w.join(".leyline").join("ignore")),
    }
}

/// The indexing options: `--ignore-file`, else `.leyline/ignore` at the root of the
/// working tree when there is one; and `--file-budget`, where 0 is no limit.
fn options(repo: &Repo, ignore_file: Option<&Path>, file_budget: f64) -> Result<Options, Error> {
    let ignore = match ignore_file {
        Some(path) => read_ignore(path, false)?,
        None => match engine_ignore_file(repo, None) {
            Some(path) => read_ignore(&path, true)?,
            None => None,
        },
    }
    .unwrap_or_else(IgnoreSet::empty);
    let file_budget_seconds = if file_budget == 0.0 {
        f64::INFINITY
    } else {
        file_budget
    };
    Ok(Options {
        ignore,
        file_budget_seconds,
        engine_made: None,
    })
}

/// Where a command runs and what it reads with: the repository, the indexing options and
/// the store's path.
pub struct Env {
    /// The directory the command runs from: `-C DIR`, or the current directory.
    pub start: PathBuf,
    pub repo: Repo,
    pub options: Options,
    pub store_path: PathBuf,
    /// Whether the lines that say what is being done are left unwritten: the working
    /// folder's, the history indexed, the indexer run; for the indexer, one line says
    /// when it starts and one when it has ended. `city --watch` sets it.
    pub quiet: bool,
}

/// The revision that names the working folder.
pub const WORKTREE: &str = "WORKTREE";

/// What an answer about the working folder adds to its keys, after those it has.
#[derive(Serialize, Clone)]
pub struct FolderKeys {
    /// HEAD's full id: the commit the folder stands on.
    pub base: String,
    /// The paths whose syntax error was answered with HEAD's reading of the file.
    pub held: Vec<String>,
    /// The paths not read: a syntax error, and HEAD has no file there.
    pub broken: Vec<String>,
}

impl FolderKeys {
    /// Whether every file of the folder was read.
    pub fn whole(&self) -> bool {
        self.held.is_empty() && self.broken.is_empty()
    }
}

/// The directory a command runs from: `-C DIR`, or the current directory.
fn start_dir(cli: &Cli) -> PathBuf {
    cli.dir
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The store's path: `--store`, else its place in the repository's git directory.
fn store_path(cli: &Cli, repo: &Repo) -> PathBuf {
    cli.store
        .clone()
        .unwrap_or_else(|| repo.default_store_path())
}

/// `path` made absolute, with the links of the nearest of it and its ancestors that is
/// there resolved, the rest as given: the path events will name it by, once what is
/// missing is made.
pub(crate) fn resolved(path: &Path) -> PathBuf {
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    for ancestor in absolute.ancestors() {
        if let Ok(real) = sorcerer_leyline_platform::paths::canonical(ancestor) {
            let rest = absolute
                .strip_prefix(ancestor)
                .expect("an ancestor of the path");
            return real.join(rest);
        }
    }
    absolute
}

/// What the dependency half makes for a tree in the directory of the dependency file
/// beside `store_path`, for a reading of the working folder of `repo` to pass over
/// (the plan's call 14): `None` when that directory is not inside the working tree.
fn engine_made(repo: &Repo, store_path: &Path) -> Option<sorcerer_leyline_history::EngineMade> {
    let dir = resolved(&deps_dir_of(store_path));
    let root = sorcerer_leyline_platform::paths::canonical(&repo.work_dir()?).ok()?;
    dir.starts_with(&root).then_some((
        dir,
        sorcerer_leyline_deps::made_for_a_tree as fn(&str) -> bool,
    ))
}

impl Env {
    fn new(cli: &Cli) -> Result<Env, Failure> {
        let start = start_dir(cli);
        let repo = Repo::discover(&start)?;
        let mut options = options(&repo, cli.ignore_file.as_deref(), cli.file_budget)?;
        let store_path = store_path(cli, &repo);
        options.engine_made = engine_made(&repo, &store_path);
        Ok(Env {
            start,
            repo,
            options,
            store_path,
            quiet: false,
        })
    }

    /// The commit a revision names. `WORKTREE` reads the folder on HEAD, once, and
    /// attaches it to `self.repo`; the id returned is the folder's. Once a folder is
    /// attached, `HEAD` names the commit it was read on: one reading of HEAD decides
    /// both, though HEAD moves meanwhile.
    pub fn resolve(&mut self, rev: &str) -> Result<CommitId, Failure> {
        if rev == "HEAD"
            && let Some(folder) = self.repo.folder()
        {
            return Ok(folder.base.clone());
        }
        if rev != WORKTREE {
            return Ok(self.repo.resolve(rev)?);
        }
        if let Some(folder) = self.repo.folder() {
            return Ok(folder.id.clone());
        }
        let head = self.repo.resolve("HEAD")?;
        let folder = Folder::read(&self.repo, &head, &self.options)?;
        let id = folder.id.clone();
        self.attach(folder);
        Ok(id)
    }

    /// Gives the environment the folder that `resolve(WORKTREE)` would otherwise read,
    /// read on HEAD with `self.options`, and says what `resolve` says of it.
    pub fn attach(&mut self, folder: Folder) {
        // What text output would not say: one line for each list that is not empty.
        let named = |paths: &[String]| {
            paths
                .iter()
                .map(|p| render::clean(p))
                .collect::<Vec<_>>()
                .join(", ")
        };
        if !folder.held.is_empty() && !self.quiet {
            eprintln!(
                "working folder: held at HEAD's reading (a syntax error): {}",
                named(&folder.held)
            );
        }
        if !folder.broken.is_empty() && !self.quiet {
            eprintln!(
                "working folder: not read (a syntax error, and not in HEAD): {}",
                named(&folder.broken)
            );
        }
        self.repo.set_folder(folder);
    }

    /// Fails, as every place that does not read the folder does, when `rev` is the word
    /// that names it.
    pub fn refuse_worktree(rev: &str) -> Result<(), Failure> {
        if rev == WORKTREE {
            return Err(Failure::error(
                "WORKTREE can be read with --at, or as the second revision of changed and diff",
            ));
        }
        Ok(())
    }

    /// Fails when the dependency half is asked of the word that names the folder.
    pub fn refuse_deps_at_worktree(rev: &str) -> Result<(), Failure> {
        if rev == WORKTREE {
            return Err(Failure::error("--deps cannot be asked of WORKTREE"));
        }
        Ok(())
    }

    /// Whether `commit` is the working folder's id.
    pub fn is_folder(&self, commit: &Oid) -> bool {
        self.repo.folder().is_some_and(|f| &f.id.0 == commit)
    }

    /// A revision as an answer names it: `WORKTREE` for the folder's id, else the full id.
    pub fn shown(&self, commit: &CommitId) -> String {
        match self.repo.folder() {
            Some(f) if f.id == *commit => WORKTREE.to_string(),
            _ => commit.0.to_hex(),
        }
    }

    /// [`Env::shown`] of a commit of the store's.
    pub fn shown_oid(&self, commit: &Oid) -> String {
        self.shown(&CommitId(commit.clone()))
    }

    /// The keys an answer about the folder adds; `None` for a commit.
    pub fn folder_keys(&self) -> Option<FolderKeys> {
        self.repo.folder().map(|f| FolderKeys {
            base: f.base.0.to_hex(),
            held: f.held.clone(),
            broken: f.broken.clone(),
        })
    }

    /// The store, with the folder's record, if one is attached, kept in memory only.
    pub fn open_store(&self) -> Result<SqliteStore, Failure> {
        let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
            .iter()
            .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
            .collect();
        let mut store = SqliteStore::open(&self.store_path, &languages)?;
        if let Some(folder) = self.repo.folder() {
            store.keep_unwritten(&folder.id.0);
        }
        Ok(store)
    }

    /// The dependency file, beside the store.
    pub fn deps_path(&self) -> PathBuf {
        SqliteDepsStore::path_beside(&self.store_path)
    }

    /// The directory that holds the dependency file, where trees are exported for the
    /// indexer.
    pub fn deps_dir(&self) -> PathBuf {
        deps_dir_of(&self.store_path)
    }
}

/// The directory that holds the dependency file beside the store at `store_path`.
fn deps_dir_of(store_path: &Path) -> PathBuf {
    match SqliteDepsStore::path_beside(store_path).parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// A repository with its commit's definitions, indexed.
pub struct Indexed {
    pub env: Env,
    pub commit: CommitId,
    pub defs: Vec<DefAt>,
    pub summary: IndexSummary,
    /// Each definition's lineage by (path, index in its file); `None` when the history
    /// was not looked for, or has not been indexed.
    pub lineages: Option<BTreeMap<(String, u32), LineageId>>,
}

/// The commit's definitions, indexed. With `with_lineages`, also their lineages when the
/// history has been indexed (`leyline index`, `leyline lineage`); this never indexes
/// history itself.
fn load(cli: &Cli, rev: &str, with_lineages: bool) -> Result<Indexed, Failure> {
    let mut env = Env::new(cli)?;
    let commit = env.resolve(rev)?;
    let mut store = env.open_store()?;
    let summary = index_tree(&env.repo, &mut store, &commit, &env.options)?;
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
    let defs = defs_at(&env.repo, &store, &commit, &env.options)?;
    // The folder's step alone, and only when HEAD's record is stored under the options in
    // force: `show` never indexes history, at a commit or at the folder.
    if with_lineages {
        index_folder_step(&env.repo, &mut store, &env.options)?;
    }
    let lineages = if with_lineages {
        match lineages_at(&env.repo, &store, &commit, &env.options) {
            Ok(tracked) => Some(
                tracked
                    .into_iter()
                    .map(|t| ((t.def.path, t.def.index), t.lineage))
                    .collect(),
            ),
            Err(Error::HistoryNotIndexed(_)) => None,
            Err(e) => return Err(e.into()),
        }
    } else {
        None
    };
    Ok(Indexed {
        env,
        commit,
        defs,
        summary,
        lineages,
    })
}

/// The command's output and its exit status.
fn run(cli: Cli) -> Result<(String, u8), Failure> {
    let out = match &cli.command {
        // Before anything looks for a repository: `setup` runs anywhere.
        Command::Setup => setup::run(),
        Command::Defs { .. }
        | Command::Show { .. }
        | Command::Index { .. }
        | Command::Lineage { .. }
        | Command::Diff { .. }
        | Command::Dupes { .. } => of_a_revision(&cli),
        Command::Users { .. }
        | Command::Uses { .. }
        | Command::Reach { .. }
        | Command::Changed { .. }
        | Command::Changes { .. }
        | Command::Origin { .. }
        | Command::Copies { .. } => of_a_question(&cli),
        Command::City { .. } => of_a_city(&cli),
        Command::Rename {
            target,
            new,
            dry_run,
            json,
        } => return rename::run(&Env::new(&cli)?, target, new, *dry_run, *json),
        Command::Doctor { json } => {
            let repo = Repo::discover(&start_dir(&cli))?;
            doctor::run(&repo, &store_path(&cli, &repo), *json)
        }
    };
    out.map(|out| (out, 0))
}

/// `city`, and with `--watch` the command that keeps running and serves its answer.
fn of_a_city(cli: &Cli) -> Result<String, Failure> {
    let Command::City {
        a,
        b,
        path,
        out,
        json,
        deps,
        indexer_budget,
        no_code,
        code_limit,
        watch,
        port,
    } = &cli.command
    else {
        unreachable!("`run` sends this function the command it answers")
    };
    let deps = deps.then_some(deps::DepsArgs {
        run: true,
        budget_seconds: *indexer_budget,
        errors_file: false,
    });
    let code_limit = (!no_code).then_some(*code_limit);
    if let Some(watch) = watch {
        let wanted = live::Wanted {
            path: watch.as_deref(),
            port: *port,
            deps,
            code_limit,
        };
        return live::run(cli, &wanted);
    }
    let wanted = city::Wanted {
        path: path.as_deref(),
        out: out.as_deref(),
        as_json: *json,
        deps: deps.as_ref(),
        code_limit,
    };
    city::run(
        &mut Env::new(cli)?,
        a.as_deref().unwrap_or("HEAD"),
        b.as_deref().unwrap_or(WORKTREE),
        &wanted,
    )
}

/// The commands that answer for one revision: `defs`, `show`, `index`, `lineage`, `diff`
/// and `dupes`.
fn of_a_revision(cli: &Cli) -> Result<String, Failure> {
    match &cli.command {
        Command::Defs { path, at, json } => {
            defs::run(load(cli, at, false)?, path.as_deref(), *json)
        }
        Command::Show {
            target,
            at,
            json,
            deps,
            indexer_budget,
        } => {
            if *deps {
                Env::refuse_deps_at_worktree(at)?;
            }
            let deps = deps::DepsArgs {
                run: *deps,
                budget_seconds: *indexer_budget,
                errors_file: false,
            };
            show::run(load(cli, at, true)?, target, at, *json, &deps)
        }
        Command::Index {
            revs,
            json,
            deps,
            retry,
            indexer_budget,
        } => {
            let deps = deps.then_some(deps::DepsArgs {
                run: true,
                budget_seconds: *indexer_budget,
                errors_file: true,
            });
            index::run(&mut Env::new(cli)?, revs, *json, deps.as_ref(), *retry)
        }
        Command::Lineage {
            target,
            at,
            all,
            json,
        } => lineage::run(&mut Env::new(cli)?, target, at, *all, *json),
        Command::Diff {
            a,
            b,
            all,
            json,
            no_deps,
            indexer_budget,
        } => {
            let deps = (!no_deps).then_some(deps::DepsArgs {
                run: true,
                budget_seconds: *indexer_budget,
                errors_file: false,
            });
            diff::run(&mut Env::new(cli)?, a, b, *all, *json, deps.as_ref())
        }
        Command::Dupes {
            path,
            at,
            level,
            data,
            json,
        } => dupes::run(
            &mut Env::new(cli)?,
            path.as_deref(),
            at,
            *level,
            *data,
            *json,
        ),
        Command::Setup
        | Command::Users { .. }
        | Command::Uses { .. }
        | Command::Reach { .. }
        | Command::Changed { .. }
        | Command::Changes { .. }
        | Command::Origin { .. }
        | Command::Copies { .. }
        | Command::City { .. }
        | Command::Rename { .. }
        | Command::Doctor { .. } => {
            unreachable!("`run` sends this function the commands it answers")
        }
    }
}

/// The commands that ask a question: `users`, `uses`, `reach`, `changed`, `changes`,
/// `origin` and `copies`.
fn of_a_question(cli: &Cli) -> Result<String, Failure> {
    match &cli.command {
        Command::Users {
            target,
            path,
            asked,
        } => {
            let question = question::Question::Users {
                target,
                path: path.as_deref(),
            };
            question::run(&mut Env::new(cli)?, question, &asked.asked())
        }
        Command::Uses { target, asked } => {
            let question = question::Question::Uses { target };
            question::run(&mut Env::new(cli)?, question, &asked.asked())
        }
        Command::Reach { a, b, asked } => {
            let question = question::Question::Reach { a, b };
            question::run(&mut Env::new(cli)?, question, &asked.asked())
        }
        Command::Changed { a, b, path, json } => history_questions::changed(
            &mut Env::new(cli)?,
            a.as_deref().unwrap_or("HEAD"),
            b.as_deref().unwrap_or(WORKTREE),
            path.as_deref(),
            *json,
        ),
        Command::Changes {
            target,
            since,
            at,
            json,
        } => history_questions::changes(&mut Env::new(cli)?, target, since.as_deref(), at, *json),
        Command::Origin { target, at, json } => {
            history_questions::origin(&mut Env::new(cli)?, target, at, *json)
        }
        Command::Copies { target, at, json } => {
            history_questions::copies(&mut Env::new(cli)?, target, at, *json)
        }
        Command::Setup
        | Command::Defs { .. }
        | Command::Show { .. }
        | Command::Index { .. }
        | Command::Lineage { .. }
        | Command::Diff { .. }
        | Command::Dupes { .. }
        | Command::City { .. }
        | Command::Rename { .. }
        | Command::Doctor { .. } => {
            unreachable!("`run` sends this function the commands it answers")
        }
    }
}

/// How long a signal's handler waits for the runner to stop what it started before the
/// command exits all the same: a stop that does not end must not hold the command.
pub(crate) const STOP_PATIENCE: std::time::Duration = std::time::Duration::from_secs(5);

/// The exit status `city --watch` ends with when a signal ends it at once, as a shell
/// gives one an interrupt ended.
pub(crate) const SIGNALLED: i32 = 130;

/// For every command but `city --watch`, which handles the signals itself: when the
/// command is asked to stop from outside (an interrupt, terminate, hangup or quit signal;
/// on Windows a console's event), the indexer or installer it runs is stopped with all it
/// started, for [`STOP_PATIENCE`] at most, and the command then ends as a program so
/// stopped ends on its system (by that signal; on Windows with 130), printing nothing more
/// and doing nothing more of its work. Installed here, once, for all of them: any of them
/// may run the indexer, its version question or the installer.
///
/// A signal the command was started with ignored (a hangup under `nohup`, an interrupt in
/// the background of a script) stays ignored, and the others are handled all the same.
/// When the system refuses, nothing is handled and the signals end the command as they
/// did before any was.
fn on_signal_stop_and_end(cli: &Cli) {
    // The one test of which command handles the signals itself: `city` runs the live
    // command exactly when `watch` is given, and only the live command sets its own.
    if matches!(cli.command, Command::City { watch: Some(_), .. }) {
        return;
    }
    let _ = sorcerer_leyline_platform::process::on_stop_signal(|| {
        sorcerer_leyline_deps::end_runs(STOP_PATIENCE);
    });
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    on_signal_stop_and_end(&cli);
    match run(cli) {
        Ok((out, code)) => {
            let mut stdout = std::io::stdout().lock();
            match stdout
                .write_all(out.as_bytes())
                .and_then(|()| stdout.flush())
            {
                Ok(()) => ExitCode::from(code),
                // A reader that stops early (`| head -1`) is not an error worth a message.
                Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => ExitCode::from(code),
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
