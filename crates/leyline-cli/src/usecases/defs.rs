//! `defs`: a commit's definitions, after its tree is indexed into the store; those of
//! the files at or under a path when one is given.

use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::syntactic::{defs_at, index_tree};
use sorcerer_leyline_lang::ports::grammars::Grammars;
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
    /// The PATH as typed, whose files' definitions alone are kept; `None` keeps every one.
    pub(crate) typed_path: Option<String>,
}

/// Indexes the commit's tree into the store and says so, reads its definitions back, and
/// keeps those under the PATH. The PATH is made a path from the repository's root only
/// then: a PATH outside the repository fails after the index is said and the store
/// written, and a PATH that matches no file is said, as typed, after the index.
pub(crate) fn defs<R: Repository, S: Store, N: Notes, P: TypedPaths, G: Grammars>(
    reading: &mut Reading<'_, R, S, N, G>,
    typed_paths: &P,
    request: &Request,
) -> Result<Defs, Error> {
    let view = &reading.view;
    let summary = index_tree(
        view.repo,
        &mut *reading.store,
        view.grammars,
        &request.commit,
        view.options,
    )?;
    view.notes.tree_indexed(&summary);
    let definitions = defs_at(view.repo, &*reading.store, &request.commit, view.options)?;
    let definitions = match &request.typed_path {
        Some(typed) => under_the_path(view.notes, typed_paths, typed, definitions)?,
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
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard};
    use crate::adapters::typed_path::EnvTypedPaths;

    /// A repository of two files, one under `src/`.
    fn two_files() -> TestRepo {
        let repo = TestRepo::new();
        repo.write(
            "src/shop.py",
            "def buy():\n    return 1\n\ndef sell():\n    return 2\n",
        );
        repo.write("top.py", "def main():\n    return 0\n");
        repo.commit("two files");
        repo
    }

    /// `defs` at HEAD of [`two_files`], with `typed_path`: what it gave and the notes heard.
    fn defs_under(typed_path: Option<&str>) -> (Result<Defs, Error>, Vec<String>) {
        let mut bench = Bench::new(two_files());
        let commit = bench.env.resolve("HEAD").unwrap();
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let request = Request {
            commit,
            typed_path: typed_path.map(str::to_string),
        };
        let given = defs(
            &mut bench.reading(&mut store, &heard),
            &EnvTypedPaths::new(&bench.env),
            &request,
        );
        (given, heard.notes())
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
        let (report, heard) = defs_under(Some("src"));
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
        let (report, heard) = defs_under(None);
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
        let (report, heard) = defs_under(Some("./no/such/"));
        let report = report.unwrap();
        assert!(report.definitions.is_empty());
        assert_eq!(heard, ["tree_indexed 2", "no_file_matches ./no/such/"]);
    }

    #[test]
    fn a_path_outside_the_repository_fails_after_the_index_is_said() {
        let (failed, heard) = defs_under(Some("../elsewhere"));
        assert!(
            matches!(failed, Err(Error::PathOutside { ref path }) if path == "../elsewhere"),
            "{:?}",
            failed.err()
        );
        assert_eq!(heard, ["tree_indexed 2"]);
    }
}
