//! The semantic diff between two commits (design 7): what was added, removed, changed,
//! reordered, moved or renamed with its content identical, or had only its references
//! updated, and how many files changed in formatting, comments and docs alone.
//!
//! Pairing has two steps, so the answer depends only on the history. Definitions at the
//! two ends that share a lineage are paired; then the matcher runs between the two
//! trees over what is left, starting from those pairs, and gives the events of every
//! pair. A pair whose lineage a guess carried across is given as a guess: it supplies
//! no rename. Only the language files that differ between the two ends take part.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;
use sorcerer_leyline_lang::{
    Budget, Language, OverBudget, ParsedFile, Renames, address, for_path, own_name, parse_file,
};
use sorcerer_leyline_store::{EventKind, LineageId, LineageStore, Oid, Store};

use crate::lineage::check_state;
use crate::ports::repository::Repository;
use crate::{
    BlobId, CommitId, Error, EventDraft, GivenPair, MatchError, Options, Origin, Outcome, Side,
    SideFile, index_history, lineages_at, match_with,
};

/// What differs between two commits. Every list is sorted by address; each definition
/// of either end is in at most one list.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct SemanticDiff {
    /// Definitions nothing at the first commit continues: addresses at the second.
    pub added: Vec<String>,
    /// Definitions nothing at the second commit continues: addresses at the first.
    pub removed: Vec<String>,
    pub changed: Vec<ChangedDef>,
    pub reordered: Vec<ReorderedDef>,
    /// Sorted by `to`.
    pub moved: Vec<MovedDef>,
    /// Definitions whose address is the same, or that moved with their container under
    /// their own name, and that differ only by names renamed elsewhere.
    pub references_updated: Vec<UpdatedDef>,
    /// Changed language files in which no definition is in any list above.
    pub formatting_only_files: u32,
    /// Every definition of the second commit, in a file that differs, that continues one
    /// of the first, whatever list it is in: sorted by `to`, then `from`.
    pub pairs: Vec<PairedDef>,
    /// What the matcher is sure was renamed between the two ends: no guessed pair
    /// supplies a rename.
    pub renames: Renames,
}

/// A definition of the second commit and the one of the first it continues.
#[derive(Clone, PartialEq, Debug)]
pub struct PairedDef {
    /// At the first commit.
    pub from: String,
    /// At the second commit.
    pub to: String,
    /// As for [`ChangedDef::guess`].
    pub guess: Option<f64>,
    /// Its address at the second commit is in [`SemanticDiff::changed`].
    pub changed: bool,
}

/// A definition whose content changed.
#[derive(Clone, PartialEq, Debug)]
pub struct ChangedDef {
    /// At the second commit.
    pub address: String,
    /// At the first commit, when it differs.
    pub from: Option<String>,
    /// `BodyChanged` or `IdentifiersChanged`.
    pub kind: EventKind,
    /// For `IdentifiersChanged`: the old and new identifiers no rename explains.
    pub renaming: Vec<(String, String)>,
    /// The lowest score among the guesses that link the two versions (pass 3's score for
    /// the pair, whichever pass linked it), when any does.
    pub guess: Option<f64>,
}

/// A container whose continuing members are in a different order.
#[derive(Clone, PartialEq, Debug)]
pub struct ReorderedDef {
    /// At the second commit.
    pub address: String,
    /// At the first commit, when it differs.
    pub from: Option<String>,
    /// As for [`ChangedDef::guess`].
    pub guess: Option<f64>,
}

/// A definition whose references alone were updated.
#[derive(Clone, PartialEq, Debug)]
pub struct UpdatedDef {
    /// At the second commit.
    pub address: String,
    /// As for [`ChangedDef::guess`].
    pub guess: Option<f64>,
}

