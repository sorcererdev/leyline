//! Finding a file's state at any commit. A state is recorded only where a file's blob
//! differs from the first parent's, so the state at a commit is the one recorded for
//! that path and blob at the commit itself or at its latest ancestor that recorded it.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use montjoie_store::{FileState, LineageStore, Oid, Store, StoreError};

use crate::lineage::Tracked;
use crate::syntactic::language_files;
use crate::{CommitId, DefAt, Error, Options, Repo};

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

fn not_indexed(commit: &Oid) -> Error {
    Error::HistoryNotIndexed(commit.to_hex())
}

/// The state of `path`, whose blob at `commit` is `blob`: the one recorded at `commit`
/// or an ancestor of it, the one written last if several are. `commit` must be in the
/// store. Ancestors are visited latest first, and only back to the earliest commit
/// that recorded this path and blob.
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
    // Every ancestor comes before its descendants in processing order, so taking the
    // latest commit first reaches the latest ancestor that recorded the state first.
    let mut heap: BinaryHeap<(u64, Oid)> = BinaryHeap::new();
    let mut seen: BTreeSet<Oid> = BTreeSet::new();
    heap.push((graph.node(store, commit)?.1, commit.clone()));
    seen.insert(commit.clone());
    while let Some((ord, c)) = heap.pop() {
        if ord < earliest {
            break;
        }
        if candidates.contains(&c) {
            return Ok(store.file_state(&c, path)?);
        }
        let parents = graph.node(store, &c)?.0.clone();
        for p in parents {
            if seen.insert(p.clone()) {
                let ord = graph.node(store, &p)?.1;
                heap.push((ord, p));
            }
        }
    }
    Ok(None)
}

/// The lineages of one file's definitions at a commit: `None` when the path holds no
/// language file that was indexed (absent, ignored, too large). Requires
/// `index_history`; a commit it has not processed is `Error::HistoryNotIndexed`.
pub fn file_lineages<S: Store + LineageStore>(
    repo: &Repo,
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
pub fn lineages_at<S: Store + LineageStore>(
    repo: &Repo,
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
        if state.lineages.len() != defs.defs.len() {
            return Err(StoreError::Corrupt(format!(
                "{} lineages for {} definitions in {}",
                state.lineages.len(),
                defs.defs.len(),
                file.path
            ))
            .into());
        }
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
