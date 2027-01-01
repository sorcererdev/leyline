//! For the use cases' tests: notes that keep what they are told, and a bench that wires a
//! testkit repository and a store in a folder of its own into what a use case reads.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sorcerer_leyline_deps::domain::tree::{Ran, RunKind, ToRun};
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_deps::{
    DepsConfig, Found, FoundBy, Helper, RunFailure, SetupConfig, Unavailable,
};
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::{
    BlobId, Change, CommitId, CommitInfo, Error, Folder, HistorySummary, IgnoreSet, IndexSummary,
    Repo, TreeListing,
};
use sorcerer_leyline_lang::{Grammars, Language, NoGrammar, Ready};
use sorcerer_leyline_store::{DepsKey, DepsStore, Oid, SqliteDepsStore, SqliteStore, StoreError};
use sorcerer_leyline_testkit::TestRepo;

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::{Env, GlobalOptions};
use crate::domain::reports::doctor::{CopyState, GrammarFound, SetupCopy};
use crate::ports::asking::Asking;
use crate::ports::clock::Clock;
use crate::ports::deps_file::DepsFile;
use crate::ports::environment::Environment;
use crate::ports::grammar_states::GrammarStates;
use crate::ports::indexers::Indexers;
use crate::ports::installer::{Install, InstallFailure, Installed, Installer, SetupDone};
use crate::ports::notes::{IndexerRun, Notes};
use crate::ports::reading::{Reading, RepoView};
use crate::ports::said::{Ended, Said};
use crate::ports::store_file::StoreFile;
use crate::ports::typed_paths::TypedPaths;
use crate::ports::typed_revisions::TypedRevisions;
use crate::ports::working_folder::{WorkingFolder, WriteFailure};

/// The notes a use case gives, each as its method's name and the data it names, in the
/// order given: `tree_indexed 2` for a tree of two files, `no_file_matches src`.
#[derive(Default)]
pub(crate) struct Heard(RefCell<Vec<String>>);

impl Heard {
    /// Every note heard, in order.
    pub(crate) fn notes(self) -> Vec<String> {
        self.0.into_inner()
    }

    /// Keeps `note` after those heard so far: a stand-in port of a test says its own
    /// calls here, among the notes.
    pub(crate) fn hear(&self, note: String) {
        self.0.borrow_mut().push(note);
    }

    /// The note heard last, if any: what a stand-in port of a test looks at to tell that
    /// another has been called before it returns.
    pub(crate) fn last(&self) -> Option<String> {
        self.0.borrow().last().cloned()
    }
}

impl Notes for Heard {
    fn tree_indexed(&self, summary: &IndexSummary) {
        self.hear(format!("tree_indexed {}", summary.files));
    }
    fn history_rebuilt(&self) {
        self.hear("history_rebuilt".to_string());
    }
    fn history_indexed(&self, summary: &HistorySummary) {
        self.hear(format!("history_indexed {}", summary.commits));
    }
    fn no_file_matches(&self, path: &str) {
        self.hear(format!("no_file_matches {path}"));
    }
    fn indexer_starts(&self, run: &IndexerRun<'_>) {
        self.hear(format!("indexer_starts {}", run.indexer));
    }
    fn indexer_starts_again(&self, run: &IndexerRun<'_>, without: &str) {
        self.hear(format!("indexer_starts_again {} {without}", run.indexer));
    }
    fn indexer_ended(&self, run: &IndexerRun<'_>) {
        self.hear(format!("indexer_ended {}", run.indexer));
    }
    fn errors_kept(&self, file_name: &str) {
        self.hear(format!("errors_kept {file_name}"));
    }
    fn half_missing(&self, language: &str, revision: &str, _why: &Unavailable) {
        self.hear(format!("half_missing {language} {revision}"));
    }
    fn lines_missing(&self, language: &str, revision: &str, _why: &Unavailable) {
        self.hear(format!("lines_missing {language} {revision}"));
    }
    fn checks_timed(&self, read_back: Duration, indexed_again: Option<Duration>) {
        self.hear(format!("checks_timed {read_back:?} {indexed_again:?}"));
    }
}