/// A definition whose address changed by more than its container's (it moved, or its
/// own name changed), and whose content did not change beyond names renamed elsewhere.
#[derive(Clone, PartialEq, Debug)]
pub struct MovedDef {
    /// At the first commit.
    pub from: String,
    /// At the second commit.
    pub to: String,
    /// Its text differs only by renamed names, its own rename included: the content
    /// event is `references_updated`, or there is none and the two `shape` hashes
    /// differ. False for a container that only gained or lost members. The syntax alone
    /// cannot show that a renamed name still means the same thing.
    pub references_updated: bool,
    /// As for [`ChangedDef::guess`].
    pub guess: Option<f64>,
}

/// A language file on one side of the diff.
struct Present {
    path: String,
    blob: BlobId,
    lang: &'static Language,
}

/// The language files that differ between `a` and `b`, each side in path order.
fn changed_files<R: Repository>(
    repo: &R,
    a: &CommitId,
    b: &CommitId,
    options: &Options,
) -> Result<(Vec<Present>, Vec<Present>), Error> {
    let (mut old, mut new) = (Vec::new(), Vec::new());
    for change in repo.changed_paths(Some(a), b)? {
        let Some(lang) =
            for_path(&change.path).filter(|_| !options.ignore.is_ignored(&change.path))
        else {
            continue;
        };
        let present = |blob: BlobId| Present {
            path: change.path.clone(),
            blob,
            lang,
        };
        old.extend(repo.within_limit(change.old)?.map(present));
        new.extend(repo.within_limit(change.new)?.map(present));
    }
    Ok((old, new))
}

fn over_budget(path: &str, seconds: f64) -> Error {
    Error::OverBudget {
        path: path.to_string(),
        seconds,
    }
}

/// One side, every file parsed in parallel, with each definition's lineage at the
/// side's commit.
fn side<'s, S: Store + LineageStore, R: Repository>(
    repo: &R,
    store: &S,
    commit: &CommitId,
    files: &[Present],
    sources: &'s [Vec<u8>],
    options: &Options,
) -> Result<Side<'s>, Error> {
    let seconds = options.file_budget_seconds;
    let parsed: Vec<Result<ParsedFile, Error>> = files
        .par_iter()
        .zip(sources)
        .map(|(p, source)| {
            parse_file(p.lang, source, Budget::seconds(seconds))
                .map_err(|OverBudget| over_budget(&p.path, seconds))
        })
        .collect();
    let wanted: BTreeSet<&str> = files.iter().map(|p| p.path.as_str()).collect();
    let mut lineages: BTreeMap<String, Vec<LineageId>> = BTreeMap::new();
    if !files.is_empty() {
        for t in lineages_at(repo, store, commit, options)? {
            if wanted.contains(t.def.path.as_str()) {
                lineages.entry(t.def.path).or_default().push(t.lineage);
            }
        }
    }
    let mut side = Side { files: Vec::new() };
    for (p, parsed) in files.iter().zip(parsed) {
        let parsed = parsed?;
        let lineages = lineages.remove(&p.path).unwrap_or_default();
        check_state(&p.path, &lineages, parsed.defs())?;
        side.files.push(SideFile {
            path: p.path.clone(),
            parsed,
            lineages,
        });
    }
    Ok(side)
}

/// The pairs of definitions that share a lineage, as `match_with` takes them.
#[allow(clippy::type_complexity)]
fn lineage_pairs(old: &Side, new: &Side) -> Vec<((usize, usize), (usize, usize))> {
    let mut at_old: BTreeMap<LineageId, (usize, usize)> = BTreeMap::new();
    for (f, file) in old.files.iter().enumerate() {
        for (i, l) in file.lineages.iter().enumerate() {
            at_old.insert(*l, (f, i));
        }
    }
    let mut pairs = Vec::new();
    for (f, file) in new.files.iter().enumerate() {
        for (i, l) in file.lineages.iter().enumerate() {
            if let Some(&o) = at_old.get(l) {
                pairs.push((o, (f, i)));
            }
        }
    }
    pairs
}

/// The lowest of two optional scores.
fn lowest(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, None) => x,
        (None, y) => y,
    }
}

/// The guesses that carried lineages from one end to the other: those among a
/// lineage's events at commits in the history of exactly one end.
struct Carriers<'a, S> {
    store: &'a S,
    between: BTreeSet<Oid>,
}

