//! `index`: the history reachable from the revisions named, indexed into the store, and
//! with `--deps` the dependency half of each of them.

use std::collections::BTreeSet;

use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::reports::index::{Indexed, RevisionHalves};
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::Notes;
use crate::ports::reading::{Reading, RepoView};
use crate::ports::typed_revisions::TypedRevisions;
use crate::usecases::deps_half::{self, forget_failures};
use crate::usecases::index_history::index_revs;

/// What `index` is asked.
pub(crate) struct Request {
    /// The commits of `revisions`, already resolved, in the same order.
    pub(crate) tips: Vec<CommitId>,
    /// The revisions as typed (`HEAD` when none was): each half is asked of its revision
    /// resolved again, and a half that cannot be had names it.
    pub(crate) revisions: Vec<String>,
    /// `--deps`: the dependency half of each revision is asked, the indexer may run, and
    /// the half is needed.
    pub(crate) deps: Option<DepsArgs>,
    pub(crate) retry: Retry,
}

/// Whether the failures remembered for a revision's tree are forgotten before its half is
/// asked (`--retry`), so that the indexer runs again.
#[derive(Clone, Copy)]
pub(crate) enum Retry {
    KeepFailures,
    ForgetFailures,
}

/// Indexes the history reachable from the tips and says so; with `deps`, then asks the
/// dependency half of each revision, resolved again as typed, once a commit, in the order
/// given, after forgetting the failures remembered for its tree when asked to retry. The
/// first half that cannot be had fails the command, and the history indexed stays.
pub(crate) fn index<R, S, N, D, W, I, T, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    typed_revisions: &T,
    request: &Request,
) -> Result<Indexed, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    T: TypedRevisions,
    G: Grammars,
{
    let history = index_revs(reading, &request.tips)?;
    let halves = match &request.deps {
        Some(args) => Some(halves_of_each(
            &reading.view,
            asking,
            typed_revisions,
            request,
            args,
        )?),
        None => None,
    };
    Ok(Indexed { history, halves })
}