/// Grammars that hand every ask on to the tests' grammars and keep the name of each
/// language asked, in the order asked.
#[derive(Default)]
pub(crate) struct CountingGrammars(Mutex<Vec<&'static str>>);

impl CountingGrammars {
    /// The name of each language asked so far, in order.
    pub(crate) fn asked(&self) -> Vec<&'static str> {
        self.0.lock().unwrap().clone()
    }
}

impl Grammars for CountingGrammars {
    fn ready(&self, language: &'static Language) -> Result<&'static Ready, NoGrammar> {
        self.0.lock().unwrap().push(language.name);
        sorcerer_leyline_lang::adapters::testing::grammars().ready(language)
    }
}

/// Grammars that can have none: every ask is refused, "refused for the test".
pub(crate) struct RefusingGrammars;

impl Grammars for RefusingGrammars {
    fn ready(&self, language: &'static Language) -> Result<&'static Ready, NoGrammar> {
        Err(NoGrammar {
            language: language.name,
            why: "refused for the test".to_string(),
        })
    }
}

/// A testkit repository and the `Env` over it, with the store in a folder of its own,
/// both kept as long as the bench.
pub(crate) struct Bench {
    _repo: TestRepo,
    _store_dir: tempfile::TempDir,
    pub(crate) env: Env,
}

impl Bench {
    /// The `Env` of `repo` as the command line makes it, with no global option but the
    /// store's path.
    pub(crate) fn new(repo: TestRepo) -> Bench {
        let store_dir = tempfile::tempdir().unwrap();
        let global = GlobalOptions {
            dir: Some(repo.path().to_path_buf()),
            store: Some(store_dir.path().join("s.db")),
            ignore_file: None,
            file_budget: 0.0,
        };
        let env = Env::new(&global).unwrap();
        Bench {
            _repo: repo,
            _store_dir: store_dir,
            env,
        }
    }

    /// What a use case reads through: the bench's repository and options, `store`
    /// (from `self.env.open_store()`), `notes` and the tests' grammars.
    pub(crate) fn reading<'a, N>(
        &'a self,
        store: &'a mut SqliteStore,
        notes: &'a N,
    ) -> Reading<'a, Repo, SqliteStore, N, impl Grammars> {
        self.reading_with(
            store,
            notes,
            sorcerer_leyline_lang::adapters::testing::grammars(),
        )
    }

    /// What a use case reads through, as [`Bench::reading`], with `grammars`.
    pub(crate) fn reading_with<'a, N, G>(
        &'a self,
        store: &'a mut SqliteStore,
        notes: &'a N,
        grammars: &'a G,
    ) -> Reading<'a, Repo, SqliteStore, N, G> {
        Reading {
            view: self.view_with(notes, grammars),
            store,
        }
    }

    /// What a use case reads through when it opens no store: the bench's repository and
    /// options, `notes` and the tests' grammars.
    pub(crate) fn view<'a, N>(&'a self, notes: &'a N) -> RepoView<'a, Repo, N, impl Grammars> {
        self.view_with(notes, sorcerer_leyline_lang::adapters::testing::grammars())
    }

    /// What a use case reads through when it opens no store, as [`Bench::view`], with
    /// `grammars`.
    pub(crate) fn view_with<'a, N, G>(
        &'a self,
        notes: &'a N,
        grammars: &'a G,
    ) -> RepoView<'a, Repo, N, G> {
        RepoView {
            repo: &self.env.repo,
            options: &self.env.options,
            notes,
            grammars,
        }
    }
}

