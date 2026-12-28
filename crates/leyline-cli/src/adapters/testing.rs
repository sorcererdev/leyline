//! For the use cases' tests: notes that keep what they are told, and a bench that wires a
//! testkit repository and a store in a folder of its own into what a use case reads.

use std::cell::RefCell;

use sorcerer_leyline_deps::Unavailable;
use sorcerer_leyline_history::{Folder, HistorySummary, IndexSummary, Repo};
use sorcerer_leyline_store::SqliteStore;
use sorcerer_leyline_testkit::TestRepo;

use crate::adapters::env::{Env, GlobalOptions};
use crate::ports::notes::{IndexerRun, Notes};
use crate::ports::reading::{Reading, RepoView};

/// The notes a use case gives, each as its method's name and the data it names, in the
/// order given: `tree_indexed 2` for a tree of two files, `no_file_matches src`.
#[derive(Default)]
pub(crate) struct Heard(RefCell<Vec<String>>);

impl Heard {
    /// Every note heard, in order.
    pub(crate) fn notes(self) -> Vec<String> {
        self.0.into_inner()
    }

    fn hear(&self, note: String) {
        self.0.borrow_mut().push(note);
    }
}

impl Notes for Heard {
    fn folder_read(&self, folder: &Folder) {
        self.hear(format!("folder_read {:?} {:?}", folder.held, folder.broken));
    }
    fn tree_indexed(&self, summary: &IndexSummary) {
        self.hear(format!("tree_indexed {}", summary.files));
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
    /// (from `self.env.open_store()`), and `notes`.
    pub(crate) fn reading<'a, N>(
        &'a self,
        store: &'a mut SqliteStore,
        notes: &'a N,
    ) -> Reading<'a, Repo, SqliteStore, N> {
        Reading {
            view: self.view(notes),
            store,
        }
    }

    /// What a use case reads through when it opens no store: the bench's repository and
    /// options, and `notes`.
    pub(crate) fn view<'a, N>(&'a self, notes: &'a N) -> RepoView<'a, Repo, N> {
        RepoView {
            repo: &self.env.repo,
            options: &self.env.options,
            notes,
        }
    }
}
