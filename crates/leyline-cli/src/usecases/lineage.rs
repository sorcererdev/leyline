//! `lineage`: the events of the definition a target names at a commit, once the history
//! reachable from it is indexed; and the steps the history questions share with it (the
//! definition a target names with its lineage, each commit's time, a copy's source).

use std::collections::BTreeMap;

use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::error::Error as HistoryError;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::lookup::{events_at, lineages_at, names_at};
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::domain::lineage::{Event, EventKind, LineageId};
use sorcerer_leyline_store::domain::oid::Oid;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::events::{Listed, event_address};
use crate::domain::reports::lineage::{Lineage, Names};
use crate::domain::target::pick;
use crate::error::Error;
use crate::ports::notes::Notes;
use crate::ports::reading::Reading;
use crate::usecases::index_history::index_revs;

/// What `lineage` is asked.
pub(crate) struct Request {
    /// The commit, already resolved: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The target as typed: an address, a name, or a hex prefix of a shape or skeleton.
    pub(crate) target: String,
    pub(crate) names: Wanted,
}

/// Whether the names before and after each rename or move are wanted, and of which
/// events: the text writes them, the JSON does not.
#[derive(Clone, Copy)]
pub(crate) enum Wanted {
    /// No names are looked up.
    NoNames,
    /// The names of each event listed as [`Listed`] says, in the order of the events.
    OfEventsListed(Listed),
}

/// Indexes the history reachable from the commit and says so, then finds the definition
/// the target names there (none or several fail, after the history is said), its events,
/// the time of each event's commit and, for each copy, where its source lived; last, only
/// when wanted, the names before and after each rename or move listed.
pub(crate) fn lineage<R, S, N, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    request: &Request,
) -> Result<Lineage, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    G: Grammars,
{
    let commit = &request.commit;
    let traced = traced(
        reading,
        std::slice::from_ref(commit),
        commit,
        &request.target,
    )?;
    let copies = copy_sources(reading, &traced.events)?;
    let names = match request.names {
        Wanted::NoNames => None,
        Wanted::OfEventsListed(listed) => Some(names_of_listed(reading, &traced.events, listed)?),
    };
    Ok(Lineage {
        commit: commit.clone(),
        id: traced.id,
        address: traced.address,
        events: traced.events,
        times: traced.times,
        copies,
        names,
    })
}

/// The definition a target names at a commit, its lineage's events there and the time of
/// each of their commits: what `lineage`, `changes` and `origin` begin with.
pub(crate) struct Traced {
    /// The definition's address at the commit.
    pub(crate) address: String,
    pub(crate) id: LineageId,
    /// Its events at the commit and its ancestors, oldest first.
    pub(crate) events: Vec<Event>,
    /// The author time of the commit of each event, in seconds since the epoch.
    pub(crate) times: BTreeMap<Oid, i64>,
    /// The history reachable from the commits indexed is shallow.
    pub(crate) shallow: bool,
}

/// Indexes the history reachable from `tips` and says so, then finds the definition
/// `target` names at `commit` (none or several fail, after the history is said), its
/// events and the time of each of their commits.
pub(crate) fn traced<R, S, N, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    tips: &[CommitId],
    commit: &CommitId,
    target: &str,
) -> Result<Traced, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    G: Grammars,
{
    let summary = index_revs(reading, tips)?;
    let (defs, lineages, at) = tracked(reading, commit, target)?;
    let id = lineages[at];
    let events = events_at(reading.view.repo, &*reading.store, id, commit)?;
    let times = times(&*reading.store, &events)?;
    Ok(Traced {
        address: address(&defs[at].path, &defs[at].def.name),
        id,
        events,
        times,
        shallow: summary.shallow,
    })
}

/// The definitions at `commit` with their lineages, and the index of the one `target`
/// names, resolved as `show` resolves it: [`Error::NotOne`] for none or several. The
/// history must be indexed.
pub(crate) fn tracked<R, S, N, G>(
    reading: &Reading<'_, R, S, N, G>,
    commit: &CommitId,
    target: &str,
) -> Result<(Vec<DefAt>, Vec<LineageId>, usize), Error>
where
    R: Repository,
    S: Store + LineageStore,
{
    let view = &reading.view;
    let (defs, lineages): (Vec<_>, Vec<_>) =
        lineages_at(view.repo, &*reading.store, commit, view.options)?
            .into_iter()
            .map(|t| (t.def, t.lineage))
            .unzip();
    let at_index = pick(&defs, target)?;
    Ok((defs, lineages, at_index))
}

/// The author time of the commit of each of `events`, in seconds since the epoch.
fn times<S: LineageStore>(store: &S, events: &[Event]) -> Result<BTreeMap<Oid, i64>, Error> {
    let mut times: BTreeMap<Oid, i64> = BTreeMap::new();
    for e in events {
        if !times.contains_key(&e.commit) {
            let (_, time) = store
                .commit_parents(&e.commit)?
                .ok_or_else(|| HistoryError::HistoryNotIndexed(e.commit.to_hex()))?;
            times.insert(e.commit.clone(), time);
        }
    }
    Ok(times)
}

/// Where `source` lived when `e` copied it: its address after its last event before the
/// commit of `e`, among that commit and its ancestors. The source existed in a parent, so
/// it has such an event; `None` if it somehow has none.
pub(crate) fn copy_source<R, S, N, G>(
    reading: &Reading<'_, R, S, N, G>,
    e: &Event,
    source: LineageId,
) -> Result<Option<String>, Error>
where
    R: Repository,
    S: Store + LineageStore,
{
    let commit = CommitId(e.commit.clone());
    let events = events_at(reading.view.repo, &*reading.store, source, &commit)?;
    Ok(events
        .iter()
        .rfind(|o| o.commit != e.commit)
        .map(event_address))
}