/// A dependency file for a use case's test: a real one, in a folder of its own, that says
/// among the notes each time it is asked whether it is there (`deps_exists`), when it is
/// opened (`deps_opened`, the first time after it was made or closed), when it is closed
/// (`deps_closed`), and each file asked for beside it
/// (`has_beside NAME`), which is there when [`HeardDepsFile::beside`] names it.
pub(crate) struct HeardDepsFile<'h> {
    heard: &'h Heard,
    dir: tempfile::TempDir,
    store: Option<SqliteDepsStore>,
    pub(crate) beside: Vec<String>,
}

impl<'h> HeardDepsFile<'h> {
    /// A dependency file not yet made, that says its calls to `heard`.
    pub(crate) fn new(heard: &'h Heard) -> HeardDepsFile<'h> {
        HeardDepsFile {
            heard,
            dir: tempfile::tempdir().unwrap(),
            store: None,
            beside: Vec::new(),
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("s.deps.db")
    }
}

impl DepsFile for HeardDepsFile<'_> {
    type Store = SqliteDepsStore;

    fn exists(&self) -> bool {
        self.heard.hear("deps_exists".to_string());
        self.path().exists()
    }

    fn open(&mut self) -> Result<&mut SqliteDepsStore, Unavailable> {
        if self.store.is_none() {
            self.heard.hear("deps_opened".to_string());
            self.store = Some(SqliteDepsStore::open(&self.path()).unwrap());
        }
        Ok(self.store.as_mut().unwrap())
    }

    fn close(&mut self) {
        self.heard.hear("deps_closed".to_string());
        self.store = None;
    }

    fn has_beside(&self, file_name: &str) -> bool {
        self.heard.hear(format!("has_beside {file_name}"));
        self.beside.iter().any(|name| name == file_name)
    }
}

/// A dependency file for a use case's test whose store forgets nothing and lends
/// nothing back: once an index is stored under a key, every later read of that key, of
/// the index or of a table, fails, as a file that went bad after it was written would.
/// The first ask of a tree runs the indexer and is had; a second ask of it cannot be.
pub(crate) struct ReadOnceDepsFile {
    dir: tempfile::TempDir,
    store: Option<ReadOnceStore>,
}

impl ReadOnceDepsFile {
    pub(crate) fn new() -> ReadOnceDepsFile {
        ReadOnceDepsFile {
            dir: tempfile::tempdir().unwrap(),
            store: None,
        }
    }
}

impl DepsFile for ReadOnceDepsFile {
    type Store = ReadOnceStore;

    fn exists(&self) -> bool {
        self.store.is_some()
    }

    fn open(&mut self) -> Result<&mut ReadOnceStore, Unavailable> {
        if self.store.is_none() {
            let store = SqliteDepsStore::open(&self.dir.path().join("s.deps.db")).unwrap();
            self.store = Some(ReadOnceStore {
                store,
                written: BTreeSet::new(),
            });
        }
        Ok(self.store.as_mut().unwrap())
    }

    fn close(&mut self) {
        self.store = None;
    }

