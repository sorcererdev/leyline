//! A copy's source in the files a commit leaves unchanged (design 6.3).
//!
//! The matcher sees only the files a commit changes, so it names a copy's source only
//! when that source is in one of them. For a definition the commit creates with no
//! source, this looks among the rest of the first parent's tree: candidates are the
//! definitions with the same `tree` and kind, in a language file the commit leaves
//! unchanged from its first parent. A file can be a copy of a file (`cp a.py b.py`), as
//! in the matcher. The store's definition cache is asked first, and the
//! first parent's tree is listed only when it holds such a definition somewhere; a
//! holder counts only if its blob is at a path of that tree, so the answer depends on
//! the commit's history alone, not on what else has been indexed.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use montjoie_lang::{Definition, FileDefs, Language, whole_sizes};
use montjoie_store::{Event, EventKind, LineageId, LineageStore, Oid, Store, StoreError};

use crate::lineage::commit::required_state;
use crate::lineage::count_listing;
use crate::lineage::lookup::{Graph, check_state};
use crate::params::MIN_SIZE;
use crate::syntactic::language_files;
use crate::{BlobId, CommitId, Error, Options, Repo};

/// A language file of the commit that differs from the first parent's, with the
/// lineage of each definition. `defs` is `None` for a file taken whole from another
/// parent, whose definitions the cache holds.
pub(super) struct Made<'a> {
    pub path: &'a str,
    pub blob: &'a Oid,
    pub lang: &'static Language,
    pub defs: Option<&'a FileDefs>,
    pub lineages: &'a [LineageId],
}

/// A cached definition: (blob, language, index).
type Row = (Vec<u8>, String, u32);

/// A definition the commit created that has holders of its `tree` in the cache.
struct Wanted {
    event: usize,
    path: String,
    name: String,
    rows: Vec<Row>,
}

/// Sets `copied_from` on each `created` event in `events` that has none, for a
/// definition the commit created with a lineage of its own, from the definitions with
/// its `tree` in the first parent's files that `changed` (every path that differs from
/// the first parent's) leaves out: those of the same kind (a module of a module only),
/// a tiny one (measured with everything inside it) only of the same full name, the
/// first by same full name, then longest common leading path, then (path, index). A
/// module's full name is its path, so a tiny file is no copy of another, and among the
/// sources of a copied file the nearest path wins.
#[allow(clippy::too_many_arguments)]
pub(super) fn fill<S: Store + LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    commit: &CommitId,
    first: &CommitId,
    changed: &BTreeSet<String>,
    options: &Options,
    made: &[Made],
    events: &mut [Event],
) -> Result<(), Error> {
    let by_path: BTreeMap<&str, &Made> = made.iter().map(|m| (m.path, m)).collect();
    let mut cached = Cache::default();
    let mut read: BTreeMap<&str, FileDefs> = BTreeMap::new();
    let mut wanted = Vec::new();
    for (n, e) in events.iter().enumerate() {
        if e.kind != EventKind::Created
            || e.copied_from.is_some()
            || e.lineage != LineageId::derive(&commit.0, &e.path, &e.name)
        {
            continue;
        }
        let Some(file) = by_path.get(e.path.as_str()) else {
            continue;
        };
        let Some(index) = file.lineages.iter().position(|l| *l == e.lineage) else {
            continue;
        };
        let defs = match file.defs {
            Some(defs) => defs,
            None => {
                if !read.contains_key(file.path) {
                    let defs = store
                        .blob_defs(&file.blob.0, file.lang.name)?
                        .ok_or_else(|| {
                            Error::HistoryNotIndexed(format!(
                                "{} at {}",
                                file.path,
                                commit.0.to_hex()
                            ))
                        })?;
                    read.insert(file.path, defs);
                }
                &read[file.path]
            }
        };
        // A file taken whole has the other parent's state, read from the store.
        check_state(file.path, file.lineages, defs)?;
        let def = &defs.defs[index];
        let module = index == 0;
        let holders = store.defs_with_tree(&def.tree)?;
        if holders.is_empty() {
            continue;
        }
        let tiny = whole_sizes(&defs.defs)[index] < u64::from(MIN_SIZE);
        let mut rows = Vec::new();
        for row in holders {
            // The copy's own blob is cached when the same content was indexed
            // before; it is no exception: the same blob at an unchanged path holds a
            // source.
            let (blob, lang, idx) = &row;
            let Some(holder) = cached.def(store, blob, lang, *idx)? else {
                continue;
            };
            // A module is a copy of a module only. A tiny one needs the same full
            // name: a module's is its path, and no file the commit leaves unchanged is
            // at the path of one it creates.
            if (*idx == 0) == module
                && holder.kind == def.kind
                && (!tiny || (!module && holder.name == def.name))
            {
                rows.push(row);
            }
        }
        if !rows.is_empty() {
            wanted.push(Wanted {
                event: n,
                path: e.path.clone(),
                name: e.name.clone(),
                rows,
            });
        }
    }
    if wanted.is_empty() {
        return Ok(());
    }

    // The first parent's language files the commit leaves unchanged, by blob.
    count_listing();
    let mut at: BTreeMap<(Oid, &str), Vec<String>> = BTreeMap::new();
    for (file, lang) in language_files(repo, first, options)?.files {
        if !changed.contains(&file.path) {
            at.entry((file.blob.0, lang.name))
                .or_default()
                .push(file.path);
        }
    }
    for w in wanted {
        let mut best: Option<(Candidate, &str, u32, Oid)> = None;
        for (blob, lang, idx) in &w.rows {
            let blob = Oid(blob.clone());
            let Some(paths) = at.get(&(blob.clone(), lang.as_str())) else {
                continue;
            };
            let name = &cached
                .def(store, &blob.0, lang, *idx)?
                .expect("read above")
                .name;
            for path in paths {
                let key = candidate(&w, name, path, *idx);
                if best.as_ref().is_none_or(|(k, ..)| key < *k) {
                    best = Some((key, path, *idx, blob.clone()));
                }
            }
        }
        if let Some((_, path, idx, blob)) = best {
            let state = required_state(store, graph, first, path, &BlobId(blob))?;
            let lineage = state.lineages.get(idx as usize).copied().ok_or_else(|| {
                StoreError::Corrupt(format!("no lineage for definition {idx} of {path}"))
            })?;
            events[w.event].copied_from = Some(lineage);
        }
    }
    Ok(())
}

/// The candidate order: the same full name first, then the longest common leading
/// path, then the smaller (path, index). Total: no two candidates share a path and
/// index.
type Candidate = (bool, Reverse<usize>, String, u32);

fn candidate(w: &Wanted, name: &str, path: &str, idx: u32) -> Candidate {
    let common = path
        .split('/')
        .zip(w.path.split('/'))
        .take_while(|(x, y)| x == y)
        .count();
    (name != w.name, Reverse(common), path.to_string(), idx)
}

/// Cached blobs' definitions, each read once per commit.
#[derive(Default)]
struct Cache {
    blobs: BTreeMap<(Vec<u8>, String), Option<FileDefs>>,
}

impl Cache {
    fn def<S: Store>(
        &mut self,
        store: &S,
        blob: &[u8],
        lang: &str,
        idx: u32,
    ) -> Result<Option<&Definition>, Error> {
        let key = (blob.to_vec(), lang.to_string());
        if !self.blobs.contains_key(&key) {
            let defs = store.blob_defs(blob, lang)?;
            self.blobs.insert(key.clone(), defs);
        }
        Ok(self.blobs[&key]
            .as_ref()
            .and_then(|d| d.defs.get(idx as usize)))
    }
}
