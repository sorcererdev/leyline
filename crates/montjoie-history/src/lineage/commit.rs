//! One commit's lineage record: its states and its events, from its parents' states.
//!
//! A root (or a commit whose parents are missing) creates every definition. Any other
//! commit is matched against its first parent over the language files that differ from
//! it. In a merge, a file equal to another parent's takes that parent's state, and of
//! the rest, a definition equal in address and content to one in another parent takes
//! that parent's lineage; only what no parent explains produces events.

use std::collections::{BTreeMap, BTreeSet};

use montjoie_lang::{
    Budget, FileDefs, Language, OverBudget, ParsedFile, analyze_within, for_path, parse_file,
};
use montjoie_store::{
    CommitRecord, Event, EventKind, FileState, LineageId, LineageStore, Oid, Store, StoreError,
};
use rayon::prelude::*;

use crate::lineage::lookup::{Graph, is_ancestor, state_at};
use crate::repo::read_blob;
use crate::syntactic::language_files;
use crate::{
    BlobId, CommitId, CommitInfo, Error, MAX_FILE_BYTES, MatchError, Options, Origin, Repo, Side,
    SideFile, TreeFile, match_commit,
};

/// A blob's definitions, as the cache takes them.
type CacheEntry = (Vec<u8>, FileDefs);

/// What processing a commit produced, for the caller to write.
pub(crate) struct Processed {
    pub record: CommitRecord,
    /// Definitions of blobs parsed for this commit that the cache lacks.
    pub cache: Vec<CacheEntry>,
    /// How many blobs were parsed.
    pub parses: u64,
}

/// A language file on one side of a commit.
struct Present {
    path: String,
    blob: BlobId,
    lang: &'static Language,
}

/// A commit's events, each lineage's numbered from 0 in the order they are added.
struct Events {
    commit: Oid,
    list: Vec<Event>,
    seqs: BTreeMap<LineageId, u32>,
}

impl Events {
    fn new(commit: &Oid) -> Events {
        Events {
            commit: commit.clone(),
            list: Vec::new(),
            seqs: BTreeMap::new(),
        }
    }

    fn add(
        &mut self,
        lineage: LineageId,
        kind: EventKind,
        path: &str,
        name: &str,
        fill: impl FnOnce(&mut Event),
    ) {
        let seq = self.seqs.entry(lineage).or_insert(0);
        let mut event = Event {
            lineage,
            commit: self.commit.clone(),
            seq: *seq,
            kind,
            path: path.to_string(),
            name: name.to_string(),
            from: None,
            renaming: Vec::new(),
            copied_from: None,
            guess: None,
        };
        *seq += 1;
        fill(&mut event);
        self.list.push(event);
    }
}

pub(crate) fn process<S: Store + LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    info: &CommitInfo,
    options: &Options,
) -> Result<Processed, Error> {
    if info.parents.is_empty() || info.missing_parents {
        root(repo, store, info, options)
    } else {
        descendant(repo, store, graph, info, options)
    }
}

fn record(info: &CommitInfo, states: Vec<FileState>, events: Vec<Event>) -> CommitRecord {
    CommitRecord {
        commit: info.id.0.clone(),
        parents: info.parents.iter().map(|p| p.0.clone()).collect(),
        author_time: info.author_time,
        states,
        events,
    }
}

fn over_budget(path: &str, seconds: f64) -> Error {
    Error::OverBudget {
        path: path.to_string(),
        seconds,
    }
}

/// Every language file of the commit is a state; every definition is created.
fn root<S: Store>(
    repo: &Repo,
    store: &S,
    info: &CommitInfo,
    options: &Options,
) -> Result<Processed, Error> {
    let files = language_files(repo, &info.id, options)?.files;
    let (all_defs, cache) = cached_or_parsed(repo, store, &files, options.file_budget_seconds)?;
    let commit = &info.id.0;
    let mut events = Events::new(commit);
    let mut states = Vec::with_capacity(files.len());
    for ((file, _), defs) in files.iter().zip(&all_defs) {
        let mut lineages = Vec::with_capacity(defs.defs.len());
        for d in &defs.defs {
            let lineage = LineageId::derive(commit, &file.path, &d.name);
            events.add(lineage, EventKind::Created, &file.path, &d.name, |_| {});
            lineages.push(lineage);
        }
        states.push(FileState {
            path: file.path.clone(),
            blob: file.blob.0.clone(),
            lineages,
        });
    }
    let parses = cache.len() as u64;
    Ok(Processed {
        record: record(info, states, events.list),
        cache,
        parses,
    })
}

