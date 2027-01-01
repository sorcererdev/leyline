//! Where a command runs and what it reads with: the repository, the indexing options,
//! the store's path, and the dependency file and the indexer's workplace beside it.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use sorcerer_leyline_deps::{ScratchWorkplace, Unavailable};
use sorcerer_leyline_history::HistorySummary;
use sorcerer_leyline_history::{
    CommitId, Error as HistoryError, Folder, IgnoreSet, IndexSummary, Options, Repo,
};
use sorcerer_leyline_store::{SqliteDepsStore, SqliteStore};

use crate::adapters::found_indexers::FoundIndexers;
use crate::adapters::sqlite_deps_file::SqliteDepsFile;
use crate::adapters::stderr_notes::StderrNotes;
use crate::adapters::watch_notes::WatchNotes;
use crate::domain::folder_keys::{FolderKeys, WORKTREE};
use crate::domain::shown::{folder_keys, shown};
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::notes::{IndexerRun, Notes};
use crate::ports::reading::{Reading, RepoView};

/// The most an ignore file may hold: more is refused, not read.
const MAX_IGNORE_BYTES: u64 = 1_048_576;

/// The ignore set at `path`, which is named as given in an error. At most
/// [`MAX_IGNORE_BYTES`] are read, whatever the file is. The file a repository carries
/// (`in_tree`) is read only when it is a regular file: a repository can commit a
/// symbolic link to anything on the machine, and it is not followed. `Ok(None)` when
/// `in_tree` and nothing is there.
fn read_ignore(path: &Path, in_tree: bool) -> Result<Option<IgnoreSet>, HistoryError> {
    let shown = path.display().to_string();
    let refuse = |why: String| HistoryError::IgnoreFile(shown.clone(), why);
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
        HistoryError::IgnoreFile(_, why) => HistoryError::IgnoreFile(shown, why),
        e => e,
    })
}

/// The engine's ignore file: `ignore_file` (`--ignore-file`), else `.leyline/ignore` at
/// the root of the working tree; `None` for a bare repository without the option.
pub(crate) fn engine_ignore_file(repo: &Repo, ignore_file: Option<&Path>) -> Option<PathBuf> {
    match ignore_file {
        Some(path) => Some(path.to_path_buf()),
        None => repo.work_dir().map(|w| w.join(".leyline").join("ignore")),
    }
}

/// The indexing options: `--ignore-file`, else `.leyline/ignore` at the root of the
/// working tree when there is one; and `--file-budget`, where 0 is no limit.
fn options(
    repo: &Repo,
    ignore_file: Option<&Path>,
    file_budget: f64,
) -> Result<Options, HistoryError> {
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

/// The four global options a command runs with, as the command line gives them: `-C DIR`,
/// `--store`, `--ignore-file` and `--file-budget`.
#[derive(Clone)]
pub(crate) struct GlobalOptions {
    /// `-C DIR`: find the repository starting from it instead of the current directory.
    pub(crate) dir: Option<PathBuf>,
    /// `--store`: the store file instead of `leyline/store.db` in the git directory.
    pub(crate) store: Option<PathBuf>,
    /// `--ignore-file`: the ignore file instead of `.leyline/ignore` in the working tree.
    pub(crate) ignore_file: Option<PathBuf>,
    /// `--file-budget`: the seconds one file may take to analyse; 0 is no limit.
    pub(crate) file_budget: f64,
}

/// The grammars the program parses with: the core's, from the folder `LEYLINE_GRAMMARS`
/// names, else from the user's cache, fetched into it on first use.
pub(crate) type GrammarsInForce = sorcerer_leyline_lang::CoreGrammars;

/// The one grammars value of the process: made at the first need from the process's
/// variables, kept for the life of the process, and lent from here to every use case and
/// adapter that parses, the threads of `city --watch` among them. Each `Env` holds it, so
/// each command, and each answer of `city --watch`, parses with the same one, and a
/// language is made ready once; `doctor`, which builds no `Env`, asks it where each
/// grammar is. Making it cannot fail and loads nothing: a grammar is had at the first file
/// of its language.
pub(crate) fn grammars_in_force() -> &'static GrammarsInForce {
    static GRAMMARS: OnceLock<GrammarsInForce> = OnceLock::new();
    GRAMMARS.get_or_init(made_from_the_environment)
}

/// The program's grammars, as the process's variables say.
#[cfg(not(test))]
fn made_from_the_environment() -> GrammarsInForce {
    use crate::adapters::process_environment::ProcessEnvironment;
    use crate::ports::environment::Environment;
    GrammarsInForce::from_environment(
        &|name: &str| ProcessEnvironment.var(name),
        Box::new(fetching_note),
    )
}