/// The halves of each revision of `request`, a commit named twice once, under its first
/// name; with [`Retry::ForgetFailures`], the failures remembered for a revision's tree
/// forgotten just before its half is asked.
fn halves_of_each<R, N, D, W, I, T, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    typed_revisions: &T,
    request: &Request,
    args: &DepsArgs,
) -> Result<Vec<RevisionHalves>, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    T: TypedRevisions,
    G: Grammars,
{
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for revision in &request.revisions {
        let commit = typed_revisions.commit_of(revision)?;
        if !seen.insert(commit.0.to_hex()) {
            continue;
        }
        if let Retry::ForgetFailures = request.retry {
            forget_failures(view, asking, &commit, revision)?;
        }
        let languages =
            deps_half::halves(view, asking, &commit, revision, args, Without::LeaveOutDeps)?;
        out.push(RevisionHalves {
            revision: revision.clone(),
            commit,
            languages,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::testing::{At, FakeIndex};
    use sorcerer_leyline_testkit::TestRepo;

    use sorcerer_leyline_deps::domain::unavailable::Unavailable;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardHalf};
    use crate::adapters::typed_revision::EnvTypedRevisions;

    const A: &str = "def target():\n    return 1\n";
    const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

    /// A repository whose one commit holds `a.py` and `b.py`, `caller` calling `target`.
    fn repo_ab() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B);
        repo.commit("ab");
        repo
    }

    /// What the indexer says of `a.py` and `b.py`.
    fn index_ab() -> Vec<u8> {
        let language = sorcerer_leyline_lang::domain::registry::for_path("a.py").unwrap();
        FakeIndex::new(language, &[("a.py", A), ("b.py", B)])
            .refer(At("b.py", "target", 2), "a.py:target")
            .scip()
    }

    /// What `index` of `revisions` (resolved as the wiring does) gives for each of
    /// `asked`, the `--deps` and `--retry` of one command, over one store and one
    /// dependency file whose indexer's run gives `ran`; and the notes heard, the ports'
    /// calls among them, in order.
    fn index_each(
        revisions: &[&str],
        asked: Vec<(Option<DepsArgs>, Retry)>,
        ran: Result<Vec<u8>, Unavailable>,
    ) -> (Vec<Result<Indexed, Error>>, Vec<String>) {
        let mut bench = Bench::new(repo_ab());
        let tips: Vec<_> = revisions
            .iter()
            .map(|r| bench.env.resolve(r).unwrap())
            .collect();
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let mut half = HeardHalf::new(&heard, ran, &["a.py", "b.py"]);
        let mut answers = Vec::new();
        for (deps, retry) in asked {
            let request = Request {
                tips: tips.clone(),
                revisions: revisions.iter().map(|r| r.to_string()).collect(),
                deps,
                retry,
            };
            answers.push(index(
                &mut bench.reading(&mut store, &heard),
                &mut half.asking(),
                &EnvTypedRevisions::new(&bench.env),
                &request,
            ));
        }
        drop(half);
        (answers, heard.notes())
    }

    /// `index_each` asked once.
    fn index_of(
        revisions: &[&str],
        deps: Option<DepsArgs>,
        retry: Retry,
    ) -> (Result<Indexed, Error>, Vec<String>) {
        let (mut answers, heard) = index_each(revisions, vec![(deps, retry)], Ok(index_ab()));
        (answers.remove(0), heard)
    }

    /// Asked to run, naming the indexer's errors, as `index --deps` asks.
    fn deps() -> Option<DepsArgs> {
        Some(DepsArgs {
            run: true,
            budget_seconds: 60,
            errors_file: true,
        })
    }

    #[test]
    fn without_deps_only_the_history_is_indexed_and_said() {
        let (indexed, heard) = index_of(&["HEAD"], None, Retry::KeepFailures);
        let indexed = indexed.unwrap();
        assert_eq!(indexed.history.commits, 1);
        assert!(indexed.halves.is_none());
        assert_eq!(heard, ["history_indexed 1"]);
    }

    #[test]
    fn a_commit_named_twice_is_asked_once_under_its_first_name_after_the_history() {
        let (indexed, heard) = index_of(&["HEAD", "HEAD"], deps(), Retry::KeepFailures);
        let halves = indexed.unwrap().halves.expect("the halves asked");
        assert_eq!(halves.len(), 1);
        assert_eq!(halves[0].revision, "HEAD");
        assert_eq!(halves[0].languages.len(), 1);
        assert!(halves[0].languages[0].1.is_ok());
        assert_eq!(heard[..3], ["history_indexed 1", "deps_opened", "find"]);
        let runs = heard.iter().filter(|n| *n == "run").count();
        assert_eq!(runs, 1, "{heard:?}");
    }

    #[test]
    fn a_failure_is_remembered_until_retry_forgets_it_and_the_indexer_runs_again() {
        let failed = Unavailable::Failed {
            indexer: "idx".to_string(),
            reason: "it failed".to_string(),
        };
        let asked = vec![
            (deps(), Retry::KeepFailures),
            (deps(), Retry::KeepFailures),
            (deps(), Retry::ForgetFailures),
        ];
        let (answers, heard) = index_each(&["HEAD"], asked, Err(failed));
        for answer in &answers {
            assert!(
                matches!(answer, Err(Error::HalfCannotBeHad { revision, .. }) if revision == "HEAD"),
                "{:?}",
                answer.as_ref().err()
            );
        }
        // The indexer runs the first time and after the failure is forgotten, not between.
        let runs: Vec<usize> = heard
            .iter()
            .enumerate()
            .filter(|(_, n)| *n == "run")
            .map(|(i, _)| i)
            .collect();
        let indexed: Vec<usize> = heard
            .iter()
            .enumerate()
            .filter(|(_, n)| n.starts_with("history_indexed"))
            .map(|(i, _)| i)
            .collect();
        assert_eq!(runs.len(), 2, "{heard:?}");
        assert!(indexed[0] < runs[0] && runs[0] < indexed[1], "{heard:?}");
        assert!(indexed[2] < runs[1], "{heard:?}");
    }
}