    fn has_beside(&self, _file_name: &str) -> bool {
        false
    }
}

/// The store of [`ReadOnceDepsFile`].
pub(crate) struct ReadOnceStore {
    store: SqliteDepsStore,
    /// The keys an index was stored under.
    written: BTreeSet<DepsKey>,
}

impl ReadOnceStore {
    fn refused(&self, key: &DepsKey) -> Result<(), StoreError> {
        if self.written.contains(key) {
            return Err(StoreError::Sqlite("read after it was written".to_string()));
        }
        Ok(())
    }
}

impl DepsStore for ReadOnceStore {
    fn positions(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
        self.refused(key)?;
        self.store.positions(key)
    }
    fn put_positions(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError> {
        self.written.insert(key.clone());
        self.store.put_positions(key, bytes)
    }
    fn failure(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
        self.store.failure(key)
    }
    fn put_failure(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError> {
        self.store.put_failure(key, bytes)
    }
    fn places(&self, key: &DepsKey, derived: &[u8; 32]) -> Result<Option<Vec<u8>>, StoreError> {
        self.refused(key)?;
        self.store.places(key, derived)
    }
    fn put_places(
        &mut self,
        key: &DepsKey,
        derived: &[u8; 32],
        bytes: &[u8],
    ) -> Result<(), StoreError> {
        self.store.put_places(key, derived, bytes)
    }
    fn forget_failures(&mut self, tree: &Oid, language: &str) -> Result<u64, StoreError> {
        self.store.forget_failures(tree, language)
    }
    fn file_name(&self) -> String {
        self.store.file_name()
    }
}

/// Indexers for a use case's test: every indexer is found, with the version `fake 1.0`;
/// every helper is found, as `pretend-NAME`; `setup`'s copy is in the folder `copy` of
/// the user's folder, not installed. Each ask is said among the notes (`find`, `helper
/// NAME`, `setup_copy INDEXER VERSION in HOME`). Nothing is run or looked at to answer.
pub(crate) struct HeardIndexers<'h>(pub(crate) &'h Heard);

impl Indexers for HeardIndexers<'_> {
    fn find(&self, _config: &DepsConfig) -> Result<Found, Unavailable> {
        self.0.hear("find".to_string());
        Ok(Found {
            program: PathBuf::from("pretend-indexer"),
            version: "fake 1.0".to_string(),
            helpers: Vec::new(),
            by: FoundBy::Variable,
        })
    }

    fn helper(
        &self,
        helper: &Helper,
        _env: &dyn Fn(&str) -> Option<OsString>,
        _path: Option<&OsStr>,
    ) -> Option<PathBuf> {
        self.0.hear(format!("helper {}", helper.program));
        Some(PathBuf::from(format!("pretend-{}", helper.program)))
    }

    fn setup_copy(
        &self,
        home: &Path,
        _language: &'static Language,
        config: &DepsConfig,
        recipe: &SetupConfig,
    ) -> SetupCopy {
        self.0.hear(format!(
            "setup_copy {} {} in {}",
            config.indexer,
            recipe.version,
            home.display()
        ));
        SetupCopy {
            folder: home.join("copy"),
            installed: CopyState::NotInstalled,
        }
    }
}

/// Grammars' states for a use case's test: every language's library is there, as
/// `pretend-NAME`. Each ask is said among the notes (`grammar_state NAME`). Nothing is
/// looked at to answer.
pub(crate) struct HeardGrammars<'h>(pub(crate) &'h Heard);

impl GrammarStates for HeardGrammars<'_> {
    fn state(&self, language: &'static Language) -> GrammarFound {
        self.0.hear(format!("grammar_state {}", language.name));
        GrammarFound::There(PathBuf::from(format!("pretend-{}", language.name)))
    }
}

/// An environment for a use case's test: no variable is set, and the user's folder is
/// `home`. Each ask is said among the notes (`var NAME`, `user_folder`).
pub(crate) struct HeardEnvironment<'h> {
    heard: &'h Heard,
    home: Option<PathBuf>,
}

impl<'h> HeardEnvironment<'h> {
    /// The environment whose user's folder is `home`, saying its asks to `heard`.
    pub(crate) fn new(heard: &'h Heard, home: Option<PathBuf>) -> HeardEnvironment<'h> {
        HeardEnvironment { heard, home }
    }
}

impl Environment for HeardEnvironment<'_> {
    fn var(&self, name: &str) -> Option<OsString> {
        self.heard.hear(format!("var {name}"));
        None
    }

    fn user_folder(&self) -> Option<PathBuf> {
        self.heard.hear("user_folder".to_string());
        self.home.clone()
    }
}

/// An installer for a use case's test that fetches and writes nothing: each language
/// asked is said among the notes (`setup INDEXER VERSION in HOME`); it then says the line
/// `a line before the step`, and checks that the line has reached the notes before it
/// goes on (`the installer found the line said`), panicking if it has not. It fails with
/// `fails` when given, else installs into the folder `copy` of the user's folder.
pub(crate) struct HeardInstaller<'h> {
    heard: &'h Heard,
    fails: Option<InstallFailure>,
}