/// The unit tests' grammars: the tests' folder alone, whatever the variables say, so
/// that no unit test, however it is run, fetches a grammar. Without the folder, a test
/// that parses panics, naming the script that builds it.
#[cfg(test)]
fn made_from_the_environment() -> GrammarsInForce {
    GrammarsInForce::in_folder(sorcerer_leyline_lang::adapters::testing::grammars_folder())
}

/// The line said on stderr before the core fetches a grammar, so that a first run that
/// waits says why; the adapter says it once a language. A stderr its reader has closed
/// stops nothing: the write's failure is ignored, as `city --watch`'s own notes do.
#[cfg(not(test))]
fn fetching_note(language: &str) {
    use std::io::Write;
    let _ = writeln!(
        std::io::stderr(),
        "leyline: fetching the {language} grammar (first use on this machine)"
    );
}

/// Where a command runs and what it reads with: the repository, the indexing options,
/// the store's path and the grammars.
pub(crate) struct Env {
    /// The directory the command runs from: `-C DIR`, or the current directory.
    pub(crate) start: PathBuf,
    pub(crate) repo: Repo,
    pub(crate) options: Options,
    pub(crate) store_path: PathBuf,
    /// The directory of the dependency file beside the store.
    deps_dir: PathBuf,
    /// What says the lines of what is being done: on stderr as the commands say them,
    /// unless `city --watch` sets its own.
    pub(crate) notes: NotesInForce,
    /// The grammars every file is parsed with: the process's one value.
    pub(crate) grammars: &'static GrammarsInForce,
    /// The indexers found, and what each was answered: every `Asking` this environment
    /// hands out shares them, so one command asks an indexer its version once.
    indexers: FoundIndexers,
}

/// The notes a command runs with: one of the two adapters of [`Notes`].
pub(crate) enum NotesInForce {
    /// Every command's lines, as they are written on stderr.
    Stderr(StderrNotes),
    /// `city --watch`: only that the indexer starts and that it has ended.
    Watch(WatchNotes),
}

impl NotesInForce {
    /// The working folder was read, said as the adapter in force says it.
    pub(crate) fn folder_read(&self, folder: &Folder) {
        match self {
            NotesInForce::Stderr(notes) => notes.folder_read(folder),
            NotesInForce::Watch(notes) => notes.folder_read(folder),
        }
    }

    /// The adapter in force.
    fn in_force(&self) -> &dyn Notes {
        match self {
            NotesInForce::Stderr(notes) => notes,
            NotesInForce::Watch(notes) => notes,
        }
    }
}

impl Notes for NotesInForce {
    fn tree_indexed(&self, summary: &IndexSummary) {
        self.in_force().tree_indexed(summary);
    }

    fn history_rebuilt(&self) {
        self.in_force().history_rebuilt();
    }

    fn history_indexed(&self, summary: &HistorySummary) {
        self.in_force().history_indexed(summary);
    }

    fn no_file_matches(&self, path: &str) {
        self.in_force().no_file_matches(path);
    }

    fn indexer_starts(&self, run: &IndexerRun<'_>) {
        self.in_force().indexer_starts(run);
    }

    fn indexer_starts_again(&self, run: &IndexerRun<'_>, without: &str) {
        self.in_force().indexer_starts_again(run, without);
    }

    fn indexer_ended(&self, run: &IndexerRun<'_>) {
        self.in_force().indexer_ended(run);
    }

    fn errors_kept(&self, file_name: &str) {
        self.in_force().errors_kept(file_name);
    }

    fn half_missing(&self, language: &str, revision: &str, why: &Unavailable) {
        self.in_force().half_missing(language, revision, why);
    }

    fn lines_missing(&self, language: &str, revision: &str, why: &Unavailable) {
        self.in_force().lines_missing(language, revision, why);
    }

    fn checks_timed(&self, read_back: Duration, indexed_again: Option<Duration>) {
        self.in_force().checks_timed(read_back, indexed_again);
    }
}

