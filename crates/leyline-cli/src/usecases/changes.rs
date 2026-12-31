//! `changes`: each commit that changed the definition a target names at a commit, since a
//! revision or since it began, once the history reachable from both is indexed.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::lookup::events_at;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::domain::lineage::{Event, EventKind, LineageId};
use sorcerer_leyline_store::domain::oid::Oid;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::reports::changes::{Changes, CommitEvents};
use crate::error::Error;
use crate::ports::notes::Notes;
use crate::ports::reading::Reading;
use crate::ports::typed_revisions::TypedRevisions;
use crate::usecases::lineage::traced;

/// What `changes` is asked.
pub(crate) struct Request {
    /// The commit, already resolved: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// `--since`: the commits with an event of the lineage there are left out.
    pub(crate) since: Option<Since>,
    /// The target as typed: an address, a name, or a hex prefix of a shape or skeleton.
    pub(crate) target: String,
}

/// The revision of `--since`, as typed and as first resolved.
pub(crate) struct Since {
    pub(crate) typed: String,
    pub(crate) commit: CommitId,
}

/// Indexes the history reachable from the commit and `--since` and says so, finds the
/// definition the target names at the commit (none or several fail, after the history
/// is said), its events and their commits' times; with `--since`, resolves it again and
/// leaves out the commits with an event of the lineage there. The answer depends on a
/// shallow history's depth without `--since`, or when a commit listed created the
/// definition.
pub(crate) fn changes<R, S, N, T, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    typed_revisions: &T,
    request: &Request,
) -> Result<Changes, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    T: TypedRevisions,
    G: Grammars,
{
    let mut tips = vec![request.commit.clone()];
    tips.extend(request.since.iter().map(|since| since.commit.clone()));
    let traced = traced(reading, &tips, &request.commit, &request.target)?;
    let before = commits_at_since(reading, typed_revisions, traced.id, request.since.as_ref())?;
    let commits = by_commit(traced.events, &traced.times, &before);
    let creates = commits
        .iter()
        .any(|c| c.events.iter().any(|e| e.kind == EventKind::Created));
    Ok(Changes {
        commit: request.commit.clone(),
        address: traced.address,
        commits,
        shallow: traced.shallow && (request.since.is_none() || creates),
    })
}

/// The commits with an event of the lineage `id` at `--since`, which is resolved again
/// from what was typed; none without `--since`.
fn commits_at_since<R, S, N, T, G>(
    reading: &Reading<'_, R, S, N, G>,
    typed_revisions: &T,
    id: LineageId,
    since: Option<&Since>,
) -> Result<BTreeSet<Oid>, Error>
where
    R: Repository,
    S: Store + LineageStore,
    T: TypedRevisions,
{
    let Some(since) = since else {
        return Ok(BTreeSet::new());
    };
    let commit = typed_revisions.commit_of(&since.typed)?;
    Ok(events_at(reading.view.repo, &*reading.store, id, &commit)?
        .into_iter()
        .map(|e| e.commit)
        .collect())
}

/// The commits of `events`, each with its events and its time, in the order of the
/// events, leaving out those in `before`.
fn by_commit(
    events: Vec<Event>,
    times: &BTreeMap<Oid, i64>,
    before: &BTreeSet<Oid>,
) -> Vec<CommitEvents> {
    let mut order: Vec<CommitEvents> = Vec::new();
    for e in events {
        match order.iter_mut().find(|c| c.commit == e.commit) {
            Some(of) => of.events.push(e),
            None => order.push(CommitEvents {
                commit: e.commit.clone(),
                seconds: times[&e.commit],
                events: vec![e],
            }),
        }
    }
    order.retain(|c| !before.contains(&c.commit));
    order
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardRevisions};

    /// A repository of two commits: the second changes the body of `f`.
    fn two_commits() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("a.py", "def f():\n    return 1\n");
        repo.commit("one");
        repo.write("a.py", "def f():\n    return 2\n");
        repo.commit("two");
        repo
    }

    /// What `changes` of `f` at HEAD of `bench` gives since `since`, and the notes heard,
    /// the revisions asked again among them.
    fn changes_of_f(bench: &mut Bench, since: Option<&str>) -> (Changes, Vec<String>) {
        let commit = bench.env.resolve("HEAD").unwrap();
        let since = since.map(|typed| Since {
            commit: bench.env.resolve(typed).unwrap(),
            typed: typed.to_string(),
        });
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let revisions = HeardRevisions {
            heard: &heard,
            repo: &bench.env.repo,
        };
        let request = Request {
            commit,
            since,
            target: "f".to_string(),
        };
        let found = changes(&mut bench.reading(&mut store, &heard), &revisions, &request);
        (found.unwrap(), heard.notes())
    }

    fn kinds(changes: &Changes) -> Vec<Vec<&'static str>> {
        changes.commits.iter().map(CommitEvents::kinds).collect()
    }

    #[test]
    fn every_commit_since_the_definition_began() {
        let mut bench = Bench::new(two_commits());
        let (found, heard) = changes_of_f(&mut bench, None);
        assert_eq!(heard, ["history_indexed 2"]);
        assert_eq!(found.address, "a.py:f");
        assert_eq!(kinds(&found), [vec!["created"], vec!["body_changed"]]);
        assert!(!found.shallow);
    }

    /// `--since` is resolved again after the history is said, and its commits are left
    /// out.
    #[test]
    fn since_a_revision_its_commits_are_left_out() {
        let mut bench = Bench::new(two_commits());
        let (found, heard) = changes_of_f(&mut bench, Some("HEAD~1"));
        assert_eq!(heard, ["history_indexed 2", "commit_of HEAD~1"]);
        assert_eq!(kinds(&found), [vec!["body_changed"]]);
        assert!(found.commits[0].seconds > 0);
    }
}
