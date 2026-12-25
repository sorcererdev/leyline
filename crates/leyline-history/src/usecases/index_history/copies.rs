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
//!
//! The work is a little for each created definition, however many definitions hold
//! the same code: the store filters by kind and, for a tiny definition, by name; each
//! distinct question is asked of it once per commit; a file's sizes are summed once;
//! and the candidates of a question are indexed by leading path, so that the first in
//! candidate order is looked up, not searched for.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_lang::domain::extract::FileDefs;
use sorcerer_leyline_lang::domain::hash::Hash;
use sorcerer_leyline_lang::domain::members::whole_sizes;
use sorcerer_leyline_lang::domain::registry::Language;
use sorcerer_leyline_store::domain::holder::Holder;
use sorcerer_leyline_store::domain::lineage::{Event, EventKind, FileState, LineageId};
use sorcerer_leyline_store::domain::oid::Oid;
use sorcerer_leyline_store::error::StoreError;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use super::commit::required_state;
use crate::domain::git::{BlobId, CommitId};
use crate::domain::lineage::counters::{count_copy_work, count_listing};
use crate::domain::matching::prefixes;
use crate::domain::options::Options;
use crate::domain::params::MIN_SIZE;
use crate::error::Error;
use crate::ports::repository::Repository;
use crate::usecases::lookup::{Graph, check_state};
use crate::usecases::syntactic::language_files;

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

/// What the store is asked: the definitions with this `tree` and kind, modules or not;
/// for a tiny definition, only those of its name.
type Question = (Hash, String, bool, Option<String>);

/// Each question's answer from the store: the cached definitions that hold it.
type Answers = BTreeMap<Question, Vec<Holder>>;

/// A definition the commit created whose question has an answer in the cache.
struct Wanted {
    event: usize,
    path: String,
    name: String,
    question: Question,
}

/// A candidate: a cached definition at a path of the first parent's tree that the
/// commit leaves unchanged. Ordered by (path, index).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Source {
    path: String,
    index: u32,
    blob: Oid,
}

/// Candidates by leading path: under each, the smallest by (path, index).
#[derive(Default)]
struct Nearest(BTreeMap<String, Source>);

impl Nearest {
    fn add(&mut self, source: &Source) {
        for prefix in prefixes(&source.path) {
            count_copy_work(1);
            match self.0.get_mut(&prefix) {
                Some(held) if *held <= *source => {}
                Some(held) => *held = source.clone(),
                None => {
                    self.0.insert(prefix, source.clone());
                }
            }
        }
    }

    /// The candidate with the longest leading path in common with `path`, then the
    /// smallest (path, index). The deepest leading path of `path` that some candidate
    /// has is the longest any shares, and every candidate under it shares exactly it.
    fn nearest(&self, path: &str) -> Option<&Source> {
        prefixes(path).iter().rev().find_map(|prefix| {
            count_copy_work(1);
            self.0.get(prefix)
        })
    }
}