/// For each of `events` in order, where the definition it copied lived then.
fn copy_sources<R, S, N, G>(
    reading: &Reading<'_, R, S, N, G>,
    events: &[Event],
) -> Result<Vec<Option<String>>, Error>
where
    R: Repository,
    S: Store + LineageStore,
{
    events
        .iter()
        .map(|e| match e.copied_from {
            Some(source) => copy_source(reading, e, source),
            None => Ok(None),
        })
        .collect()
}

/// For each of `events` in order, the [`Names`] of a listed one; empty for one not listed.
fn names_of_listed<R, S, N, G>(
    reading: &Reading<'_, R, S, N, G>,
    events: &[Event],
    listed: Listed,
) -> Result<Vec<Names>, Error>
where
    R: Repository,
    S: Store + LineageStore,
{
    events
        .iter()
        .map(|e| {
            if listed.lists(e) {
                names(reading, e)
            } else {
                Ok(Names::default())
            }
        })
        .collect()
}

/// The [`Names`] of a `renamed` or `moved` event: after it, in the event's commit;
/// before it, in that commit's first parent, which the event's `from` is about.
fn names<R, S, N, G>(reading: &Reading<'_, R, S, N, G>, e: &Event) -> Result<Names, Error>
where
    R: Repository,
    S: Store + LineageStore,
{
    if !matches!(e.kind, EventKind::Renamed | EventKind::Moved) {
        return Ok(Names::default());
    }
    let (repo, store) = (reading.view.repo, &*reading.store);
    let commit = CommitId(e.commit.clone());
    let new = names_at(repo, store, &commit, &e.path, &e.name)?;
    let first = store
        .commit_parents(&e.commit)?
        .and_then(|(parents, _)| parents.into_iter().next());
    let old = match (&e.from, first) {
        (Some((path, name)), Some(parent)) => names_at(repo, store, &CommitId(parent), path, name)?,
        _ => None,
    };
    Ok(Names { old, new })
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardRepo};
    use crate::ports::reading::RepoView;

    /// A repository of two commits: the second renames `f` to `h`, its body the same.
    fn renamed() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("a.py", "def f():\n    return [1, 2]\n");
        repo.commit("one");
        repo.write("a.py", "def h():\n    return [1, 2]\n");
        repo.commit("two");
        repo
    }

    /// What `lineage` of `target` at HEAD of `bench` gives with `names` wanted, read
    /// through a repository that keeps the blobs looked up: the lineage, the notes heard
    /// and the blobs asked.
    fn lineage_at_head(
        bench: &mut Bench,
        target: &str,
        names: Wanted,
    ) -> (Result<Lineage, Error>, Vec<String>, Vec<String>) {
        let commit = bench.env.resolve("HEAD").unwrap();
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let repo = HeardRepo::new(&bench.env.repo);
        let mut reading = Reading {
            view: RepoView {
                repo: &repo,
                options: &bench.env.options,
                notes: &heard,
                grammars: sorcerer_leyline_lang::adapters::testing::grammars(),
            },
            store: &mut store,
        };
        let request = Request {
            commit,
            target: target.to_string(),
            names,
        };
        let lineage = lineage(&mut reading, &request);
        (lineage, heard.notes(), repo.blobs_asked())
    }

    #[test]
    fn the_names_of_a_rename_are_looked_up_only_when_wanted() {
        let mut bench = Bench::new(renamed());
        let (lineage, heard, blobs) = lineage_at_head(&mut bench, "h", Wanted::NoNames);
        let lineage = lineage.unwrap();
        assert_eq!(heard, ["history_indexed 2"]);
        assert!(lineage.names.is_none());
        assert_eq!(blobs, Vec::<String>::new());
        let kinds: Vec<&str> = lineage.events.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(kinds, ["created", "renamed"]);
        assert_eq!(lineage.address, "a.py:h");
        assert_eq!(lineage.copies, [None, None]);
        assert_eq!(lineage.times.len(), 2);

        let wanted = Wanted::OfEventsListed(Listed::LeaveOutQuiet);
        let (lineage, _, blobs) = lineage_at_head(&mut bench, "h", wanted);
        let names = lineage.unwrap().names.expect("the names were wanted");
        assert_eq!(
            (names[0].old.is_none(), names[0].new.is_none()),
            (true, true)
        );
        assert_eq!(
            names[1].old.as_ref().map(|(own, _)| own.as_str()),
            Some("f")
        );
        assert_eq!(
            names[1].new.as_ref().map(|(own, _)| own.as_str()),
            Some("h")
        );
        assert_eq!(blobs, ["blob_at a.py", "blob_at a.py"]);
    }

    #[test]
    fn a_target_that_names_nothing_fails_after_the_history_is_said() {
        let mut bench = Bench::new(renamed());
        let (lineage, heard, _) = lineage_at_head(&mut bench, "nosuch", Wanted::NoNames);
        assert!(
            matches!(&lineage, Err(Error::NotOne { target, found }) if target == "nosuch" && found.is_empty()),
            "{:?}",
            lineage.err()
        );
        assert_eq!(heard, ["history_indexed 2"]);
    }
}
