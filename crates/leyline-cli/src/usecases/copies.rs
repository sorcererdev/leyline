//! `copies`: the definitions of the same shape as the one a target names at a commit,
//! once the history reachable from it is indexed.

use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::syntactic::language_files;
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::registry::for_path;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::reports::copies::Copies;
use crate::error::Error;
use crate::ports::notes::Notes;
use crate::ports::reading::{Reading, RepoView};
use crate::usecases::index_history::index_revs;
use crate::usecases::lineage::tracked;

/// What `copies` is asked.
pub(crate) struct Request {
    /// The commit, already resolved: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The target as typed: an address, a name, or a hex prefix of a shape or skeleton.
    pub(crate) target: String,
}

/// Indexes the history reachable from the commit and says so, finds the definition the
/// target names there (none or several fail, after the history is said), and the other
/// definitions of its shape; last, how many files of its language were not read.
pub(crate) fn copies<R, S, N, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    request: &Request,
) -> Result<Copies, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    G: Grammars,
{
    index_revs(reading, std::slice::from_ref(&request.commit))?;
    let (defs, _, at) = tracked(reading, &request.commit, &request.target)?;
    let found = of_the_same_shape(&defs, at);
    let unread = unread_of_its_language(&reading.view, &request.commit, &defs[at])?;
    Ok(Copies {
        commit: request.commit.clone(),
        address: address(&defs[at].path, &defs[at].def.name),
        found,
        unread,
    })
}

/// The addresses of the definitions of `defs` but the one at `at` whose shape is its
/// shape, sorted.
fn of_the_same_shape(defs: &[DefAt], at: usize) -> Vec<String> {
    let shape = defs[at].def.shape;
    let mut found: Vec<String> = defs
        .iter()
        .enumerate()
        .filter(|(j, d)| *j != at && d.def.shape == shape)
        .map(|(_, d)| address(&d.path, &d.def.name))
        .collect();
    found.sort();
    found
}

/// How many files of the language of `definition` were not read at `commit`. A copy is
/// in the definition's language: the unread files of another do not count.
fn unread_of_its_language<R: Repository, N, G>(
    view: &RepoView<'_, R, N, G>,
    commit: &CommitId,
    definition: &DefAt,
) -> Result<u32, Error> {
    let language = definition.language.as_str();
    Ok(language_files(view.repo, commit, view.options)?
        .unread
        .iter()
        .filter(|path| for_path(path).is_some_and(|l| l.name == language))
        .count() as u32)
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard};

    /// One commit: `f` in `a.py` and `g` in `b.py` alike but for their names, `h` not.
    fn alike() -> TestRepo {
        let repo = TestRepo::new();
        repo.write(
            "a.py",
            "def f(x):\n    return [x, 1]\n\ndef h():\n    return 2\n",
        )
        .write("b.py", "def g(x):\n    # the same\n    return [x, 1]\n");
        repo.commit("one");
        repo
    }

    /// What `copies` of `target` at HEAD of `bench` gives, and the notes heard.
    fn copies_at_head(bench: &mut Bench, target: &str) -> (Result<Copies, Error>, Vec<String>) {
        let commit = bench.env.resolve("HEAD").unwrap();
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let request = Request {
            commit,
            target: target.to_string(),
        };
        let found = copies(&mut bench.reading(&mut store, &heard), &request);
        (found, heard.notes())
    }

    #[test]
    fn the_definitions_of_the_same_shape_after_the_history_is_said() {
        let mut bench = Bench::new(alike());
        let (found, heard) = copies_at_head(&mut bench, "f");
        let found = found.unwrap();
        assert_eq!(heard, ["history_indexed 1"]);
        assert_eq!(found.address, "a.py:f");
        assert_eq!(found.found, ["b.py:g"]);
        assert_eq!(found.unread, 0);
        let answer = found.answer(None);
        assert!(answer.complete);
        assert_eq!(answer.question, "copies");
    }

    #[test]
    fn a_target_that_names_nothing_fails_after_the_history_is_said() {
        let mut bench = Bench::new(alike());
        let (found, heard) = copies_at_head(&mut bench, "nosuch");
        assert!(
            matches!(&found, Err(Error::NotOne { target, .. }) if target == "nosuch"),
            "{:?}",
            found.err()
        );
        assert_eq!(heard, ["history_indexed 1"]);
    }
}
