//! One commit's lineage record: its states and its events, from its parents' states.
//!
//! A root (or a commit whose parents are missing) creates every definition. Any other
//! commit is matched against its first parent over the language files that differ from
//! it. In a merge, a file equal to another parent's takes that parent's state, and of
//! the rest, a definition equal in address and content to one in another parent takes
//! that parent's lineage; only what no parent explains produces events.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;
use sorcerer_leyline_lang::budget::{Budget, OverBudget};
use sorcerer_leyline_lang::domain::extract::{Definition, FileDefs, analyze_within};
use sorcerer_leyline_lang::domain::parsed::{ParsedFile, parse_file};
use sorcerer_leyline_lang::domain::ready::Ready;
use sorcerer_leyline_lang::domain::registry::{Language, for_path};
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::domain::lineage::{
    CommitRecord, Event, EventKind, FileState, LineageId,
};
use sorcerer_leyline_store::domain::oid::Oid;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use super::copies;
use super::merge;
use crate::domain::git::{BlobId, CommitId, CommitInfo, TreeFile};
use crate::domain::matching::{Matching, Origin, Outcome, Side, SideFile, match_commit};
use crate::domain::options::Options;
use crate::error::{Error, MatchError};
use crate::ports::repository::{Reader, Repository};
use crate::usecases::lookup::{Graph, check_state, state_at};
use crate::usecases::ready::ready_each;
use crate::usecases::syntactic::language_files;

/// A blob's definitions, as the cache takes them.
type CacheEntry = (Vec<u8>, FileDefs);

/// Each definition's take, by file and by index in the file; `None` while undecided.
type FileTakes = Vec<Vec<Option<merge::Take>>>;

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

pub(crate) fn process<R: Repository, S: Store + LineageStore, G: Grammars + ?Sized>(
    repo: &R,
    store: &S,
    grammars: &G,
    graph: &mut Graph,
    info: &CommitInfo,
    options: &Options,
) -> Result<Processed, Error> {
    if info.parents.is_empty() || info.missing_parents {
        root(repo, store, grammars, info, options)
    } else {
        descendant(repo, store, grammars, graph, info, options)
    }
}