impl<S: LineageStore> Carriers<'_, S> {
    fn lowest_guess(&self, lineage: LineageId) -> Result<Option<f64>, Error> {
        let mut out = None;
        for e in self.store.events(lineage)? {
            if self.between.contains(&e.commit) {
                out = lowest(out, e.guess);
            }
        }
        Ok(out)
    }
}

/// What differs from `a` to `b`. Indexes the history reachable from both first.
pub fn semantic_diff<S: Store + LineageStore, R: Repository>(
    repo: &R,
    store: &mut S,
    a: &CommitId,
    b: &CommitId,
    options: &Options,
) -> Result<SemanticDiff, Error> {
    index_history(repo, store, &[a.clone(), b.clone()], options)?;
    let store = &*store;
    let (old_files, new_files) = changed_files(repo, a, b, options)?;
    let mut diff = SemanticDiff::default();
    if old_files.is_empty() && new_files.is_empty() {
        return Ok(diff);
    }
    let read = |files: &[Present]| -> Result<Vec<Vec<u8>>, Error> {
        files.iter().map(|p| repo.read_blob(&p.blob)).collect()
    };
    let (old_sources, new_sources) = (read(&old_files)?, read(&new_files)?);
    let old = side(repo, store, a, &old_files, &old_sources, options)?;
    let new = side(repo, store, b, &new_files, &new_sources, options)?;
    let given = given_pairs(repo, store, a, b, &old, &new)?;
    let seconds = options.file_budget_seconds;
    let matching = match_with(&old, &new, &given, Renames::default()).map_err(|e| match e {
        MatchError::OverBudget { path } => over_budget(&path, seconds),
    })?;

    // The paths of the files where some definition is reported.
    let mut touched: BTreeSet<&str> = BTreeSet::new();
    for o in &matching.outcomes {
        let new_path = new.files[o.file].path.as_str();
        let to = addr(&new, o.file, o.index);
        let Origin::Continues {
            old_file,
            old_index,
            guess,
        } = o.origin
        else {
            diff.added.push(to);
            touched.insert(new_path);
            continue;
        };
        if report_continuing(&mut diff, &old, &new, o, (old_file, old_index), guess, to) {
            touched.insert(new_path);
            touched.insert(old.files[old_file].path.as_str());
        }
    }
    for &(f, i) in &matching.deleted {
        diff.removed.push(addr(&old, f, i));
        touched.insert(old.files[f].path.as_str());
    }

    diff.formatting_only_files = formatting_only_files(&old_files, &new_files, &touched);
    sort_lists(&mut diff);
    diff.renames = matching.renames;
    Ok(diff)
}

/// The pairs the matcher starts from: the definitions that share a lineage.
fn given_pairs<S: LineageStore, R: Repository>(
    repo: &R,
    store: &S,
    a: &CommitId,
    b: &CommitId,
    old: &Side,
    new: &Side,
) -> Result<Vec<GivenPair>, Error> {
    let history = |c: &CommitId| -> Result<BTreeSet<Oid>, Error> {
        Ok(repo
            .walk(std::slice::from_ref(c))?
            .into_iter()
            .map(|i| i.id.0)
            .collect())
    };
    let (in_a, in_b) = (history(a)?, history(b)?);
    let carriers = Carriers {
        store,
        between: in_a.symmetric_difference(&in_b).cloned().collect(),
    };
    // Each lineage pair with the guess that carried its lineage across, if any: a
    // guessed pair supplies no rename to the matcher.
    let mut given = Vec::new();
    for (o, n) in lineage_pairs(old, new) {
        given.push(GivenPair {
            old: o,
            new: n,
            guess: carriers.lowest_guess(old.files[o.0].lineages[o.1])?,
        });
    }
    Ok(given)
}

/// The address of definition `i` of file `f` of a side.
fn addr(side: &Side, f: usize, i: usize) -> String {
    let file = &side.files[f];
    address(&file.path, &file.parsed.defs().defs[i].name)
}

