//! Reading lineages back: a file's state at any commit, and a lineage's events as seen
//! from a commit. A state is recorded only where a file's blob differs from the first
//! parent's, so the state at a commit is found along its first parents.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use sorcerer_leyline_lang::domain::extract::FileDefs;
use sorcerer_leyline_lang::domain::members::{container_name, own_name};
use sorcerer_leyline_store::domain::lineage::{Event, FileState, LineageId};
use sorcerer_leyline_store::domain::oid::Oid;
use sorcerer_leyline_store::error::StoreError;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::def_at::DefAt;
use crate::domain::git::CommitId;
use crate::domain::lineage::summary::Tracked;
use crate::domain::options::Options;
use crate::error::Error;
use crate::ports::repository::Repository;
use crate::usecases::syntactic::language_files;

/// The stored commit graph, read from the store once per commit and kept: each
/// commit's parents and its position in processing order.
#[derive(Default)]
pub(crate) struct Graph {
    nodes: BTreeMap<Oid, (Vec<Oid>, u64)>,
}

impl Graph {
    fn node<S: LineageStore>(
        &mut self,
        store: &S,
        commit: &Oid,
    ) -> Result<&(Vec<Oid>, u64), Error> {
        match self.nodes.entry(commit.clone()) {
            Entry::Occupied(e) => Ok(e.into_mut()),
            Entry::Vacant(e) => {
                let (Some((parents, _)), Some(ord)) =
                    (store.commit_parents(commit)?, store.commit_ord(commit)?)
                else {
                    return Err(not_indexed(commit));
                };
                Ok(e.insert((parents, ord)))
            }
        }
    }
}

/// A stored state must hold one lineage for each definition of its file: anything
/// else is a corrupt store, said so rather than indexed out of range.
pub(crate) fn check_state(
    path: &str,
    lineages: &[LineageId],
    defs: &FileDefs,
) -> Result<(), Error> {
    if lineages.len() == defs.defs.len() {
        return Ok(());
    }
    Err(StoreError::Corrupt(format!(
        "{} lineages for {} definitions in {path}",
        lineages.len(),
        defs.defs.len()
    ))
    .into())
}

fn not_indexed(commit: &Oid) -> Error {
    Error::HistoryNotIndexed(commit.to_hex())
}

/// The state of `path`, whose blob at `commit` is `blob`: the one recorded at `commit`,
/// else at its first parent, and so on. A commit records a state wherever the file
/// differs from its first parent's, so the first commit on the first-parent chain that
/// recorded this path and blob holds the state. `commit` must be in the store. The walk
/// stops once past the earliest commit that recorded this path and blob.
pub(crate) fn state_at<S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    commit: &Oid,
    path: &str,
    blob: &Oid,
) -> Result<Option<FileState>, Error> {
    let candidates = store.states_of(path, blob)?;
    if candidates.is_empty() {
        return Ok(None);
    }
    let candidates: BTreeSet<Oid> = candidates.into_iter().collect();
    let mut earliest = u64::MAX;
    for c in &candidates {
        earliest = earliest.min(graph.node(store, c)?.1);
    }
    let mut at = commit.clone();
    loop {
        if candidates.contains(&at) {
            return Ok(store.file_state(&at, path)?);
        }
        let (parents, ord) = graph.node(store, &at)?;
        if *ord <= earliest {
            return Ok(None);
        }
        match parents.first() {
            Some(p) => at = p.clone(),
            None => return Ok(None),
        }
    }
}

/// Whether `ancestor` is `commit` or one of its ancestors, from the stored parents.
/// Commits are visited latest first, and only back to `ancestor`'s position.
pub(crate) fn is_ancestor<S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    ancestor: &Oid,
    commit: &Oid,
) -> Result<bool, Error> {
    let floor = graph.node(store, ancestor)?.1;
    let mut heap: BinaryHeap<(u64, Oid)> = BinaryHeap::new();
    let mut seen: BTreeSet<Oid> = BTreeSet::new();
    heap.push((graph.node(store, commit)?.1, commit.clone()));
    seen.insert(commit.clone());
    while let Some((ord, c)) = heap.pop() {
        if ord < floor {
            break;
        }
        if &c == ancestor {
            return Ok(true);
        }
        let parents = graph.node(store, &c)?.0.clone();
        for p in parents {
            if seen.insert(p.clone()) {
                let ord = graph.node(store, &p)?.1;
                heap.push((ord, p));
            }
        }
    }
    Ok(false)
}

/// A definition's own name and its container's name, as the engine has them
/// ([`sorcerer_leyline_lang::own_name`], [`sorcerer_leyline_lang::container_name`]): for the
/// definition named `name` in the file at `path` in `commit`. `None` when the file is
/// not there, its definitions are not in the store, or none has that name. For showing
/// an event's names without splitting them at a separator.
pub fn names_at<S: Store, R: Repository>(
    repo: &R,
    store: &S,
    commit: &CommitId,
    path: &str,
    name: &str,
) -> Result<Option<(String, String)>, Error> {
    let (Some(lang), Some(blob)) = (
        sorcerer_leyline_lang::domain::registry::for_path(path),
        repo.blob_at(commit, path)?,
    ) else {
        return Ok(None);
    };
    let Some(defs) = store.blob_defs(&blob.0.0, lang.name)? else {
        return Ok(None);
    };
    Ok(defs.defs.iter().position(|d| d.name == name).map(|i| {
        (
            own_name(&defs.defs, i).to_string(),
            container_name(&defs.defs, i).to_string(),
        )
    }))
}