fn record(info: &CommitInfo, states: Vec<FileState>, events: Vec<Event>) -> CommitRecord {
    CommitRecord {
        commit: info.id.0.clone(),
        parents: info.parents.iter().map(|p| p.0.clone()).collect(),
        missing_parents: info.missing_parents,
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
fn root<R: Repository, S: Store, G: Grammars + ?Sized>(
    repo: &R,
    store: &S,
    grammars: &G,
    info: &CommitInfo,
    options: &Options,
) -> Result<Processed, Error> {
    let files = language_files(repo, &info.id, options)?.files;
    let seconds = options.file_budget_seconds;
    let (all_defs, cache) = cached_or_parsed(repo, store, grammars, &files, seconds)?;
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
/// path order fails the call. A grammar is asked only for the blobs the cache lacks,
/// before any is parsed; the first that cannot be had fails the call.
fn cached_or_parsed<R: Repository, S: Store, G: Grammars + ?Sized>(
    repo: &R,
    store: &S,
    grammars: &G,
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
    let readies = ready_each(grammars, todo.iter().map(|&i| files[i].1))?;
    let parsed: Vec<Result<FileDefs, Error>> = todo
        .par_iter()
        .zip(readies)
        .map_init(
            || repo.reader(),
            |reader, (&i, ready)| {
                let (file, _) = &files[i];
                let source = reader.read_blob(&file.blob)?;
                analyze_within(ready, &source, Budget::seconds(seconds))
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

/// The blob at a path in a commit, as a language file within the size limit.
pub(super) fn blob_within_limit<R: Repository>(
    repo: &R,
    commit: &CommitId,
    path: &str,
) -> Result<Option<BlobId>, Error> {
    repo.within_limit(repo.blob_at(commit, path)?)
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
    inherited: Vec<merge::InheritedFile>,
    old: Vec<Present>,
    new: Vec<Present>,
    /// Every path that differs from the first parent's, language file or not.
    paths: BTreeSet<String>,
}

fn classify<R: Repository, S: LineageStore>(
    repo: &R,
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
        paths: BTreeSet::new(),
    };
    for change in repo.changed_paths(Some(&info.parents[0]), &info.id)? {
        changed.paths.insert(change.path.clone());
        let Some(lang) = readable(&change.path, options) else {
            continue;
        };
        let old = repo.within_limit(change.old)?;
        let new = repo.within_limit(change.new)?;
        if let Some(new) = &new
            && let Some(state) = merge::inherited(repo, store, graph, others, &change.path, new)?
        {
            changed.inherited.push(merge::InheritedFile {
                state,
                lang,
                first_blob: old,
            });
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
    (readies, sources): (&[&'static Ready], &'s [Vec<u8>]),
    seconds: f64,
) -> Result<(Side<'s>, Side<'s>), Error> {
    let files: Vec<&Present> = changed.old.iter().chain(&changed.new).collect();
    let parsed: Vec<Result<ParsedFile, Error>> = files
        .par_iter()
        .zip(readies)
        .zip(sources)
        .map(|((p, ready), source)| {
            parse_file(ready, source, Budget::seconds(seconds))
                .map_err(|OverBudget| over_budget(&p.path, seconds))
        })
        .collect();
    let mut parsed = parsed.into_iter();
    let mut old = Side { files: Vec::new() };
    for p in &changed.old {
        let parsed = parsed.next().expect("one parse per file")?;
        let lineages = required_state(store, graph, first, &p.path, &p.blob)?.lineages;
        check_state(&p.path, &lineages, parsed.defs())?;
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

/// At a merge, under the one-address rule: the states of the files taken whole from
/// other parents, and for each definition of the match the lineage another parent
/// would give it, taken or refused. The first parent's holders are placed first: the
/// definitions its match continued, and the entries of a file taken whole that it
/// holds at the same address. Then the continued definitions' takes are decided, one
/// that takes another lineage releasing its own, repeated until nothing changes; then
/// the created definitions' takes and the rest of the files taken whole, in (path,
/// index) order. `created` events for the entries of a taken file that are refused go
/// into `events`.
#[allow(clippy::too_many_arguments)]
fn merge_takes<R: Repository, S: Store + LineageStore>(
    repo: &R,
    store: &S,
    graph: &mut Graph,
    info: &CommitInfo,
    changed: &Changed,
    (old, new): (&Side, &Side),
    matching: &Matching,
    versions: &mut merge::Versions,
    events: &mut Events,
) -> Result<(Vec<FileState>, FileTakes), Error> {
    let mut placed = merge::Placed::new(&info.parents[0], &changed.paths);
    let by_file = place_continued(&mut placed, matching, (old, new));
    let mut wholes = Vec::with_capacity(changed.inherited.len());
    for file in &changed.inherited {
        wholes.push(merge::place_held_by_first(
            store,
            graph,
            &mut placed,
            &info.id,
            file,
        )?);
    }
    let old_by_path = by_path(old);
    let takes = by_file.iter().map(|os| vec![None; os.len()]).collect();
    let mut merging = Takes {
        repo,
        store,
        graph,
        changed,
        old,
        new,
        versions,
        placed,
        by_file,
        old_by_path,
        takes,
    };

    // Continued definitions first, until a pass changes nothing.
    while merging.continued_pass()? {}

    // Then created definitions and files taken whole, in (path, index) order.
    let states = merging.created_and_whole(&info.id, &wholes, events)?;
    Ok((states, merging.takes))
}

/// The match's outcomes by new file, with the first parent's lineage of each continued
/// definition placed at its address.
fn place_continued<'m>(
    placed: &mut merge::Placed,
    matching: &'m Matching,
    (old, new): (&Side, &Side),
) -> Vec<Vec<&'m Outcome>> {
    let mut by_file: Vec<Vec<&Outcome>> = vec![Vec::new(); new.files.len()];
    for o in &matching.outcomes {
        by_file[o.file].push(o);
        if let Origin::Continues {
            old_file,
            old_index,
            ..
        } = o.origin
        {
            let def = &new.files[o.file].parsed.defs().defs[o.index];
            let path = &new.files[o.file].path;
            placed.place(
                old.files[old_file].lineages[old_index],
                path,
                &def.name,
                def.shape,
            );
        }
    }
    by_file
}

/// The index of each file of a side, by path.
fn by_path<'a>(side: &'a Side) -> BTreeMap<&'a str, usize> {
    side.files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.path.as_str(), i))
        .collect()
}

/// What [`merge_takes`] decides with: the match's sides and outcomes by file, what is
/// placed so far, and each definition's take.
struct Takes<'t, 's, 'v, R, S> {
    repo: &'t R,
    store: &'t S,
    graph: &'t mut Graph,
    changed: &'t Changed,
    old: &'t Side<'s>,
    new: &'t Side<'s>,
    versions: &'t mut merge::Versions<'v>,
    placed: merge::Placed<'t>,
    by_file: Vec<Vec<&'t Outcome>>,
    old_by_path: BTreeMap<&'t str, usize>,
    takes: FileTakes,
}

impl<'t, R: Repository, S: Store + LineageStore> Takes<'t, '_, '_, R, S> {
    /// The first parent's definitions at new file `n`'s path, if it had the file.
    fn first_defs(&self, n: usize) -> Option<&'t FileDefs> {
        let old = self.old;
        self.old_by_path
            .get(self.new.files[n].path.as_str())
            .map(|&f| old.files[f].parsed.defs())
    }

    /// One pass over the continued definitions not yet taken: each takes another
    /// parent's lineage if it applies and the one-address rule lets it. Whether one
    /// was taken.
    fn continued_pass(&mut self) -> Result<bool, Error> {
        let (old, new) = (self.old, self.new);
        let mut progress = false;
        for (n, outcomes) in self.by_file.iter().enumerate() {
            let file = &new.files[n];
            let lang = self.changed.new[n].lang;
            for o in outcomes {
                let Origin::Continues {
                    old_file,
                    old_index,
                    ..
                } = o.origin
                else {
                    continue;
                };
                if matches!(self.takes[n][o.index], Some(merge::Take::Taken(..))) {
                    continue;
                }
                let def = &file.parsed.defs().defs[o.index];
                let first = self.first_defs(n);
                let Some(lineage) = self.versions.lineage_elsewhere(
                    self.repo,
                    self.store,
                    self.graph,
                    (&file.path, lang),
                    def,
                    first,
                )?
                else {
                    continue;
                };
                let decided = merge::decide(
                    self.repo,
                    self.store,
                    self.graph,
                    &mut self.placed,
                    &file.path,
                    def,
                    (lineage, None),
                )?;
                if let merge::Take::Taken(taken, _) = decided {
                    // Another parent may hold the definition's own lineage here: taking
                    // it back releases nothing.
                    let own = old.files[old_file].lineages[old_index];
                    if taken != own {
                        self.placed.release(own, &file.path, &def.name);
                    }
                    progress = true;
                }
                self.takes[n][o.index] = Some(decided);
            }
        }
        Ok(progress)
    }

    /// The created definitions' takes and the files taken whole, merged in (path, index)
    /// order; the states of the files taken whole.
    fn created_and_whole(
        &mut self,
        commit: &CommitId,
        wholes: &[merge::Whole],
        events: &mut Events,
    ) -> Result<Vec<FileState>, Error> {
        let (changed, new) = (self.changed, self.new);
        let inherited = &changed.inherited;
        let mut states = Vec::with_capacity(inherited.len());
        let (mut i, mut n) = (0, 0);
        while i < inherited.len() || n < new.files.len() {
            let inherited_next = n == new.files.len()
                || (i < inherited.len() && inherited[i].state.path < new.files[n].path);
            if inherited_next {
                states.push(self.taken_whole(commit, &inherited[i], &wholes[i], events)?);
                i += 1;
            } else {
                self.created_takes(n)?;
                n += 1;
            }
        }
        Ok(states)
    }

    /// A file taken whole, under the one-address rule: its state, and a `created` event
    /// for each entry refused its lineage.
    fn taken_whole(
        &mut self,
        commit: &CommitId,
        file: &merge::InheritedFile,
        whole: &merge::Whole,
        events: &mut Events,
    ) -> Result<FileState, Error> {
        let (state, created) = merge::inherited_once(
            self.repo,
            self.store,
            self.graph,
            &mut self.placed,
            commit,
            file,
            whole,
        )?;
        for (name, lineage, copied) in created {
            events.add(lineage, EventKind::Created, &state.path, &name, |e| {
                e.copied_from = copied;
            });
        }
        Ok(state)
    }

    /// The take of each definition of new file `n` that the match created.
    fn created_takes(&mut self, n: usize) -> Result<(), Error> {
        let file = &self.new.files[n];
        let lang = self.changed.new[n].lang;
        for o in &self.by_file[n] {
            if !matches!(o.origin, Origin::Created { .. }) {
                continue;
            }
            let def = &file.parsed.defs().defs[o.index];
            let first = self.first_defs(n);
            self.takes[n][o.index] = merge::take(
                self.repo,
                self.store,
                self.graph,
                self.versions,
                &mut self.placed,
                (&file.path, lang),
                def,
                true,
                first,
            )?;
        }
        Ok(())
    }
}

/// At a merge, no lineage a parent holds ends without a `deleted`: each one the merge
/// does not carry gets `deleted` at its address in that parent, unless another
/// parent's history deleted it. The first parent's are those of the files the merge
/// changes; the other parents' those of the files their side changed.
#[allow(clippy::too_many_arguments)]
fn merge_deletions<R: Repository, S: Store + LineageStore>(
    repo: &R,
    store: &S,
    graph: &mut Graph,
    info: &CommitInfo,
    options: &Options,
    changed: &Changed,
    old: &Side,
    alive: &BTreeSet<LineageId>,
    events: &mut Events,
) -> Result<(), Error> {
    let parents = &info.parents;
    let mut held: Vec<merge::Held> = Vec::new();
    for f in &old.files {
        for (d, l) in f.parsed.defs().defs.iter().zip(&f.lineages) {
            held.push(merge::Held {
                parent: 0,
                path: f.path.clone(),
                name: d.name.clone(),
                lineage: *l,
            });
        }
    }
    for file in &changed.inherited {
        let Some(blob) = &file.first_blob else {
            continue;
        };
        let path = &file.state.path;
        let defs = store.blob_defs(&blob.0.0, file.lang.name)?.ok_or_else(|| {
            Error::HistoryNotIndexed(format!("{path} at {}", parents[0].0.to_hex()))
        })?;
        let state = required_state(store, graph, &parents[0], path, blob)?;
        check_state(path, &state.lineages, &defs)?;
        for (d, l) in defs.defs.iter().zip(state.lineages) {
            held.push(merge::Held {
                parent: 0,
                path: path.clone(),
                name: d.name.clone(),
                lineage: l,
            });
        }
    }
    held.extend(merge::other_sides(repo, store, graph, parents, |p| {
        readable(p, options)
    })?);
    let mut unchanged = merge::Unchanged::new(&parents[0], &changed.paths);
    let mut ended: BTreeSet<LineageId> = BTreeSet::new();
    for h in held {
        if alive.contains(&h.lineage) || ended.contains(&h.lineage) {
            continue;
        }
        if unchanged.carries(repo, store, graph, h.lineage, &h.path)? {
            continue;
        }
        let elsewhere: Vec<CommitId> = parents
            .iter()
            .enumerate()
            .filter(|&(k, _)| k != h.parent)
            .map(|(_, p)| p.clone())
            .collect();
        ended.insert(h.lineage);
        if merge::deletion_explained(store, graph, h.lineage, alive, &elsewhere)? {
            continue;
        }
        events.add(h.lineage, EventKind::Deleted, &h.path, &h.name, |_| {});
    }
    Ok(())
}

/// At a merge, `reordered` is decided here, for every container of the files matched,
/// once every definition has its lineage: by [`merge::reordered`], from the order each
/// parent has for the container's members. The match against the first parent is one
/// witness among them (`matched` holds the containers whose members it found in
/// another order); a container that took another parent's lineage, or whose moved
/// member came from another parent, is judged like any other.
///
/// Every parent that holds the container is asked. The other parents are asked at the
/// container's path and at every path its lineage's events name, which is everywhere a
/// commit can hold it. The first parent holds it, if at all, in a file the merge
/// changes (in a file the merge leaves alone it would be the merge's own holder, and
/// the definition here would not have the lineage): a file that was matched, or one
/// the merge takes whole from another parent, which is read when a container is not in
/// a matched file.
#[allow(clippy::too_many_arguments)]
fn merge_reorders<R: Repository, S: Store + LineageStore>(
    repo: &R,
    store: &S,
    graph: &mut Graph,
    first_parent: &CommitId,
    changed: &Changed,
    (old, new): (&Side, &Side),
    matching: &Matching,
    lineages: &[Vec<LineageId>],
    created: &BTreeSet<LineageId>,
    matched: &BTreeSet<(usize, usize)>,
    versions: &mut merge::Versions,
    events: &mut Events,
) -> Result<(), Error> {
    let mut first: merge::Members = BTreeMap::new();
    for f in &old.files {
        first.append(&mut merge::members(f.parsed.defs(), &f.lineages));
    }
    // The first parent's versions of the files taken whole, by path; each read once.
    let taken_whole: BTreeMap<&str, &merge::InheritedFile> = changed
        .inherited
        .iter()
        .map(|f| (f.state.path.as_str(), f))
        .collect();
    let mut first_of_whole: BTreeMap<&str, merge::Members> = BTreeMap::new();
    let here: Vec<merge::Members> = new
        .files
        .iter()
        .zip(lineages)
        .map(|(f, lineages)| merge::members(f.parsed.defs(), lineages))
        .collect();
    for o in &matching.outcomes {
        let container = lineages[o.file][o.index];
        if created.contains(&container) {
            continue;
        }
        let Some(inside) = here[o.file].get(&container) else {
            continue;
        };
        let required: Vec<LineageId> = inside
            .iter()
            .copied()
            .filter(|l| !created.contains(l))
            .collect();
        if required.len() < 2 {
            continue;
        }
        let file = &new.files[o.file];
        let mut paths = BTreeSet::from([file.path.clone()]);
        for e in store.events(container)? {
            paths.insert(e.path);
            if let Some((p, _)) = e.from {
                paths.insert(p);
            }
        }
        if !first.contains_key(&container) {
            for (path, whole) in &taken_whole {
                if paths.contains(*path) && !first_of_whole.contains_key(path) {
                    let members = merge::first_members(store, graph, first_parent, whole)?;
                    first_of_whole.insert(path, members);
                }
            }
        }
        let first_order = first.get(&container).or_else(|| {
            paths
                .iter()
                .find_map(|p| first_of_whole.get(p.as_str())?.get(&container))
        });
        let others = versions.orders_of(repo, store, graph, container, &paths)?;
        let reordered = merge::reordered(
            &required,
            first_order.map(Vec::as_slice),
            &others,
            matched.contains(&(o.file, o.index)),
        );
        if !reordered {
            continue;
        }
        // The link to the first parent, when the container's lineage is its own, may
        // be a guess; a lineage taken from another parent is taken by its address.
        let guess = match o.origin {
            Origin::Continues {
                old_file,
                old_index,
                guess,
            } if old.files[old_file].lineages[old_index] == container => guess,
            _ => None,
        };
        let name = &file.parsed.defs().defs[o.index].name;
        events.add(container, EventKind::Reordered, &file.path, name, |e| {
            e.guess = guess;
        });
    }
    Ok(())
}

/// A commit with parents: matched against the first; at a merge, the rules of
/// [`merge`] apply on top.
fn descendant<R: Repository, S: Store + LineageStore, G: Grammars + ?Sized>(
    repo: &R,
    store: &S,
    grammars: &G,
    graph: &mut Graph,
    info: &CommitInfo,
    options: &Options,
) -> Result<Processed, Error> {
    let seconds = options.file_budget_seconds;
    let first = &info.parents[0];
    let others = &info.parents[1..];
    let is_merge = !others.is_empty();
    let changed = classify(repo, store, graph, info, options)?;
    // A merge goes on even when it equals its first parent: another parent may hold
    // lineages it does not carry.
    if !is_merge && changed.old.is_empty() && changed.new.is_empty() {
        return Ok(Processed {
            record: record(info, Vec::new(), Vec::new()),
            cache: Vec::new(),
            parses: 0,
        });
    }
    let mut sources = Vec::with_capacity(changed.old.len() + changed.new.len());
    for p in changed.old.iter().chain(&changed.new) {
        sources.push(repo.read_blob(&p.blob)?);
    }
    // Every file of both sides is parsed: each one's language is made ready first.
    let readies = ready_each(
        grammars,
        changed.old.iter().chain(&changed.new).map(|p| p.lang),
    )?;
    let (old, new) = sides(store, graph, first, &changed, (&readies, &sources), seconds)?;
    let parses = sources.len() as u64;
    let matching = match_commit(&old, &new).map_err(|e| match e {
        MatchError::OverBudget { path } => over_budget(&path, seconds),
    })?;

    let mut descent = Descent {
        repo,
        store,
        graph,
        info,
        is_merge,
        changed: &changed,
        old: &old,
        new: &new,
        old_by_path: by_path(&old),
        versions: merge::Versions::new(others),
        events: Events::new(&info.id.0),
        created: BTreeSet::new(),
        matched_reordered: BTreeSet::new(),
    };
    let (inherited, takes) = descent.takes(&matching)?;
    let lineages = descent.lineages(&matching, &takes)?;
    // Each container's `reordered` comes after the events of its lineage added above.
    descent.reorders(&matching, &lineages)?;
    descent.deletions(options, &matching, &inherited, &lineages)?;
    // A created definition with no source yet may be a copy of one the commit leaves
    // untouched.
    descent.copy_sources(options, &inherited, &lineages)?;
    let (states, cache) = written(store, inherited, &changed.new, &new, lineages)?;
    Ok(Processed {
        record: record(info, states, descent.events.list),
        cache,
        parses,
    })
}

/// The first parent's version of an old file: its definitions and their lineages.
fn first_view<'a>(old: &'a Side, f: usize) -> merge::View<'a> {
    (old.files[f].parsed.defs(), old.files[f].lineages.as_slice())
}