impl<'h> HeardInstaller<'h> {
    /// The installer that says its calls to `heard` and fails with `fails`, if any.
    pub(crate) fn new(heard: &'h Heard, fails: Option<InstallFailure>) -> HeardInstaller<'h> {
        HeardInstaller { heard, fails }
    }
}

impl Installer for HeardInstaller<'_> {
    fn setup(&self, asked: &Install<'_>, say: &dyn Fn(&str)) -> Result<Installed, InstallFailure> {
        self.heard.hear(format!(
            "setup {} {} in {}",
            asked.config.indexer,
            asked.recipe.version,
            asked.home.display()
        ));
        let line = "a line before the step";
        say(line);
        assert_eq!(
            self.heard.last(),
            Some(format!("say {line}")),
            "the line said had not reached the lines before the installer went on"
        );
        self.heard
            .hear("the installer found the line said".to_string());
        match &self.fails {
            Some(why) => Err(why.clone()),
            None => Ok(Installed {
                done: SetupDone::Installed,
                folder: asked.home.join("copy"),
            }),
        }
    }
}

/// How the lines of a [`HeardSaid`] end.
#[derive(Clone, Copy)]
pub(crate) enum Ending {
    /// Every line is written.
    Writing,
    /// The reader went away.
    ReaderGone,
    /// A line could not be written: `the disk is full`.
    NotWritten,
}

/// The lines of `setup` for a use case's test, written nowhere: each is said among the
/// notes (`say LINE`, `installed INDEXER VERSION DONE in FOLDER`, `ended`), and the
/// writing ends as `ending` says.
pub(crate) struct HeardSaid<'h> {
    heard: &'h Heard,
    ending: Ending,
}

impl<'h> HeardSaid<'h> {
    /// The lines that say themselves to `heard` and end as `ending` says.
    pub(crate) fn new(heard: &'h Heard, ending: Ending) -> HeardSaid<'h> {
        HeardSaid { heard, ending }
    }
}

impl Said for HeardSaid<'_> {
    fn say(&self, line: &str) {
        self.heard.hear(format!("say {line}"));
    }

    fn installed(&self, indexer: &str, version: &str, installed: &Installed) {
        self.heard.hear(format!(
            "installed {indexer} {version} {:?} in {}",
            installed.done,
            installed.folder.display()
        ));
    }

    fn ended(&self) -> Option<Ended> {
        self.heard.hear("ended".to_string());
        match self.ending {
            Ending::Writing => None,
            Ending::ReaderGone => Some(Ended::ReaderGone),
            Ending::NotWritten => {
                Some(Ended::NotWritten(std::io::Error::other("the disk is full")))
            }
        }
    }
}

/// A workplace for a use case's test that touches no disk and starts no program: it says
/// among the notes when its lock is taken (`lock`) and dropped (`release`), each run
/// (`run`) and each error output kept (`keep_errors`). A run hands back `index` when it
/// is `Ok`, else fails for its reason with an error output, naming no file; a run on a
/// tree with edits laid over it hands back `edited` instead, when there is one.
pub(crate) struct PretendWorkplace<'h> {
    pub(crate) heard: &'h Heard,
    pub(crate) index: Result<Vec<u8>, Unavailable>,
    /// What a run on an edited tree hands back, when it is not `index`.
    pub(crate) edited: Option<Vec<u8>>,
    /// The paths the export would hold.
    pub(crate) exported: BTreeSet<String>,
}

/// The lock of [`PretendWorkplace`]: says `release` when dropped.
pub(crate) struct PretendLock<'h>(&'h Heard);

impl Drop for PretendLock<'_> {
    fn drop(&mut self) {
        self.0.hear("release".to_string());
    }
}

impl<'h> Workplace for PretendWorkplace<'h> {
    type Lock = PretendLock<'h>;