/// The lineages of one file's definitions at a commit: `None` when the path holds no
/// language file that was indexed (absent, ignored, too large). Requires
/// `index_history`; a commit it has not processed is `Error::HistoryNotIndexed`.
pub fn file_lineages<S: Store + LineageStore, R: Repository>(
    repo: &R,
    store: &S,
    commit: &CommitId,
    path: &str,
) -> Result<Option<FileState>, Error> {
    if !store.has_commit(&commit.0)? {
        return Err(not_indexed(&commit.0));
    }
    let Some(blob) = repo.blob_at(commit, path)? else {
        return Ok(None);
    };
    state_at(store, &mut Graph::default(), &commit.0, path, &blob.0)
}

/// Every definition at a commit with its lineage, sorted by (path, index). Requires
/// `index_history` under the same options: a commit it has not processed, or a file
/// with no state, is `Error::HistoryNotIndexed`.
pub fn lineages_at<S: Store + LineageStore, R: Repository>(
    repo: &R,
    store: &S,
    commit: &CommitId,
    options: &Options,
) -> Result<Vec<Tracked>, Error> {
    if !store.has_commit(&commit.0)? {
        return Err(not_indexed(&commit.0));
    }
    let mut graph = Graph::default();
    let mut out = Vec::new();
    for (file, lang) in language_files(repo, commit, options)?.files {
        let missing =
            || Error::HistoryNotIndexed(format!("{} at {}", file.path, commit.0.to_hex()));
        let Some(defs) = store.blob_defs(&file.blob.0.0, lang.name)? else {
            return Err(missing());
        };
        let Some(state) = state_at(store, &mut graph, &commit.0, &file.path, &file.blob.0)? else {
            return Err(missing());
        };
        check_state(&file.path, &state.lineages, &defs)?;
        for (i, (def, lineage)) in defs.defs.into_iter().zip(state.lineages).enumerate() {
            out.push(Tracked {
                def: DefAt {
                    path: file.path.clone(),
                    blob: file.blob.clone(),
                    index: i as u32,
                    language: lang.name.to_string(),
                    def,
                },
                lineage,
            });
        }
    }
    Ok(out)
}

/// The events of `lineage` at `at` and its ancestors, oldest first: ordered by the
/// commit's position in `repo.walk(&[at])`, then by `seq`. Requires `index_history`.
///
/// The order is taken from git's walk itself, so it depends only on the history of
/// `at`, never on the order commits were indexed in.
pub fn events_at<S: Store + LineageStore, R: Repository>(
    repo: &R,
    store: &S,
    lineage: LineageId,
    at: &CommitId,
) -> Result<Vec<Event>, Error> {
    if !store.has_commit(&at.0)? {
        return Err(not_indexed(&at.0));
    }
    let events = store.events(lineage)?;
    if events.is_empty() {
        return Ok(events);
    }
    let position: BTreeMap<Oid, usize> = repo
        .walk(std::slice::from_ref(at))?
        .into_iter()
        .enumerate()
        .map(|(i, c)| (c.id.0, i))
        .collect();
    let mut seen: Vec<(usize, Event)> = events
        .into_iter()
        .filter_map(|e| position.get(&e.commit).map(|&i| (i, e)))
        .collect();
    seen.sort_by_key(|(i, e)| (*i, e.seq));
    Ok(seen.into_iter().map(|(_, e)| e).collect())
}

/// The commits that are `other` or its ancestors but not ancestors of `first`, from the
/// stored parents, in descending processing position. Commits are taken latest first,
/// each marked with which of the two reaches it, and the walk stops once every commit
/// still to visit is reached from `first`.
pub(crate) fn only_ancestors_of<S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    other: &Oid,
    first: &Oid,
) -> Result<Vec<Oid>, Error> {
    const FIRST: u8 = 1;
    const OTHER: u8 = 2;
    let mut marks: BTreeMap<Oid, u8> = BTreeMap::new();
    let mut heap: BinaryHeap<(u64, Oid)> = BinaryHeap::new();
    // How many commits in the heap are reached from `other` alone.
    let mut other_only = 0usize;
    for (c, mark) in [(first, FIRST), (other, OTHER)] {
        let entry = marks.entry(c.clone()).or_insert(0);
        if *entry == 0 {
            heap.push((graph.node(store, c)?.1, c.clone()));
        }
        *entry |= mark;
    }
    if marks[other] == OTHER {
        other_only += 1;
    }
    let mut out = Vec::new();
    while other_only > 0 {
        let Some((_, c)) = heap.pop() else {
            break;
        };
        let mark = marks[&c];
        if mark == OTHER {
            other_only -= 1;
            out.push(c.clone());
        }
        let parents = graph.node(store, &c)?.0.clone();
        for p in parents {
            let before = marks.get(&p).copied().unwrap_or(0);
            let after = before | mark;
            if before == after {
                continue;
            }
            if before == 0 {
                heap.push((graph.node(store, &p)?.1, p.clone()));
            } else if before == OTHER {
                // It was waiting as reached from `other` alone; now `first` reaches it.
                other_only -= 1;
            }
            if after == OTHER {
                other_only += 1;
            }
            marks.insert(p, after);
        }
    }
    Ok(out)
}

/// The first stored parent of a processed commit.
pub(crate) fn first_parent<S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    commit: &Oid,
) -> Result<Option<CommitId>, Error> {
    Ok(graph.node(store, commit)?.0.first().cloned().map(CommitId))
}