/// Lists a definition that continues one of the first commit among the pairs, and in
/// the list of the diff it belongs to if any; returns whether it is in one.
fn report_continuing(
    diff: &mut SemanticDiff,
    old: &Side,
    new: &Side,
    o: &Outcome,
    (old_file, old_index): (usize, usize),
    guess: Option<f64>,
    to: String,
) -> bool {
    let from = addr(old, old_file, old_index);
    diff.pairs.push(PairedDef {
        from: from.clone(),
        to: to.clone(),
        guess,
        changed: false,
    });
    let has = |kind: EventKind| o.events.iter().any(|e| e.kind == kind);
    let event = content_event(o);
    let content = event.filter(|e| e.kind != EventKind::MembersChanged);
    // Carried: it went with its container and kept its own name, so its address
    // changed only as its container's did. A member renamed inside a container that
    // moved (or one whose ordinal changed) is listed itself.
    let carried = has(EventKind::MovedWithParent)
        && own(old, old_file, old_index) == own(new, o.file, o.index);
    let refs_only = content.is_some_and(|c| c.kind == EventKind::ReferencesUpdated);
    match content {
        Some(c) if !refs_only => {
            diff.changed.push(ChangedDef {
                address: to.clone(),
                from: (from != to).then(|| from.clone()),
                kind: c.kind,
                renaming: c.renaming.clone(),
                guess,
            });
            true
        }
        _ if has(EventKind::Reordered) => {
            diff.reordered.push(ReorderedDef {
                address: to.clone(),
                from: (from != to).then(|| from.clone()),
                guess,
            });
            true
        }
        // A definition carried by its container under its own name is not a move
        // of its own: the container is the one listed.
        _ if from != to && !carried => {
            let shape = |side: &Side, f: usize, i: usize| side.files[f].parsed.defs().defs[i].shape;
            let references_updated = match event {
                Some(e) => e.kind == EventKind::ReferencesUpdated,
                None => shape(old, old_file, old_index) != shape(new, o.file, o.index),
            };
            diff.moved.push(MovedDef {
                references_updated,
                from,
                to,
                guess,
            });
            true
        }
        Some(_) => {
            diff.references_updated
                .push(UpdatedDef { address: to, guess });
            true
        }
        None => false,
    }
}

/// The content event of an outcome; `members_changed` is not a change of content: the
/// members gained or lost are listed themselves.
fn content_event(o: &Outcome) -> Option<&EventDraft> {
    o.events.iter().find(|e| {
        matches!(
            e.kind,
            EventKind::BodyChanged
                | EventKind::IdentifiersChanged
                | EventKind::ReferencesUpdated
                | EventKind::MembersChanged
        )
    })
}

/// The own name of definition `i` of file `f` of a side.
fn own(side: &Side, f: usize, i: usize) -> String {
    let defs = &side.files[f].parsed.defs().defs;
    own_name(defs, i).to_string()
}

/// The changed language files in which no definition is reported.
fn formatting_only_files(
    old_files: &[Present],
    new_files: &[Present],
    touched: &BTreeSet<&str>,
) -> u32 {
    let files: BTreeSet<&str> = old_files
        .iter()
        .chain(new_files)
        .map(|p| p.path.as_str())
        .collect();
    files.difference(touched).count() as u32
}

/// Sorts every list of the diff, and marks the pairs whose address is in `changed`.
fn sort_lists(diff: &mut SemanticDiff) {
    diff.added.sort();
    diff.removed.sort();
    diff.changed.sort_by(|x, y| x.address.cmp(&y.address));
    diff.reordered.sort_by(|x, y| x.address.cmp(&y.address));
    diff.moved
        .sort_by(|x, y| (&x.to, &x.from).cmp(&(&y.to, &y.from)));
    diff.references_updated
        .sort_by(|x, y| x.address.cmp(&y.address));
    let changed: BTreeSet<&str> = diff.changed.iter().map(|c| c.address.as_str()).collect();
    for p in &mut diff.pairs {
        p.changed = changed.contains(p.to.as_str());
    }
    diff.pairs
        .sort_by(|x, y| (&x.to, &x.from).cmp(&(&y.to, &y.from)));
}