    fn lock(&self, _tree: &Oid) -> Result<PretendLock<'h>, Unavailable> {
        self.heard.hear("lock".to_string());
        Ok(PretendLock(self.heard))
    }

    fn run(&self, run: &ToRun<'_>) -> Result<Ran, Unavailable> {
        self.heard.hear("run".to_string());
        let index = match (&self.edited, run.kind) {
            (Some(edited), RunKind::Edited) => Ok(edited.clone()),
            _ => self.index.clone(),
        };
        let result = index.map_err(|why| RunFailure {
            why,
            named: None,
            tail: b"it failed\n".to_vec(),
            signalled: false,
            engine: false,
        });
        Ok(Ran {
            result,
            exported: self.exported.clone(),
            unexported: None,
            removed: Ok(()),
        })
    }

    fn keep_errors(&self, _tree: &Oid, _tail: &[u8]) {
        self.heard.hear("keep_errors".to_string());
    }
}

/// The three stand-in ports of the dependency half, kept together for a use case that is
/// lent them for one call: [`HeardDepsFile`], [`PretendWorkplace`] and [`HeardIndexers`],
/// each saying its calls to the same notes.
pub(crate) struct HeardHalf<'h> {
    pub(crate) deps: HeardDepsFile<'h>,
    pub(crate) workplace: PretendWorkplace<'h>,
    pub(crate) indexers: HeardIndexers<'h>,
}

impl<'h> HeardHalf<'h> {
    /// A dependency file not yet made, and a workplace whose run gives `index` and whose
    /// export would hold `exported`, saying their calls to `heard`.
    pub(crate) fn new(
        heard: &'h Heard,
        index: Result<Vec<u8>, Unavailable>,
        exported: &[&str],
    ) -> HeardHalf<'h> {
        HeardHalf {
            deps: HeardDepsFile::new(heard),
            workplace: PretendWorkplace {
                heard,
                index,
                edited: None,
                exported: exported.iter().map(|path| path.to_string()).collect(),
            },
            indexers: HeardIndexers(heard),
        }
    }

    /// The same half, whose workplace hands back `index` for a run on an edited tree.
    pub(crate) fn edited(mut self, index: Vec<u8>) -> HeardHalf<'h> {
        self.workplace.edited = Some(index);
        self
    }

    /// What a use case asks the half through, lent for one call.
    pub(crate) fn asking(
        &mut self,
    ) -> Asking<'_, HeardDepsFile<'h>, PretendWorkplace<'h>, HeardIndexers<'h>> {
        Asking {
            deps: &mut self.deps,
            workplace: &self.workplace,
            indexers: &self.indexers,
        }
    }
}

/// The bench's repository for a use case's test that must tell which blobs a step looks
/// up: every call is the repository's, and each `blob_at` is kept as `blob_at PATH`, in
/// the order asked. (The notes cannot keep them: a repository is shared between threads.)
pub(crate) struct HeardRepo<'r> {
    repo: &'r Repo,
    blobs: Mutex<Vec<String>>,
}

impl<'r> HeardRepo<'r> {
    /// `repo`, with nothing looked up yet.
    pub(crate) fn new(repo: &'r Repo) -> HeardRepo<'r> {
        HeardRepo {
            repo,
            blobs: Mutex::new(Vec::new()),
        }
    }

    /// Every `blob_at` asked so far, in order.
    pub(crate) fn blobs_asked(&self) -> Vec<String> {
        self.blobs.lock().unwrap().clone()
    }
}

impl Repository for HeardRepo<'_> {
    type Reader<'a>
        = <Repo as Repository>::Reader<'a>
    where
        Self: 'a;

