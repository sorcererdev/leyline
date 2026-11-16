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

use crate::lineage::lookup::{Graph, state_at};
use crate::lineage::merge;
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
pub(super) fn blob_within_limit(
    repo: &Repo,
    commit: &CommitId,
    path: &str,
) -> Result<Option<BlobId>, Error> {
    within_limit(repo, repo.blob_at(commit, path)?)
}

/// The state recorded for `path` with `blob` at `commit` or its latest ancestor, which
/// must exist: the commit was processed, and the file is a language file there.
pub(super) fn required_state<S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    commit: &CommitId,
    path: &str,
    blob: &BlobId,
) -> Result<FileState, Error> {
    state_at(store, graph, &commit.0, path, &blob.0)?
        .ok_or_else(|| Error::HistoryNotIndexed(format!("{path} at {}", commit.0.to_hex())))
}

/// The language files of a commit that differ from its first parent's, sorted by
/// path: those a merge explains by another parent, and the two sides to match.
struct Changed {
    inherited: Vec<FileState>,
    old: Vec<Present>,
    new: Vec<Present>,
}

fn classify<S: LineageStore>(
    repo: &Repo,
    store: &S,
    graph: &mut Graph,
    info: &CommitInfo,
    options: &Options,
) -> Result<Changed, Error> {
    let others = &info.parents[1..];
    let mut changed = Changed {
        inherited: Vec::new(),
        old: Vec::new(),
        new: Vec::new(),
    };
    for change in repo.changed_paths(Some(&info.parents[0]), &info.id)? {
        let Some(lang) = readable(&change.path, options) else {
            continue;
        };
        let old = within_limit(repo, change.old)?;
        let new = within_limit(repo, change.new)?;
        if let Some(new) = &new
            && let Some(state) = merge::inherited(repo, store, graph, others, &change.path, new)?
        {
            changed.inherited.push(state);
            continue;
        }
        let present = |blob: BlobId| Present {
            path: change.path.clone(),
            blob,
            lang,
        };
        // A file gone from a merge stays on the old side like any other: its
        // definitions may have moved, and their deletions are decided one by one.
        changed.old.extend(old.map(present));
        changed.new.extend(new.map(present));
    }
    Ok(changed)
}