/// Each file's definitions, index for index, from the cache or parsed (in parallel,
/// each blob once); and the parsed ones, for the cache. The first file over budget in
/// path order fails the call.
fn cached_or_parsed<S: Store>(
    repo: &Repo,
    store: &S,
    files: &[(TreeFile, &'static Language)],
    seconds: f64,
) -> Result<(Vec<FileDefs>, Vec<CacheEntry>), Error> {
    let mut found: Vec<Option<FileDefs>> = Vec::with_capacity(files.len());
    let mut todo: Vec<usize> = Vec::new();
    let mut queued: BTreeSet<(&Oid, &str)> = BTreeSet::new();
    for (i, (file, lang)) in files.iter().enumerate() {
        let defs = store.blob_defs(&file.blob.0.0, lang.name)?;
        if defs.is_none() && queued.insert((&file.blob.0, lang.name)) {
            todo.push(i);
        }
        found.push(defs);
    }
    let parsed: Vec<Result<FileDefs, Error>> = todo
        .par_iter()
        .map_init(
            || repo.local(),
            |local, &i| {
                let (file, lang) = &files[i];
                let source = read_blob(local, &file.blob)?;
                analyze_within(lang, &source, Budget::seconds(seconds))
                    .map_err(|OverBudget| over_budget(&file.path, seconds))
            },
        )
        .collect();
    let mut cache = Vec::with_capacity(todo.len());
    let mut by_blob: BTreeMap<(&Oid, &str), FileDefs> = BTreeMap::new();
    for (&i, defs) in todo.iter().zip(parsed) {
        let (file, lang) = &files[i];
        let defs = defs?;
        cache.push((file.blob.0.0.clone(), defs.clone()));
        by_blob.insert((&file.blob.0, lang.name), defs);
    }
    let all = found
        .into_iter()
        .zip(files)
        .map(|(defs, (file, lang))| match defs {
            Some(d) => d,
            None => by_blob[&(&file.blob.0, lang.name)].clone(),
        })
        .collect();
    Ok((all, cache))
}

/// The language of a changed path, if it is a language file that is not ignored.
fn readable(path: &str, options: &Options) -> Option<&'static Language> {
    for_path(path).filter(|_| !options.ignore.is_ignored(path))
}

/// The blob, unless it is over the size limit, which makes the file count as absent.
fn within_limit(repo: &Repo, blob: Option<BlobId>) -> Result<Option<BlobId>, Error> {
    match blob {
        Some(b) if repo.blob_size(&b)? <= MAX_FILE_BYTES => Ok(Some(b)),
        _ => Ok(None),
    }
}

/// The blob at a path in a commit, as a language file within the size limit.
fn blob_within_limit(repo: &Repo, commit: &CommitId, path: &str) -> Result<Option<BlobId>, Error> {
    within_limit(repo, repo.blob_at(commit, path)?)
}

/// The state recorded for `path` with `blob` at `commit` or its latest ancestor, which
/// must exist: the commit was processed, and the file is a language file there.
fn required_state<S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    commit: &CommitId,
    path: &str,
    blob: &BlobId,
) -> Result<FileState, Error> {
    state_at(store, graph, &commit.0, path, &blob.0)?
        .ok_or_else(|| Error::HistoryNotIndexed(format!("{path} at {}", commit.0.to_hex())))
}