    fn reader(&self) -> Self::Reader<'_> {
        self.repo.reader()
    }
    fn folder(&self) -> Option<&Folder> {
        Repository::folder(self.repo)
    }
    fn folder_of(&self, commit: &CommitId) -> Option<&Folder> {
        Repository::folder_of(self.repo, commit)
    }
    fn files_at(&self, commit: &CommitId, ignore: &IgnoreSet) -> Result<TreeListing, Error> {
        Repository::files_at(self.repo, commit, ignore)
    }
    fn changed_paths(&self, from: Option<&CommitId>, to: &CommitId) -> Result<Vec<Change>, Error> {
        Repository::changed_paths(self.repo, from, to)
    }
    fn tree_id(&self, commit: &CommitId) -> Result<Oid, Error> {
        Repository::tree_id(self.repo, commit)
    }
    fn blob_at(&self, commit: &CommitId, path: &str) -> Result<Option<BlobId>, Error> {
        self.blobs.lock().unwrap().push(format!("blob_at {path}"));
        Repository::blob_at(self.repo, commit, path)
    }
    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error> {
        Repository::read_blob(self.repo, blob)
    }
    fn within_limit(&self, blob: Option<BlobId>) -> Result<Option<BlobId>, Error> {
        Repository::within_limit(self.repo, blob)
    }
    fn has_all_parents(&self, commit: &CommitId) -> Result<bool, Error> {
        Repository::has_all_parents(self.repo, commit)
    }
    fn walk(&self, tips: &[CommitId]) -> Result<Vec<CommitInfo>, Error> {
        Repository::walk(self.repo, tips)
    }
}

/// Revisions for a use case's test, resolved in the bench's repository as the command
/// line resolves them, each ask said among the notes (`commit_of REV`).
pub(crate) struct HeardRevisions<'h> {
    pub(crate) heard: &'h Heard,
    pub(crate) repo: &'h Repo,
}

impl TypedRevisions for HeardRevisions<'_> {
    fn commit_of(&self, typed: &str) -> Result<CommitId, crate::error::Error> {
        self.heard.hear(format!("commit_of {typed}"));
        Ok(self.repo.resolve(typed)?)
    }
}

/// The store of a bench for a use case's test that opens it at its first need: the
/// bench's own store, opened the first time it is asked for, which is said among the
/// notes (`store_opened`).
pub(crate) struct HeardStoreFile<'h> {
    pub(crate) heard: &'h Heard,
    pub(crate) env: &'h Env,
    store: Option<SqliteStore>,
}

impl<'h> HeardStoreFile<'h> {
    /// The store of `env`, not yet opened, that says its opening to `heard`.
    pub(crate) fn new(heard: &'h Heard, env: &'h Env) -> HeardStoreFile<'h> {
        HeardStoreFile {
            heard,
            env,
            store: None,
        }
    }
}

impl StoreFile for HeardStoreFile<'_> {
    type Store = SqliteStore;

    fn open(&mut self) -> Result<&mut SqliteStore, crate::error::Error> {
        if self.store.is_none() {
            self.heard.hear("store_opened".to_string());
            self.store = Some(self.env.open_store()?);
        }
        Ok(self.store.as_mut().unwrap())
    }
}

/// A working folder for a use case's test that reads and writes no disk: it cannot read
/// the working folder (`read_on` panics, naming [`HeardDisk`], which can); each ask
/// of the inputs changed is said among the notes (`inputs_changed`, with the twelve first digits
/// of the base), and answered with `changed`; each file's bytes asked (`file_bytes PATH`)
/// is not found; each link asked (`link_on_the_way PATH`) is none; each write of a rename
/// (`write_all`, then the paths written) succeeds.
pub(crate) struct HeardFolder<'h> {
    pub(crate) heard: &'h Heard,
    pub(crate) changed: Vec<String>,
}

impl WorkingFolder for HeardFolder<'_> {
    fn read_on(&self, base: &CommitId) -> Result<Folder, crate::error::Error> {
        panic!(
            "HeardFolder cannot read the working folder on {}: a test of a use case that \
             reads it uses HeardDisk",
            base.0.to_hex()
        )
    }

    fn inputs_changed(
        &self,
        base: &CommitId,
        _shown: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<String>, crate::error::Error> {
        self.heard
            .hear(format!("inputs_changed {}", &base.0.to_hex()[..12]));
        Ok(self.changed.clone())
    }

    fn file_bytes(&self, path: &str) -> std::io::Result<Vec<u8>> {
        self.heard.hear(format!("file_bytes {path}"));
        Err(std::io::ErrorKind::NotFound.into())
    }

    fn link_on_the_way(&self, path: &str) -> Option<String> {
        self.heard.hear(format!("link_on_the_way {path}"));
        None
    }

    fn write_all(
        &self,
        _head: &BTreeMap<String, Vec<u8>>,
        edited: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), WriteFailure> {
        let paths: Vec<&str> = edited.keys().map(String::as_str).collect();
        self.heard.hear(format!("write_all {}", paths.join(" ")));
        Ok(())
    }
}