/// What [`descendant`] decides with once both sides are matched: the commit, its
/// sides, and what deciding its definitions' lineages adds to.
struct Descent<'d, 's, R, S> {
    repo: &'d R,
    store: &'d S,
    graph: &'d mut Graph,
    info: &'d CommitInfo,
    is_merge: bool,
    changed: &'d Changed,
    old: &'d Side<'s>,
    new: &'d Side<'s>,
    old_by_path: BTreeMap<&'d str, usize>,
    versions: merge::Versions<'d>,
    events: Events,
    // At a merge, for `merge_reorders`: the lineages created here, and the containers
    // whose members the match found in another order.
    created: BTreeSet<LineageId>,
    matched_reordered: BTreeSet<(usize, usize)>,
}

impl<'d, R: Repository, S: Store + LineageStore> Descent<'d, '_, R, S> {
    /// At a merge, the states of the files taken whole and each definition's take, by
    /// [`merge_takes`]; otherwise none.
    fn takes(&mut self, matching: &Matching) -> Result<(Vec<FileState>, FileTakes), Error> {
        if self.is_merge {
            merge_takes(
                self.repo,
                self.store,
                self.graph,
                self.info,
                self.changed,
                (self.old, self.new),
                matching,
                &mut self.versions,
                &mut self.events,
            )
        } else {
            Ok((Vec::new(), Vec::new()))
        }
    }

    /// The lineage of each definition of the match, by the first case it falls in, in
    /// (file, index) order.
    fn lineages(
        &mut self,
        matching: &Matching,
        takes: &[Vec<Option<merge::Take>>],
    ) -> Result<Vec<Vec<LineageId>>, Error> {
        let new = self.new;
        let mut lineages: Vec<Vec<LineageId>> = new
            .files
            .iter()
            .map(|f| Vec::with_capacity(f.parsed.defs().defs.len()))
            .collect();
        for o in &matching.outcomes {
            let file = &new.files[o.file];
            let lang = self.changed.new[o.file].lang;
            let def = &file.parsed.defs().defs[o.index];
            let (path, name) = (file.path.as_str(), def.name.as_str());
            // Outcomes come in (file, index) order, so each lineage lands at its index.
            debug_assert_eq!(lineages[o.file].len(), o.index);
            if self.is_merge && o.events.iter().any(|d| d.kind == EventKind::Reordered) {
                self.matched_reordered.insert((o.file, o.index));
            }
            let take = takes.get(o.file).and_then(|t| t[o.index].as_ref());
            let lineage = if let Some(lineage) = self.taken(take, path, name) {
                lineage
            } else if let Some(lineage) = self.refused(take, &o.origin, path, def) {
                lineage
            } else {
                match o.origin {
                    Origin::Continues {
                        old_file,
                        old_index,
                        guess,
                    } => self.continued(o, (old_file, old_index, guess), (path, lang), def)?,
                    Origin::Created { copied_from } => self.created(copied_from, path, name),
                }
            };
            lineages[o.file].push(lineage);
        }
        Ok(lineages)
    }

    /// Taken from another parent at a merge: that lineage, with the take's event if it
    /// has one. `None` if the definition took nothing.
    fn taken(&mut self, take: Option<&merge::Take>, path: &str, name: &str) -> Option<LineageId> {
        let Some(merge::Take::Taken(lineage, event)) = take else {
            return None;
        };
        if let Some(kind) = event {
            self.events.add(*lineage, *kind, path, name, |_| {});
        }
        Some(*lineage)
    }

    /// Created, and refused another parent's lineage: a lineage of its own, copied from
    /// the refused one when the shapes are equal. `None` if this is not the case.
    fn refused(
        &mut self,
        take: Option<&merge::Take>,
        origin: &Origin,
        path: &str,
        def: &Definition,
    ) -> Option<LineageId> {
        let (Some(merge::Take::Refused(held, shape)), Origin::Created { copied_from }) =
            (take, origin)
        else {
            return None;
        };
        let name = def.name.as_str();
        // Another parent's lineage is placed elsewhere in the merge: created here.
        let lineage = LineageId::derive(&self.info.id.0, path, name);
        let copied = if def.shape == *shape {
            Some(*held)
        } else {
            copied_from.map(|(f, i)| self.old.files[f].lineages[i])
        };
        self.events
            .add(lineage, EventKind::Created, path, name, |e| {
                e.copied_from = copied;
            });
        if self.is_merge {
            self.created.insert(lineage);
        }
        Some(lineage)
    }

    /// Continues a definition of the first parent: its lineage, with the match's events
    /// for it that the merge, if it is one, keeps.
    fn continued(
        &mut self,
        o: &Outcome,
        (old_file, old_index, guess): (usize, usize, Option<f64>),
        (path, lang): (&str, &'static Language),
        def: &Definition,
    ) -> Result<LineageId, Error> {
        let old = self.old;
        let from = &old.files[old_file];
        let lineage = from.lineages[old_index];
        let from_name = &from.parsed.defs().defs[old_index].name;
        let holders = if self.is_merge {
            let in_first = self.old_by_path.get(path).copied();
            Some(merge::Holders::find(
                self.repo,
                self.store,
                self.graph,
                &mut self.versions,
                lineage,
                def,
                [
                    in_first.map(|f| first_view(old, f)),
                    Some(first_view(old, old_file)),
                ],
                [(path, lang), (&from.path, self.changed.old[old_file].lang)],
            )?)
        } else {
            None
        };
        for draft in &o.events {
            if holders.as_ref().is_some_and(|h| !h.keeps(draft.kind)) {
                continue;
            }
            // At a merge the match is one witness of a reorder among several.
            if self.is_merge && draft.kind == EventKind::Reordered {
                continue;
            }
            self.events.add(lineage, draft.kind, path, &def.name, |e| {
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
        Ok(lineage)
    }

    /// Created by the match: a lineage of its own, copied from the one the match names,
    /// if any.
    fn created(
        &mut self,
        copied_from: Option<(usize, usize)>,
        path: &str,
        name: &str,
    ) -> LineageId {
        let lineage = LineageId::derive(&self.info.id.0, path, name);
        let old = self.old;
        self.events
            .add(lineage, EventKind::Created, path, name, |e| {
                e.copied_from = copied_from.map(|(f, i)| old.files[f].lineages[i]);
            });
        if self.is_merge {
            self.created.insert(lineage);
        }
        lineage
    }

    /// At a merge, each container's `reordered`, by [`merge_reorders`].
    fn reorders(&mut self, matching: &Matching, lineages: &[Vec<LineageId>]) -> Result<(), Error> {
        if self.is_merge {
            merge_reorders(
                self.repo,
                self.store,
                self.graph,
                &self.info.parents[0],
                self.changed,
                (self.old, self.new),
                matching,
                lineages,
                &self.created,
                &self.matched_reordered,
                &mut self.versions,
                &mut self.events,
            )?;
        }
        Ok(())
    }

    /// The `deleted` events: at a merge by [`merge_deletions`], of the lineages nothing
    /// here carries; otherwise of the definitions the match deleted.
    fn deletions(
        &mut self,
        options: &Options,
        matching: &Matching,
        inherited: &[FileState],
        lineages: &[Vec<LineageId>],
    ) -> Result<(), Error> {
        let alive: BTreeSet<LineageId> = if self.is_merge {
            inherited
                .iter()
                .flat_map(|s| s.lineages.iter().copied())
                .chain(lineages.iter().flatten().copied())
                .collect()
        } else {
            BTreeSet::new()
        };
        if self.is_merge {
            merge_deletions(
                self.repo,
                self.store,
                self.graph,
                self.info,
                options,
                self.changed,
                self.old,
                &alive,
                &mut self.events,
            )?;
        } else {
            for &(f, i) in &matching.deleted {
                let from = &self.old.files[f];
                let name = &from.parsed.defs().defs[i].name;
                self.events.add(
                    from.lineages[i],
                    EventKind::Deleted,
                    &from.path,
                    name,
                    |_| {},
                );
            }
        }
        Ok(())
    }

    /// The `copied_from` of created definitions whose source is in a file the commit
    /// leaves untouched, by [`copies::fill`].
    fn copy_sources(
        &mut self,
        options: &Options,
        inherited: &[FileState],
        lineages: &[Vec<LineageId>],
    ) -> Result<(), Error> {
        let made: Vec<copies::Made> = self
            .changed
            .inherited
            .iter()
            .zip(inherited)
            .map(|(file, state)| copies::Made {
                path: &state.path,
                blob: &state.blob,
                lang: file.lang,
                defs: None,
                lineages: &state.lineages,
            })
            .chain(
                self.changed
                    .new
                    .iter()
                    .zip(&self.new.files)
                    .zip(lineages)
                    .map(|((p, file), lineages)| copies::Made {
                        path: &p.path,
                        blob: &p.blob.0,
                        lang: p.lang,
                        defs: Some(file.parsed.defs()),
                        lineages,
                    }),
            )
            .collect();
        copies::fill(
            self.repo,
            self.store,
            self.graph,
            &self.info.id,
            &self.info.parents[0],
            &self.changed.paths,
            options,
            &made,
            &mut self.events.list,
        )
    }
}