/// Whether `lineage` has a `deleted` event at one of `parents` or an ancestor of one.
fn deleted_in_history<S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    lineage: LineageId,
    parents: &[CommitId],
) -> Result<bool, Error> {
    for e in store.events(lineage)? {
        if e.kind != EventKind::Deleted {
            continue;
        }
        for p in parents {
            if is_ancestor(store, graph, &e.commit, &p.0)? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// A version of one file in a parent other than the first, with its lineages.
struct OtherVersion {
    defs: FileDefs,
    lineages: Vec<LineageId>,
}

fn other_version<S: Store + LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    parent: &CommitId,
    path: &str,
    lang: &Language,
) -> Result<Option<OtherVersion>, Error> {
    let Some(blob) = blob_within_limit(repo, parent, path)? else {
        return Ok(None);
    };
    let not_indexed = || Error::HistoryNotIndexed(format!("{path} at {}", parent.0.to_hex()));
    let defs = store
        .blob_defs(&blob.0.0, lang.name)?
        .ok_or_else(not_indexed)?;
    let state = required_state(store, graph, parent, path, &blob)?;
    Ok(Some(OtherVersion {
        defs,
        lineages: state.lineages,
    }))
}

/// A commit with parents: matched against the first.
fn descendant<S: Store + LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    info: &CommitInfo,
    options: &Options,
) -> Result<Processed, Error> {
    let seconds = options.file_budget_seconds;
    let first = &info.parents[0];
    let others = &info.parents[1..];
    let merge = !others.is_empty();
    let mut inherited: Vec<FileState> = Vec::new();
    // Old files, each with whether its definitions' deletions are recorded on another
    // parent's side.
    let mut old_files: Vec<(Present, bool)> = Vec::new();
    let mut new_files: Vec<Present> = Vec::new();
    for change in repo.changed_paths(Some(first), &info.id)? {
        let Some(lang) = readable(&change.path, options) else {
            continue;
        };
        let old = within_limit(repo, change.old)?;
        let new = within_limit(repo, change.new)?;
        let present = |blob: BlobId| Present {
            path: change.path.clone(),
            blob,
            lang,
        };
        match (old, new) {
            (None, None) => {}
            (old, Some(new)) => {
                if merge {
                    let mut same = None;
                    for p in others {
                        if blob_within_limit(repo, p, &change.path)?.as_ref() == Some(&new) {
                            same = Some(p);
                            break;
                        }
                    }
                    if let Some(p) = same {
                        inherited.push(required_state(store, graph, p, &change.path, &new)?);
                        continue;
                    }
                }
                if let Some(old) = old {
                    old_files.push((present(old), false));
                }
                new_files.push(present(new));
            }
            (Some(old), None) => {
                let mut gone_elsewhere = false;
                if merge {
                    for p in others {
                        if blob_within_limit(repo, p, &change.path)?.is_none() {
                            gone_elsewhere = true;
                            break;
                        }
                    }
                }
                old_files.push((present(old), gone_elsewhere));
            }
        }
    }
    if old_files.is_empty() && new_files.is_empty() {
        inherited.sort_by(|a, b| a.path.cmp(&b.path));
        return Ok(Processed {
            record: record(info, inherited, Vec::new()),
            cache: Vec::new(),
            parses: 0,
        });
    }

    // Parse both sides, every file in parallel.
    let mut sources: Vec<Vec<u8>> = Vec::with_capacity(old_files.len() + new_files.len());
    for p in old_files.iter().map(|(p, _)| p).chain(&new_files) {
        sources.push(repo.read_blob(&p.blob)?);
    }
    let jobs: Vec<(&Present, &[u8])> = old_files
        .iter()
        .map(|(p, _)| p)
        .chain(&new_files)
        .zip(sources.iter().map(Vec::as_slice))
        .collect();
    let parsed: Vec<Result<ParsedFile, Error>> = jobs
        .par_iter()
        .map(|&(p, source)| {
            parse_file(p.lang, source, Budget::seconds(seconds))
                .map_err(|OverBudget| over_budget(&p.path, seconds))
        })
        .collect();
    let parses = parsed.len() as u64;
    let mut parsed = parsed.into_iter();
    let mut old = Side { files: Vec::new() };
    for (p, _) in &old_files {
        let parsed = parsed.next().expect("one parse per file")?;
        let lineages = required_state(store, graph, first, &p.path, &p.blob)?.lineages;
        if lineages.len() != parsed.defs().defs.len() {
            return Err(StoreError::Corrupt(format!(
                "{} lineages for {} definitions in {}",
                lineages.len(),
                parsed.defs().defs.len(),
                p.path
            ))
            .into());
        }
        old.files.push(SideFile {
            path: p.path.clone(),
            parsed,
            lineages,
        });
    }
    let mut new = Side { files: Vec::new() };
    for p in &new_files {
        new.files.push(SideFile {
            path: p.path.clone(),
            parsed: parsed.next().expect("one parse per file")?,
            lineages: Vec::new(),
        });
    }
    let matching = match_commit(&old, &new).map_err(|e| match e {
        MatchError::OverBudget { path } => over_budget(&path, seconds),
    })?;

    // In a merge, each new file's versions in the other parents, in parent order.
    let mut versions: Vec<Vec<OtherVersion>> = Vec::with_capacity(new_files.len());
    if merge {
        for p in &new_files {
            let mut found = Vec::new();
            for parent in others {
                if let Some(v) = other_version(repo, store, graph, parent, &p.path, p.lang)? {
                    found.push(v);
                }
            }
            versions.push(found);
        }
    }
    let old_by_path: BTreeMap<&str, usize> = old
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.path.as_str(), i))
        .collect();

    let commit = &info.id.0;
    let mut events = Events::new(commit);
    let mut lineages: Vec<Vec<LineageId>> = new
        .files
        .iter()
        .map(|f| Vec::with_capacity(f.parsed.defs().defs.len()))
        .collect();
    for o in &matching.outcomes {
        let file = &new.files[o.file];
        let def = &file.parsed.defs().defs[o.index];
        let (path, name) = (file.path.as_str(), def.name.as_str());
        // Outcomes come in (file, index) order, so each lineage lands at its index.
        debug_assert_eq!(lineages[o.file].len(), o.index);
        if merge {
            // Equal address and `shape`, containers included: at one address a
            // container's shell is its own content, and its members are judged on
            // their own.
            let explained_by = |defs: &FileDefs| {
                defs.defs
                    .iter()
                    .position(|d| d.name == def.name && d.shape == def.shape)
            };
            // The first parent comes first: there the matcher keeps the address.
            let in_first = old_by_path
                .get(path)
                .is_some_and(|&f| explained_by(old.files[f].parsed.defs()).is_some());
            let elsewhere = versions[o.file]
                .iter()
                .find_map(|v| explained_by(&v.defs).map(|i| v.lineages[i]));
            // Known limit: when this takes another parent's lineage, the first parent's
            // lineage the matcher linked here (if it differs) ends with no event; the
            // design calls it an alias, which the store does not record.
            if !in_first && let Some(lineage) = elsewhere {
                lineages[o.file].push(lineage);
                continue;
            }
        }
        match o.origin {
            Origin::Continues {
                old_file,
                old_index,
                guess,
            } => {
                let from = &old.files[old_file];
                let lineage = from.lineages[old_index];
                let from_name = &from.parsed.defs().defs[old_index].name;
                for draft in &o.events {
                    events.add(lineage, draft.kind, path, name, |e| {
                        if matches!(
                            draft.kind,
                            EventKind::Renamed | EventKind::Moved | EventKind::MovedWithParent
                        ) {
                            e.from = Some((from.path.clone(), from_name.clone()));
                        }
                        e.renaming = draft.renaming.clone();
                        e.guess = guess;
                    });
                }
                lineages[o.file].push(lineage);
            }
            Origin::Created { copied_from } => {
                let lineage = LineageId::derive(commit, path, name);
                events.add(lineage, EventKind::Created, path, name, |e| {
                    e.copied_from = copied_from.map(|(f, i)| old.files[f].lineages[i]);
                });
                lineages[o.file].push(lineage);
            }
        }
    }

    // In a merge, no `deleted` for a definition whose file is gone from the merge and
    // absent from another parent, for a lineage that lives on in the merge, or for one
    // whose deletion is recorded in another parent's history. Known gap: a lineage
    // deleted on a branch, kept by an earlier merge, then dropped by a later merge's
    // resolution gets no event at that later merge.
    let alive: BTreeSet<LineageId> = if merge {
        inherited
            .iter()
            .flat_map(|s| s.lineages.iter().copied())
            .chain(lineages.iter().flatten().copied())
            .collect()
    } else {
        BTreeSet::new()
    };
    for &(f, i) in &matching.deleted {
        let from = &old.files[f];
        let lineage = from.lineages[i];
        if merge
            && (old_files[f].1
                || alive.contains(&lineage)
                || deleted_in_history(store, graph, lineage, others)?)
        {
            continue;
        }
        let name = &from.parsed.defs().defs[i].name;
        events.add(lineage, EventKind::Deleted, &from.path, name, |_| {});
    }

    let mut cache = Vec::new();
    let mut cached: BTreeSet<(&Oid, &str)> = BTreeSet::new();
    let mut states = inherited;
    for ((p, file), lineages) in new_files.iter().zip(&new.files).zip(lineages) {
        if !cached.contains(&(&p.blob.0, p.lang.name))
            && store.blob_defs(&p.blob.0.0, p.lang.name)?.is_none()
        {
            cached.insert((&p.blob.0, p.lang.name));
            cache.push((p.blob.0.0.clone(), file.parsed.defs().clone()));
        }
        states.push(FileState {
            path: p.path.clone(),
            blob: p.blob.0.clone(),
            lineages,
        });
    }
    states.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(Processed {
        record: record(info, states, events.list),
        cache,
        parses,
    })
}