/// The candidates of one question, placed in the tree: all of them, and those of each
/// name.
#[derive(Default)]
struct Sources {
    any: Nearest,
    named: BTreeMap<String, Nearest>,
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
pub(super) fn fill<S: Store + LineageStore, R: Repository>(
    repo: &R,
    store: &S,
    graph: &mut Graph,
    commit: &CommitId,
    first: &CommitId,
    changed: &BTreeSet<String>,
    options: &Options,
    made: &[Made],
    events: &mut [Event],
) -> Result<(), Error> {
    let (answers, wanted) = wanted(store, commit, made, events)?;
    if wanted.is_empty() {
        return Ok(());
    }
    let at = unchanged_files(repo, first, changed, options)?;
    let placed = placed(&answers, &at);
    set_copied_from(store, graph, first, wanted, &placed, events)
}

/// The created definitions with no source whose question the store has an answer to,
/// and each question's answer.
fn wanted<S: Store>(
    store: &S,
    commit: &CommitId,
    made: &[Made],
    events: &[Event],
) -> Result<(Answers, Vec<Wanted>), Error> {
    let by_path: BTreeMap<&str, &Made> = made.iter().map(|m| (m.path, m)).collect();
    let mut read: BTreeMap<&str, FileDefs> = BTreeMap::new();
    // Each file's whole sizes, and each question's answer from the store, once.
    let mut sizes: BTreeMap<&str, Vec<u64>> = BTreeMap::new();
    let mut answers: Answers = BTreeMap::new();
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
        let defs = defs_of(store, commit, file, &mut read)?;
        // A file taken whole has the other parent's state, read from the store.
        check_state(file.path, file.lineages, defs)?;
        if !sizes.contains_key(file.path) {
            count_copy_work(defs.defs.len() as u64);
            sizes.insert(file.path, whole_sizes(&defs.defs));
        }
        let def = &defs.defs[index];
        let module = index == 0;
        let tiny = sizes[file.path][index] < u64::from(MIN_SIZE);
        // A tiny definition is a copy only of one with the same full name. A module's
        // is its path, and no file the commit leaves unchanged is at the path of one
        // it creates.
        if tiny && module {
            continue;
        }
        let question: Question = (
            def.tree,
            def.kind.clone(),
            module,
            tiny.then(|| def.name.clone()),
        );
        ask(store, &question, &mut answers)?;
        if !answers[&question].is_empty() {
            wanted.push(Wanted {
                event: n,
                path: e.path.clone(),
                name: e.name.clone(),
                question,
            });
        }
    }
    Ok((answers, wanted))
}

/// A file's definitions: its own, or for a file taken whole, those the cache holds,
/// read once.
fn defs_of<'r, 'a: 'r, S: Store>(
    store: &S,
    commit: &CommitId,
    file: &Made<'a>,
    read: &'r mut BTreeMap<&'a str, FileDefs>,
) -> Result<&'r FileDefs, Error> {
    Ok(match file.defs {
        Some(defs) => defs,
        None => {
            if !read.contains_key(file.path) {
                let defs = store
                    .blob_defs(&file.blob.0, file.lang.name)?
                    .ok_or_else(|| {
                        Error::HistoryNotIndexed(format!("{} at {}", file.path, commit.0.to_hex()))
                    })?;
                read.insert(file.path, defs);
            }
            &read[file.path]
        }
    })
}

/// Asks the store a question it has not been asked in this commit.
fn ask<S: Store>(store: &S, question: &Question, answers: &mut Answers) -> Result<(), Error> {
    if !answers.contains_key(question) {
        // The copy's own blob is cached when the same content was indexed
        // before; it is no exception: the same blob at an unchanged path holds a
        // source.
        let (tree, kind, module, name) = question;
        let holders = store.defs_like(tree, kind, *module, name.as_deref())?;
        count_copy_work(1 + holders.len() as u64);
        answers.insert(question.clone(), holders);
    }
    Ok(())
}

/// The first parent's language files the commit leaves unchanged, by blob.
fn unchanged_files<R: Repository>(
    repo: &R,
    first: &CommitId,
    changed: &BTreeSet<String>,
    options: &Options,
) -> Result<BTreeMap<(Oid, &'static str), Vec<String>>, Error> {
    count_listing();
    let mut at: BTreeMap<(Oid, &str), Vec<String>> = BTreeMap::new();
    for (file, lang) in language_files(repo, first, options)?.files {
        if !changed.contains(&file.path) {
            at.entry((file.blob.0, lang.name))
                .or_default()
                .push(file.path);
        }
    }
    Ok(at)
}