/// The directory a command runs from: `-C DIR`, or the current directory.
pub(crate) fn start_dir(global: &GlobalOptions) -> PathBuf {
    global
        .dir
        .clone()
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// The store's path: `--store`, else its place in the repository's git directory.
pub(crate) fn store_path(global: &GlobalOptions, repo: &Repo) -> PathBuf {
    global
        .store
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
/// beside `store_path`, for a reading of the working folder of `repo` to pass over, so
/// that what the half makes there while it runs is not read as a file of the folder:
/// `None` when that directory is not inside the working tree.
fn engine_made(repo: &Repo, store_path: &Path) -> Option<sorcerer_leyline_history::EngineMade> {
    let dir = resolved(&deps_dir_of(store_path));
    let root = sorcerer_leyline_platform::paths::canonical(&repo.work_dir()?).ok()?;
    dir.starts_with(&root).then_some((
        dir,
        sorcerer_leyline_deps::made_for_a_tree as fn(&str) -> bool,
    ))
}

impl Env {
    pub(crate) fn new(global: &GlobalOptions) -> Result<Env, Error> {
        let start = start_dir(global);
        let repo = Repo::discover(&start)?;
        let mut options = options(&repo, global.ignore_file.as_deref(), global.file_budget)?;
        let store_path = store_path(global, &repo);
        options.engine_made = engine_made(&repo, &store_path);
        let deps_dir = deps_dir_of(&store_path);
        Ok(Env {
            start,
            repo,
            options,
            store_path,
            deps_dir,
            notes: NotesInForce::Stderr(StderrNotes::default()),
            grammars: grammars_in_force(),
            indexers: FoundIndexers::new(),
        })
    }

    /// The commit a revision names. `WORKTREE` reads the folder on HEAD, once, and
    /// attaches it to `self.repo`; the id returned is the folder's. Once a folder is
    /// attached, `HEAD` names the commit it was read on: one reading of HEAD decides
    /// both, though HEAD moves meanwhile.
    pub(crate) fn resolve(&mut self, rev: &str) -> Result<CommitId, Error> {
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
        let folder = Folder::read(&self.repo, self.grammars, &head, &self.options)?;
        let id = folder.id.clone();
        self.attach(folder);
        Ok(id)
    }

    /// Gives the environment the folder that `resolve(WORKTREE)` would otherwise read,
    /// read on HEAD with `self.options`, and says what `resolve` says of it: the files
    /// held and not read, which text output would not say.
    pub(crate) fn attach(&mut self, folder: Folder) {
        self.notes.folder_read(&folder);
        self.repo.set_folder(folder);
    }

    /// A revision as an answer names it: `WORKTREE` for the folder's id, else the full id.
    pub(crate) fn shown(&self, commit: &CommitId) -> String {
        shown(self.repo.folder(), commit)
    }

    /// The keys an answer about the folder adds; `None` for a commit.
    pub(crate) fn folder_keys(&self) -> Option<FolderKeys> {
        folder_keys(self.repo.folder())
    }

    /// The store, with the folder's record, if one is attached, kept in memory only.
    pub(crate) fn open_store(&self) -> Result<SqliteStore, Error> {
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

    /// What a use case reads through: the repository, `store` (opened by
    /// [`Env::open_store`]), the indexing options, the notes in force and the grammars.
    pub(crate) fn reading<'a>(
        &'a self,
        store: &'a mut SqliteStore,
    ) -> Reading<'a, Repo, SqliteStore, NotesInForce, GrammarsInForce> {
        Reading {
            view: self.view(),
            store,
        }
    }

    /// What a use case reads through when it opens no store: the repository, the
    /// indexing options, the notes in force and the grammars.
    pub(crate) fn view(&self) -> RepoView<'_, Repo, NotesInForce, GrammarsInForce> {
        RepoView {
            repo: &self.repo,
            options: &self.options,
            notes: &self.notes,
            grammars: self.grammars,
        }
    }

    /// The dependency file, beside the store.
    pub(crate) fn deps_path(&self) -> PathBuf {
        SqliteDepsStore::path_beside(&self.store_path)
    }

    /// The directory that holds the dependency file, where trees are exported for the
    /// indexer.
    pub(crate) fn deps_dir(&self) -> PathBuf {
        self.deps_dir.clone()
    }

    /// What the dependency half is asked through for one command (one answer under
    /// `city --watch`): the dependency file, opened at the first need, and the indexer's
    /// workplace in its directory; [`DependencyHalf::asking`] lends them to a use case.
    pub(crate) fn dependency_half(&self) -> DependencyHalf<'_> {
        DependencyHalf {
            file: SqliteDepsFile::new(self.deps_path(), self.deps_dir()),
            workplace: ScratchWorkplace::new(&self.deps_dir, &self.repo),
            indexers: &self.indexers,
        }
    }
}

/// The dependency file and the indexer's workplace of one command, kept for its calls:
/// the file is opened once, and the workplace keeps the place of the runs on a tree.
pub(crate) struct DependencyHalf<'a> {
    file: SqliteDepsFile,
    workplace: ScratchWorkplace<'a>,
    indexers: &'a FoundIndexers,
}

impl<'a> DependencyHalf<'a> {
    /// What a use case asks the dependency half through: the file, the workplace and the
    /// indexers found from the process's environment.
    pub(crate) fn asking(
        &mut self,
    ) -> Asking<'_, SqliteDepsFile, ScratchWorkplace<'a>, FoundIndexers> {
        Asking {
            deps: &mut self.file,
            workplace: &self.workplace,
            indexers: self.indexers,
        }
    }
}

/// The directory that holds the dependency file beside the store at `store_path`.
fn deps_dir_of(store_path: &Path) -> PathBuf {
    match SqliteDepsStore::path_beside(store_path).parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir.to_path_buf(),
        _ => PathBuf::from("."),
    }
}