/// PATHs as typed for a use case's test, each ask said among the notes
/// (`path_from_root PATH`): one that begins with `..` is outside the repository, any other
/// is its own path from the root, `.` the root.
pub(crate) struct HeardPaths<'h>(pub(crate) &'h Heard);

impl TypedPaths for HeardPaths<'_> {
    fn path_from_root(&self, typed: &str) -> Result<String, crate::error::Error> {
        self.0.hear(format!("path_from_root {typed}"));
        match typed {
            "." => Ok(String::new()),
            outside if outside.starts_with("..") => Err(crate::error::Error::PathOutside {
                path: typed.to_string(),
            }),
            path => Ok(path.to_string()),
        }
    }
}

/// A clock for a use case's test: each read is said among the notes (`now`), and the n-th
/// read is n squared milliseconds after the first moment, so that each span between two
/// reads is its own: the first two reads are 3 ms apart, the third and fourth 7 ms.
pub(crate) struct HeardClock<'h> {
    heard: &'h Heard,
    start: Instant,
    reads: Cell<u64>,
}

impl<'h> HeardClock<'h> {
    /// A clock not yet read, that says its reads to `heard`.
    pub(crate) fn new(heard: &'h Heard) -> HeardClock<'h> {
        HeardClock {
            heard,
            start: Instant::now(),
            reads: Cell::new(0),
        }
    }
}

impl Clock for HeardClock<'_> {
    fn now(&self) -> Instant {
        self.heard.hear("now".to_string());
        let n = self.reads.get() + 1;
        self.reads.set(n);
        self.start + Duration::from_millis(n * n)
    }
}

/// The working folder of a bench on the disk, for a use case's test that reads and writes
/// it: every call is the disk's, and each is said among the notes first, as
/// [`HeardFolder`] says its own (`read_on`, `inputs_changed`, `file_bytes PATH`,
/// `link_on_the_way PATH`, `write_all` then the paths written).
pub(crate) struct HeardDisk<'h> {
    pub(crate) heard: &'h Heard,
    pub(crate) disk: DiskFolder<'h>,
}

impl WorkingFolder for HeardDisk<'_> {
    fn read_on(&self, base: &CommitId) -> Result<Folder, crate::error::Error> {
        self.heard
            .hear(format!("read_on {}", &base.0.to_hex()[..12]));
        self.disk.read_on(base)
    }

    fn inputs_changed(
        &self,
        base: &CommitId,
        shown: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<String>, crate::error::Error> {
        self.heard
            .hear(format!("inputs_changed {}", &base.0.to_hex()[..12]));
        self.disk.inputs_changed(base, shown)
    }

    fn file_bytes(&self, path: &str) -> std::io::Result<Vec<u8>> {
        self.heard.hear(format!("file_bytes {path}"));
        self.disk.file_bytes(path)
    }

    fn link_on_the_way(&self, path: &str) -> Option<String> {
        self.heard.hear(format!("link_on_the_way {path}"));
        self.disk.link_on_the_way(path)
    }

    fn write_all(
        &self,
        head: &BTreeMap<String, Vec<u8>>,
        edited: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), WriteFailure> {
        let paths: Vec<&str> = edited.keys().map(String::as_str).collect();
        self.heard.hear(format!("write_all {}", paths.join(" ")));
        self.disk.write_all(head, edited)
    }
}
