//! `defs`: a commit's definitions, after its tree is indexed into the store; those of
//! the files at or under a path when one is given.

use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::syntactic::{defs_at, index_tree};
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::paths::within;
use crate::domain::reports::defs::Defs;
use crate::error::Error;
use crate::ports::notes::Notes;
use crate::ports::reading::Reading;
use crate::ports::typed_paths::TypedPaths;

/// What `defs` is asked.
pub(crate) struct Request {
    /// The commit, already resolved: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The PATH as typed: only the definitions of the files at or under it are kept.
    /// `None` keeps every one.
    pub(crate) under: Option<String>,
}

/// Indexes the commit's tree into the store and says so, reads its definitions back, and
/// keeps those under the PATH. The PATH is made a path from the repository's root only
/// then: a PATH outside the repository fails after the index is said and the store
/// written, and a PATH that matches no file is said, as typed, after the index.
pub(crate) fn defs<R: Repository, S: Store, N: Notes, P: TypedPaths>(
    reading: &mut Reading<'_, R, S, N>,
    typed_paths: &P,
    request: &Request,
) -> Result<Defs, Error> {
    let summary = index_tree(
        reading.repo,
        &mut *reading.store,
        &request.commit,
        reading.options,
    )?;
    reading.notes.tree_indexed(&summary);
    let definitions = defs_at(
        reading.repo,
        &*reading.store,
        &request.commit,
        reading.options,
    )?;
    let definitions = match &request.under {
        Some(typed) => under_the_path(reading.notes, typed_paths, typed, definitions)?,
        None => definitions,
    };
    Ok(Defs {
        commit: request.commit.clone(),
        definitions,
        summary,
    })
}

/// The definitions of the files at or under `typed`, once it is made a path from the
/// repository's root. When none is, that no file matches is said, with the PATH as typed.
fn under_the_path<N: Notes, P: TypedPaths>(
    notes: &N,
    typed_paths: &P,
    typed: &str,
    definitions: Vec<DefAt>,
) -> Result<Vec<DefAt>, Error> {
    let from_root = typed_paths.path_from_root(typed)?;
    let kept: Vec<DefAt> = definitions
        .into_iter()
        .filter(|d| within(&d.path, &from_root))
        .collect();
    if kept.is_empty() {
        notes.no_file_matches(typed);
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use sorcerer_leyline_deps::Unavailable;
    use sorcerer_leyline_history::{Folder, HistorySummary, IndexSummary};
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::env::{Env, GlobalOptions};
    use crate::adapters::typed_path::EnvTypedPaths;
    use crate::ports::notes::{IndexerRun, Notes};
    use crate::ports::reading::Reading;

    /// The notes a use case gives, each as a word and its data, in the order given.
    #[derive(Default)]
    struct Heard(RefCell<Vec<String>>);

    impl Heard {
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

    /// A repository of two files, one under `src/`, and a store in a folder of its own.
    struct Bench {
        _repo: TestRepo,
        _store_dir: tempfile::TempDir,
        env: Env,
    }

    fn bench() -> Bench {
        let repo = TestRepo::new();
        repo.write(
            "src/shop.py",
            "def buy():\n    return 1\n\ndef sell():\n    return 2\n",
        );
        repo.write("top.py", "def main():\n    return 0\n");
        repo.commit("two files");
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

    /// `defs` at HEAD of `bench`, with `under` as typed: what it gave and the notes heard.
    fn defs_under(bench: &mut Bench, under: Option<&str>) -> (Result<Defs, Error>, Vec<String>) {
        let commit = bench.env.resolve("HEAD").unwrap();
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let mut reading = Reading {
            repo: &bench.env.repo,
            store: &mut store,
            options: &bench.env.options,
            notes: &heard,
        };
        let request = Request {
            commit,
            under: under.map(str::to_string),
        };
        let given = defs(&mut reading, &EnvTypedPaths::new(&bench.env), &request);
        (given, heard.0.into_inner())
    }

    /// Each definition kept, as `path:name`.
    fn addresses(report: &Defs) -> Vec<String> {
        report
            .definitions
            .iter()
            .map(|d| format!("{}:{}", d.path, d.def.name))
            .collect()
    }

    #[test]
    fn the_definitions_under_a_path_are_those_of_its_files_and_nothing_else_is_said() {
        let mut bench = bench();
        let (report, heard) = defs_under(&mut bench, Some("src"));
        let report = report.unwrap();
        // The file's module is a definition too, with no name.
        assert_eq!(
            addresses(&report),
            ["src/shop.py:", "src/shop.py:buy", "src/shop.py:sell"]
        );
        assert_eq!(report.summary.files, 2);
        assert_eq!(heard, ["tree_indexed 2"]);
    }

    #[test]
    fn without_a_path_every_definition_is_kept() {
        let mut bench = bench();
        let (report, heard) = defs_under(&mut bench, None);
        let report = report.unwrap();
        assert_eq!(
            addresses(&report),
            [
                "src/shop.py:",
                "src/shop.py:buy",
                "src/shop.py:sell",
                "top.py:",
                "top.py:main"
            ]
        );
        assert_eq!(heard, ["tree_indexed 2"]);
    }

    #[test]
    fn a_path_matching_no_file_is_said_once_as_typed_after_the_index() {
        let mut bench = bench();
        let (report, heard) = defs_under(&mut bench, Some("./no/such/"));
        let report = report.unwrap();
        assert!(report.definitions.is_empty());
        assert_eq!(heard, ["tree_indexed 2", "no_file_matches ./no/such/"]);
    }

    #[test]
    fn a_path_outside_the_repository_fails_after_the_index_is_said() {
        let mut bench = bench();
        let (failed, heard) = defs_under(&mut bench, Some("../elsewhere"));
        assert!(
            matches!(failed, Err(Error::PathOutside { ref path }) if path == "../elsewhere"),
            "{:?}",
            failed.err()
        );
        assert_eq!(heard, ["tree_indexed 2"]);
    }
}