/// Both sides parsed, every file in parallel; old lineages from the first parent.
fn sides<'s, S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    first: &CommitId,
    changed: &Changed,
    sources: &'s [Vec<u8>],
    seconds: f64,
) -> Result<(Side<'s>, Side<'s>), Error> {
    let files: Vec<&Present> = changed.old.iter().chain(&changed.new).collect();
    let parsed: Vec<Result<ParsedFile, Error>> = files
        .par_iter()
        .zip(sources)
        .map(|(p, source)| {
            parse_file(p.lang, source, Budget::seconds(seconds))
                .map_err(|OverBudget| over_budget(&p.path, seconds))
        })
        .collect();
    let mut parsed = parsed.into_iter();
    let mut old = Side { files: Vec::new() };
    for p in &changed.old {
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
    for p in &changed.new {
        new.files.push(SideFile {
            path: p.path.clone(),
            parsed: parsed.next().expect("one parse per file")?,
            lineages: Vec::new(),
        });
    }
    Ok((old, new))
}

/// The commit's states, sorted by path: those inherited, and one per new file with the
/// lineages found; and the new files' definitions that the cache lacks.
fn written<S: Store>(
    store: &S,
    inherited: Vec<FileState>,
    files: &[Present],
    new: &Side,
    lineages: Vec<Vec<LineageId>>,
) -> Result<(Vec<FileState>, Vec<CacheEntry>), Error> {
    let mut cache = Vec::new();
    let mut cached: BTreeSet<(&Oid, &str)> = BTreeSet::new();
    let mut states = inherited;
    for ((p, file), lineages) in files.iter().zip(&new.files).zip(lineages) {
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
    Ok((states, cache))
}

/// A commit with parents: matched against the first; at a merge, the rules of
/// [`merge`] apply on top.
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
    let is_merge = !others.is_empty();
    let changed = classify(repo, store, graph, info, options)?;
    if changed.old.is_empty() && changed.new.is_empty() {
        let mut states = changed.inherited;
        states.sort_by(|a, b| a.path.cmp(&b.path));
        return Ok(Processed {
            record: record(info, states, Vec::new()),
            cache: Vec::new(),
            parses: 0,
        });
    }
    let mut sources = Vec::with_capacity(changed.old.len() + changed.new.len());
    for p in changed.old.iter().chain(&changed.new) {
        sources.push(repo.read_blob(&p.blob)?);
    }
    let (old, new) = sides(store, graph, first, &changed, &sources, seconds)?;
    let parses = sources.len() as u64;
    let matching = match_commit(&old, &new).map_err(|e| match e {
        MatchError::OverBudget { path } => over_budget(&path, seconds),
    })?;

    let old_by_path: BTreeMap<&str, usize> = old
        .files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.path.as_str(), i))
        .collect();
    let first_view = |f: usize| -> merge::View {
        (old.files[f].parsed.defs(), old.files[f].lineages.as_slice())
    };
    let mut versions = merge::Versions::new(others);
    let commit = &info.id.0;
    let mut events = Events::new(commit);
    let mut lineages: Vec<Vec<LineageId>> = new
        .files
        .iter()
        .map(|f| Vec::with_capacity(f.parsed.defs().defs.len()))
        .collect();
    for o in &matching.outcomes {
        let file = &new.files[o.file];
        let lang = changed.new[o.file].lang;
        let def = &file.parsed.defs().defs[o.index];
        let (path, name) = (file.path.as_str(), def.name.as_str());
        let in_first = old_by_path.get(path).copied();
        // Outcomes come in (file, index) order, so each lineage lands at its index.
        debug_assert_eq!(lineages[o.file].len(), o.index);
        if is_merge
            && let Some(lineage) = versions.lineage_elsewhere(
                repo,
                store,
                graph,
                (path, lang),
                def,
                in_first.map(|f| old.files[f].parsed.defs()),
            )?
        {
            lineages[o.file].push(lineage);
            continue;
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
                let holders = if is_merge {
                    Some(merge::Holders::find(
                        repo,
                        store,
                        graph,
                        &mut versions,
                        lineage,
                        def,
                        [in_first.map(first_view), Some(first_view(old_file))],
                        [(path, lang), (&from.path, changed.old[old_file].lang)],
                    )?)
                } else {
                    None
                };
                for draft in &o.events {
                    if holders.as_ref().is_some_and(|h| !h.keeps(draft.kind)) {
                        continue;
                    }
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
                if is_merge
                    && let Some((lineage, same_shape)) =
                        versions.lineage_at_address(repo, store, graph, (path, lang), def)?
                {
                    // Any `copied_from` is dropped: it continues that parent's lineage.
                    if !same_shape {
                        events.add(lineage, EventKind::BodyChanged, path, name, |_| {});
                    }
                    lineages[o.file].push(lineage);
                    continue;
                }
                let lineage = LineageId::derive(commit, path, name);
                events.add(lineage, EventKind::Created, path, name, |e| {
                    e.copied_from = copied_from.map(|(f, i)| old.files[f].lineages[i]);
                });
                lineages[o.file].push(lineage);
            }
        }
    }

    let alive: BTreeSet<LineageId> = if is_merge {
        changed
            .inherited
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
        if is_merge && merge::deletion_explained(store, graph, lineage, &alive, others)? {
            continue;
        }
        let name = &from.parsed.defs().defs[i].name;
        events.add(lineage, EventKind::Deleted, &from.path, name, |_| {});
    }

    let (states, cache) = written(store, changed.inherited, &changed.new, &new, lineages)?;
    Ok(Processed {
        record: record(info, states, events.list),
        cache,
        parses,
    })
}