/// Each question's holders that are in those files, indexed once.
fn placed<'q>(
    answers: &'q Answers,
    at: &BTreeMap<(Oid, &'static str), Vec<String>>,
) -> BTreeMap<&'q Question, Sources> {
    let mut placed: BTreeMap<&Question, Sources> = BTreeMap::new();
    for (question, holders) in answers {
        let mut sources = Sources::default();
        for h in holders {
            let blob = Oid(h.blob.clone());
            let Some(paths) = at.get(&(blob.clone(), h.language.as_str())) else {
                continue;
            };
            for path in paths {
                let source = Source {
                    path: path.clone(),
                    index: h.index,
                    blob: blob.clone(),
                };
                sources.any.add(&source);
                sources
                    .named
                    .entry(h.name.clone())
                    .or_default()
                    .add(&source);
            }
        }
        placed.insert(question, sources);
    }
    placed
}

/// Sets each wanted event's `copied_from` to the lineage of its first candidate, if it
/// has one.
fn set_copied_from<S: LineageStore>(
    store: &S,
    graph: &mut Graph,
    first: &CommitId,
    wanted: Vec<Wanted>,
    placed: &BTreeMap<&Question, Sources>,
    events: &mut [Event],
) -> Result<(), Error> {
    // The states of the files that hold a source, each read once.
    let mut states: BTreeMap<(String, Oid), FileState> = BTreeMap::new();
    for w in wanted {
        let sources = &placed[&w.question];
        // The candidate order: the same full name first, then the longest common
        // leading path, then the smaller (path, index). Total: no two candidates share
        // a path and index.
        let named = sources.named.get(&w.name);
        let best = named
            .and_then(|n| n.nearest(&w.path))
            .or_else(|| sources.any.nearest(&w.path));
        let Some(source) = best else {
            continue;
        };
        let key = (source.path.clone(), source.blob.clone());
        if !states.contains_key(&key) {
            let blob = BlobId(source.blob.clone());
            let state = required_state(store, graph, first, &source.path, &blob)?;
            count_copy_work(state.lineages.len() as u64);
            states.insert(key.clone(), state);
        }
        let lineage = states[&key]
            .lineages
            .get(source.index as usize)
            .copied()
            .ok_or_else(|| {
                StoreError::Corrupt(format!(
                    "no lineage for definition {} of {}",
                    source.index, source.path
                ))
            })?;
        events[w.event].copied_from = Some(lineage);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::cmp::Reverse;

    use sorcerer_leyline_store::Oid;

    use super::{Nearest, Source};

    /// The leading path components two paths share.
    fn common(a: &str, b: &str) -> usize {
        a.split('/')
            .zip(b.split('/'))
            .take_while(|(x, y)| x == y)
            .count()
    }

    /// The index by leading path answers as a scan of every candidate does: the
    /// longest common leading path, then the smallest (path, index).
    #[test]
    fn the_nearest_candidate_is_the_first_in_candidate_order() {
        let paths = [
            "a.py",
            "a/x.py",
            "a/y.py",
            "a/b/x.py",
            "a/b/c/z.py",
            "b/x.py",
            "c.py",
            "a/b",
        ];
        let mut state = 9u64;
        let mut below = |m: usize| {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((state >> 33) as usize) % m
        };
        for round in 0..200 {
            let mut all = Vec::new();
            let mut nearest = Nearest::default();
            for _ in 0..1 + below(6) {
                let source = Source {
                    path: paths[below(paths.len())].to_string(),
                    index: below(4) as u32,
                    blob: Oid(vec![0; 20]),
                };
                nearest.add(&source);
                all.push(source);
            }
            for wanted in ["a/b/c/new.py", "a/new.py", "new.py", "a/b", "d/e/new.py"] {
                let expected = all
                    .iter()
                    .min_by_key(|s| (Reverse(common(&s.path, wanted)), &s.path, s.index));
                assert_eq!(
                    nearest.nearest(wanted).map(|s| (&s.path, s.index)),
                    expected.map(|s| (&s.path, s.index)),
                    "round {round}, {wanted}"
                );
            }
        }
    }
}
