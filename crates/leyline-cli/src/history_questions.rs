//! `leyline changed`, `changes`, `origin` and `copies`: the four history questions, in
//! the answer's shape (design 6.3), from what `diff`, `lineage` and `defs` compute. None
//! of them asks for the dependency half.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use sorcerer_leyline_history::{
    CommitId, DefAt, LanguageFiles, SemanticDiff, defs_at, events_at, language_files, semantic_diff,
};
use sorcerer_leyline_lang::{address, for_path};
use sorcerer_leyline_store::{Event, EventKind, LineageId, Oid, SqliteStore};

use crate::adapters::env::Env;
use crate::adapters::typed_path::repo_path;
use crate::cli::failure::Failure;
use crate::cli::lineage::{NOT_COMMITTED, guess_suffix, stamp};
use crate::cli::render::{clean, json};
use crate::cli::status_line::{lines, status_line};
use crate::domain::answer::{Answer, Elsewhere, Item, NOT_COVERED, Remainder};
use crate::domain::events::{event_address, from_address};
use crate::domain::folder_keys::FolderKeys;
use crate::domain::paths::within;
use crate::domain::time::date;
use crate::usecases::index_history::index_revs;
use crate::usecases::lineage::{copy_source, times, tracked};

/// The notes of `changed`.
const CHANGED_NOTES: [&str; 4] = [
    "added, removed, body_changed and identifiers_changed are changes to the definition's \
     code; references_updated differs only by names renamed between the two revisions; moved \
     changed nothing but its address; reordered has its members in another order",
    "a module is listed when code at its top level, outside every definition, changed",
    "a class or a module that only gained or lost members is not listed: its members are",
    "formatting, comments and docstrings alone are not changes",
];

/// The notes of `changes`.
const CHANGES_NOTES: [&str; 2] = [
    "created, body_changed and identifiers_changed are changes to the definition's code; \
     references_updated differs only by names renamed in that commit; the other kinds change \
     its address, its members or their order",
    "a commit that only formats, comments or documents is not listed",
];

/// The note of `origin`, and of `changes` on a shallow history (with `--since`, when a
/// listed commit holds a `created` event).
const SHALLOW_NOTE: &str =
    "the history is shallow: the definition may be older than its first event";

/// The note of `copies`.
const COPIES_NOTE: &str =
    "the same apart from formatting, comments, docstrings and the definition's own name";

/// The answer of a history question, with nothing elsewhere, implied or not covered.
#[allow(clippy::too_many_arguments)]
fn answer<T, I>(
    env: &Env,
    question: &'static str,
    target: String,
    at: &CommitId,
    answer: T,
    remainder: Remainder<I>,
    within: Option<String>,
    files_not_read: u32,
    shallow: bool,
    notes: Vec<String>,
) -> Answer<T, I> {
    let folder = env.folder_keys();
    Answer {
        question,
        target,
        at: env.shown(at),
        answer,
        complete: remainder.count == 0
            && files_not_read == 0
            && !shallow
            && folder.as_ref().is_none_or(FolderKeys::whole),
        remainder,
        elsewhere: Elsewhere::none(),
        implied: Vec::new(),
        within,
        files_not_read,
        files_not_covered: Vec::new(),
        not_covered: NOT_COVERED,
        notes,
        target_not_covered: false,
        shallow,
        folder,
        edited: None,
        inputs_changed: None,
    }
}

/// `answer` in JSON, or `body` and the status line.
fn write<T: Serialize, I: Serialize>(
    answer: &Answer<T, I>,
    body: String,
    as_json: bool,
) -> Result<String, Failure> {
    if as_json {
        return Ok(json(answer)?);
    }
    Ok(format!("{body}{}\n", status_line(answer)))
}

fn notes(notes: &[&str]) -> Vec<String> {
    notes.iter().map(|n| n.to_string()).collect()
}

// ---- changed ----

/// A definition `diff` lists, and how it changed.
#[derive(Serialize)]
pub(crate) struct ChangedItem {
    /// At the second revision; at the first for a removal.
    pub(crate) address: String,
    /// At the first revision, when it differs.
    pub(crate) from: Option<String>,
    pub(crate) kind: String,
    pub(crate) change: &'static str,
    pub(crate) guess: Option<f64>,
}

/// Each definition of a revision by its address: its path and its kind.
fn by_address(defs: &[DefAt]) -> BTreeMap<String, (&str, &str)> {
    defs.iter()
        .map(|d| {
            let entry = (d.path.as_str(), d.def.kind.as_str());
            (address(&d.path, &d.def.name), entry)
        })
        .collect()
}

/// The path and the kind of the definition at `address`, an address of the diff: from
/// `here`, else from `other`. One in neither is an internal fault, never an item with no
/// kind nor an item dropped.
fn def_at<'m>(
    address: &str,
    here: &BTreeMap<String, (&'m str, &'m str)>,
    other: &BTreeMap<String, (&'m str, &'m str)>,
) -> Result<(&'m str, &'m str), Failure> {
    here.get(address)
        .or_else(|| other.get(address))
        .copied()
        .ok_or_else(|| {
            Failure::error(format!(
                "the diff names {address}, which is no definition of either revision"
            ))
        })
}

/// One item for each definition in a list of `d`, its kind from `first` (for a removal)
/// or `second`, in the order of the lists.
fn changed_items(
    d: &SemanticDiff,
    first: &BTreeMap<String, (&str, &str)>,
    second: &BTreeMap<String, (&str, &str)>,
) -> Result<Vec<ChangedItem>, Failure> {
    let kind = |address: &str| Ok::<_, Failure>(def_at(address, second, first)?.1.to_string());
    let item = |address: String, from: Option<String>, change, guess| {
        Ok::<_, Failure>(ChangedItem {
            kind: kind(&address)?,
            address,
            from,
            change,
            guess,
        })
    };
    // Where each definition of the second revision was, when that differs.
    let was: BTreeMap<&str, &str> = d
        .pairs
        .iter()
        .filter(|p| p.from != p.to)
        .map(|p| (p.to.as_str(), p.from.as_str()))
        .collect();
    let mut items = Vec::new();
    for address in &d.added {
        items.push(item(address.clone(), None, "added", None)?);
    }
    for address in &d.removed {
        items.push(ChangedItem {
            kind: def_at(address, first, second)?.1.to_string(),
            address: address.clone(),
            from: None,
            change: "removed",
            guess: None,
        });
    }
    for c in &d.changed {
        items.push(item(
            c.address.clone(),
            c.from.clone(),
            c.kind.as_str(),
            c.guess,
        )?);
    }
    for r in &d.reordered {
        items.push(item(
            r.address.clone(),
            r.from.clone(),
            "reordered",
            r.guess,
        )?);
    }
    for m in &d.moved {
        let change = if m.references_updated {
            "references_updated"
        } else {
            "moved"
        };
        items.push(item(m.to.clone(), Some(m.from.clone()), change, m.guess)?);
    }
    for u in &d.references_updated {
        let from = was.get(u.address.as_str()).map(|f| f.to_string());
        items.push(item(
            u.address.clone(),
            from,
            "references_updated",
            u.guess,
        )?);
    }
    Ok(items)
}

/// What `changed A B [PATH]` found, before it is written.
pub(crate) struct Changed {
    pub(crate) from: CommitId,
    pub(crate) to: CommitId,
    /// Open, with both revisions indexed.
    pub(crate) store: SqliteStore,
    pub(crate) diff: SemanticDiff,
    pub(crate) defs_a: Vec<DefAt>,
    pub(crate) defs_b: Vec<DefAt>,
    /// The language files read at either revision, under the path: each path once.
    pub(crate) files: u32,
    /// The answer `changed --json` writes.
    pub(crate) answer: Answer<Vec<ChangedItem>, Item>,
    /// The lines `changed` writes in text, before the status line.
    pub(crate) body: String,
}

/// What `changed A B [PATH]` finds: the answer and its lines, with what they were made
/// from.
// The city command uses it; `changed` calls it too.
pub(crate) fn changed_between(
    env: &mut Env,
    a: &str,
    b: &str,
    path: Option<&str>,
) -> Result<Changed, Failure> {
    let (under, from, to) = revisions_under(env, a, b, path)?;
    let env = &*env;
    let mut store = env.open_store()?;
    index_revs(&mut env.reading(&mut store), &[from.clone(), to.clone()])?;
    let inside = |file: &str| under.as_deref().is_none_or(|u| within(file, u));
    let (files_a, files_b) = (
        language_files(&env.repo, &from, &env.options)?,
        language_files(&env.repo, &to, &env.options)?,
    );
    if let (Some(path), Some(_)) = (path, &under) {
        refuse_a_path_that_reads_nothing(a, b, path, &inside, &files_a, &files_b)?;
    }
    let unread: BTreeSet<&String> = files_a
        .unread
        .iter()
        .chain(&files_b.unread)
        .filter(|p| inside(p))
        .collect();
    let files = files_a
        .files
        .iter()
        .chain(&files_b.files)
        .map(|(f, _)| f.path.as_str())
        .filter(|p| inside(p))
        .collect::<BTreeSet<_>>()
        .len() as u32;
    let d = semantic_diff(&env.repo, &mut store, &from, &to, &env.options)?;
    let (defs_a, defs_b) = (
        defs_at(&env.repo, &store, &from, &env.options)?,
        defs_at(&env.repo, &store, &to, &env.options)?,
    );
    let (first, second) = (by_address(&defs_a), by_address(&defs_b));
    let items = items_under_the_path(&d, &first, &second, &inside)?;

    // The path from the root, never as typed.
    let target = match &under {
        Some(under) => format!("{under} {a}..{b}"),
        None => format!("{a}..{b}"),
    };
    let body = changed_lines(&items);
    let answer = answer::<_, Item>(
        env,
        "changed",
        target,
        &to,
        items,
        Remainder::whole(Vec::new()),
        under,
        unread.len() as u32,
        false,
        notes(&CHANGED_NOTES),
    );
    drop((first, second));
    Ok(Changed {
        from,
        to,
        store,
        diff: d,
        defs_a,
        defs_b,
        files,
        answer,
        body,
    })
}

/// Refuses a revision that is the working folder, and finds the path under which to look
/// (the root is as no path) and the two commits.
fn revisions_under(
    env: &mut Env,
    a: &str,
    b: &str,
    path: Option<&str>,
) -> Result<(Option<String>, CommitId, CommitId), Failure> {
    Env::refuse_worktree(a)?;
    // The root is as no path.
    let under = path
        .map(|p| repo_path(env, p))
        .transpose()?
        .filter(|u| !u.is_empty());
    let from = env.resolve(a)?;
    let to = env.resolve(b)?;
    Ok((under, from, to))
}

/// Fails (status 2) when no file read at either revision is inside the path.
fn refuse_a_path_that_reads_nothing(
    a: &str,
    b: &str,
    path: &str,
    inside: &impl Fn(&str) -> bool,
    files_a: &LanguageFiles,
    files_b: &LanguageFiles,
) -> Result<(), Failure> {
    if !files_a
        .files
        .iter()
        .chain(&files_b.files)
        .any(|(f, _)| inside(&f.path))
    {
        return Err(Failure {
            code: 2,
            message: format!(
                "leyline: no file read at {} or {} matches {}",
                clean(a),
                clean(b),
                clean(path)
            ),
        });
    }
    Ok(())
}

/// The diff's items whose address, at either revision, is inside the path, sorted by
/// address.
fn items_under_the_path(
    d: &SemanticDiff,
    first: &BTreeMap<String, (&str, &str)>,
    second: &BTreeMap<String, (&str, &str)>,
    inside: &impl Fn(&str) -> bool,
) -> Result<Vec<ChangedItem>, Failure> {
    // A definition is under the path when its address at either revision is.
    let mut items: Vec<ChangedItem> = Vec::new();
    for i in changed_items(d, first, second)? {
        let (here, _) = match i.change {
            "removed" => def_at(&i.address, first, second)?,
            _ => def_at(&i.address, second, first)?,
        };
        let was = match &i.from {
            Some(from) => Some(def_at(from, first, second)?.0),
            None => None,
        };
        if inside(here) || was.is_some_and(inside) {
            items.push(i);
        }
    }
    // Stable: two items of one address stay in the order of the lists.
    items.sort_by(|x, y| x.address.cmp(&y.address));
    Ok(items)
}

/// The text lines of `changed`, one for each item, or `-` for none.
fn changed_lines(items: &[ChangedItem]) -> String {
    let mut body = String::new();
    for i in items {
        let mut line = format!("{}  {}", i.change, i.address);
        if i.kind == "module" {
            line.push_str(" (module)");
        }
        if let Some(from) = &i.from {
            line.push_str(&format!(" (was {from})"));
        }
        line.push_str(&guess_suffix(i.guess));
        body.push_str(&format!("{}\n", clean(&line)));
    }
    if items.is_empty() {
        body.push_str("-\n");
    }
    body
}

/// `leyline changed A B [PATH]`.
pub fn changed(
    env: &mut Env,
    a: &str,
    b: &str,
    path: Option<&str>,
    as_json: bool,
) -> Result<String, Failure> {
    let found = changed_between(env, a, b, path)?;
    write(&found.answer, found.body, as_json)
}

// ---- changes and origin ----

/// A step of a lineage: one event.
#[derive(Serialize, Clone)]
struct Step {
    commit: String,
    time: Option<String>,
    kind: &'static str,
    address: String,
    from: Option<String>,
    guess: Option<f64>,
}

fn step(env: &Env, e: &Event, times: &BTreeMap<Oid, i64>) -> Step {
    Step {
        commit: env.shown_oid(&e.commit),
        time: stamp(env.repo.folder(), &e.commit, times[&e.commit]),
        kind: e.kind.as_str(),
        address: event_address(e),
        from: from_address(e),
        guess: e.guess,
    }
}

/// The lineage of the definition a target names at a revision.
struct Lineage {
    /// The revision.
    commit: CommitId,
    /// The definition's address there.
    here: String,
    id: LineageId,
    /// Its events at the revision, in `events_at`'s order.
    events: Vec<Event>,
    /// The author time of each of their commits.
    times: BTreeMap<Oid, i64>,
    store: SqliteStore,
    /// The history reachable from the revisions indexed is shallow.
    shallow: bool,
}

/// The [`Lineage`] of the definition `target` names at `at`, resolved as `lineage`
/// resolves it, once the history reachable from `at` and each of `also` is indexed.
fn lineage_of(env: &mut Env, target: &str, at: &str, also: &[&str]) -> Result<Lineage, Failure> {
    let commit = env.resolve(at)?;
    let mut tips = vec![commit.clone()];
    for rev in also {
        tips.push(env.resolve(rev)?);
    }
    let env = &*env;
    let mut store = env.open_store()?;
    let summary = index_revs(&mut env.reading(&mut store), &tips)?;
    let (defs, lineages, i) = tracked(&env.reading(&mut store), &commit, target)?;
    let events = events_at(&env.repo, &store, lineages[i], &commit)?;
    let times = times(&store, &events)?;
    Ok(Lineage {
        here: address(&defs[i].path, &defs[i].def.name),
        id: lineages[i],
        commit,
        events,
        times,
        store,
        shallow: summary.shallow,
    })
}

/// The commits of `events`, each with its events, in the order of the events.
fn by_commit(events: &[Event]) -> Vec<(&Oid, Vec<&Event>)> {
    let mut order: Vec<(&Oid, Vec<&Event>)> = Vec::new();
    for e in events {
        match order.iter_mut().find(|(c, _)| **c == e.commit) {
            Some((_, of)) => of.push(e),
            None => order.push((&e.commit, vec![e])),
        }
    }
    order
}

/// What one commit did to a definition.
#[derive(Serialize, Clone)]
struct CommitItem {
    commit: String,
    time: Option<String>,
    /// The kinds of its events, in the order recorded.
    kinds: Vec<&'static str>,
    /// Where the definition is after the commit.
    address: String,
    /// Where it was before, when the commit renamed or moved it.
    from: Option<String>,
    /// The lowest score among its events that rest on a guess.
    guess: Option<f64>,
}

/// `{date}  {12 hex}  ` of a commit; `not committed  ` for the working folder.
fn dated(env: &Env, seconds: i64, commit: &Oid) -> String {
    if env.is_folder(commit) {
        return format!("{NOT_COMMITTED}  ");
    }
    let hex = commit.to_hex();
    format!("{}  {}  ", date(seconds), &hex[..12.min(hex.len())])
}

/// `leyline changes TARGET [--since REV] [--at REV]`.
pub fn changes(
    env: &mut Env,
    target: &str,
    since: Option<&str>,
    at: &str,
    as_json: bool,
) -> Result<String, Failure> {
    if let Some(rev) = since {
        Env::refuse_worktree(rev)?;
    }
    let also: Vec<&str> = since.into_iter().collect();
    let l = lineage_of(env, target, at, &also)?;
    let env = &*env;
    // The commits with an event of the lineage at `--since`, left out.
    let before: BTreeSet<Oid> = match since {
        Some(rev) => {
            let since = env.repo.resolve(rev)?;
            events_at(&env.repo, &l.store, l.id, &since)?
                .into_iter()
                .map(|e| e.commit)
                .collect()
        }
        None => BTreeSet::new(),
    };
    let mut body = String::new();
    let mut items: Vec<CommitItem> = Vec::new();
    for (c, of) in by_commit(&l.events) {
        if before.contains(c) {
            continue;
        }
        let item = CommitItem {
            commit: env.shown_oid(c),
            time: stamp(env.repo.folder(), c, l.times[c]),
            kinds: of.iter().map(|e| e.kind.as_str()).collect(),
            address: of.last().map(|e| event_address(e)).unwrap_or_default(),
            from: of.iter().find_map(|e| from_address(e)),
            guess: of.iter().filter_map(|e| e.guess).reduce(f64::min),
        };
        body.push_str(&format!(
            "{}{}{}\n",
            dated(env, l.times[c], c),
            item.kinds.join(", "),
            guess_suffix(item.guess)
        ));
        items.push(item);
    }
    if items.is_empty() {
        body.push_str("-\n");
    }
    let guessed: Vec<CommitItem> = items
        .iter()
        .filter(|i| i.guess.is_some())
        .cloned()
        .collect();
    // On a shallow history the first event may not be the first: without `--since`, or
    // when a listed commit creates the definition, the answer depends on it.
    let creates = items.iter().any(|i| i.kinds.contains(&"created"));
    let shallow = l.shallow && (since.is_none() || creates);
    let mut notes = notes(&CHANGES_NOTES);
    if shallow {
        notes.push(SHALLOW_NOTE.to_string());
    }
    let answer = answer(
        env,
        "changes",
        l.here,
        &l.commit,
        items,
        Remainder::whole(guessed),
        None,
        0,
        shallow,
        notes,
    );
    write(&answer, body, as_json)
}

/// What `origin` answers: the first event of a definition's lineage, and each move since.
#[derive(Serialize)]
struct Origin {
    address: String,
    commit: String,
    time: Option<String>,
    kind: &'static str,
    /// For a copy, where the definition it was copied from was then.
    copied_from: Option<String>,
    /// Each `renamed`, `moved` and `moved_with_parent` event after the first.
    moves: Vec<Step>,
}

/// One line of text for `s`: what it did, where to, and where from.
fn step_line(env: &Env, s: &Step, commit: &Oid, seconds: i64) -> String {
    let mut line = format!("{}{} to {}", dated(env, seconds, commit), s.kind, s.address);
    if let Some(from) = &s.from {
        line.push_str(&format!(" (was {from})"));
    }
    line.push_str(&guess_suffix(s.guess));
    line
}

/// `leyline origin TARGET [--at REV]`.
pub fn origin(env: &mut Env, target: &str, at: &str, as_json: bool) -> Result<String, Failure> {
    let mut l = lineage_of(env, target, at, &[])?;
    let env = &*env;
    let Some((first, rest)) = l.events.split_first() else {
        return Err(Failure::error(format!(
            "no event is recorded for {}",
            l.here
        )));
    };
    let copied_from = match first.copied_from {
        Some(source) => copy_source(&env.reading(&mut l.store), first, source)?,
        None => None,
    };
    let moved = |e: &&Event| {
        matches!(
            e.kind,
            EventKind::Renamed | EventKind::Moved | EventKind::MovedWithParent
        )
    };
    let moves: Vec<(&Event, Step)> = rest
        .iter()
        .filter(moved)
        .map(|e| (e, step(env, e, &l.times)))
        .collect();
    let guessed: Vec<Step> = l
        .events
        .iter()
        .filter(|e| e.guess.is_some())
        .map(|e| step(env, e, &l.times))
        .collect();

    let mut head = format!(
        "{}{} at {}",
        dated(env, l.times[&first.commit], &first.commit),
        match first.kind {
            EventKind::Created => "created",
            kind => kind.as_str(),
        },
        event_address(first)
    );
    if let Some(source) = &copied_from {
        head.push_str(&format!(", copied from {source}"));
    }
    head.push_str(&guess_suffix(first.guess));
    let mut body = format!("{}\n", clean(&head));
    for (e, s) in &moves {
        body.push_str(&format!(
            "{}\n",
            clean(&step_line(env, s, &e.commit, l.times[&e.commit]))
        ));
    }
    let mut notes = Vec::new();
    if l.shallow {
        notes.push(SHALLOW_NOTE.to_string());
    }
    let origin = Origin {
        address: event_address(first),
        commit: env.shown_oid(&first.commit),
        time: stamp(env.repo.folder(), &first.commit, l.times[&first.commit]),
        kind: first.kind.as_str(),
        copied_from,
        moves: moves.into_iter().map(|(_, s)| s).collect(),
    };
    let answer = answer(
        env,
        "origin",
        l.here,
        &l.commit,
        origin,
        Remainder::whole(guessed),
        None,
        0,
        l.shallow,
        notes,
    );
    write(&answer, body, as_json)
}

// ---- copies ----

/// `leyline copies TARGET [--at REV]`.
pub fn copies(env: &mut Env, target: &str, at: &str, as_json: bool) -> Result<String, Failure> {
    let commit = env.resolve(at)?;
    let env = &*env;
    let mut store = env.open_store()?;
    index_revs(&mut env.reading(&mut store), std::slice::from_ref(&commit))?;
    let (defs, _, i) = tracked(&env.reading(&mut store), &commit, target)?;
    let shape = defs[i].def.shape;
    let mut found: Vec<String> = defs
        .iter()
        .enumerate()
        .filter(|(j, d)| *j != i && d.def.shape == shape)
        .map(|(_, d)| address(&d.path, &d.def.name))
        .collect();
    found.sort();
    // A copy is in the target's language: the unread files of another do not count.
    let language = defs[i].language.as_str();
    let unread = language_files(&env.repo, &commit, &env.options)?
        .unread
        .iter()
        .filter(|path| for_path(path).is_some_and(|l| l.name == language))
        .count() as u32;
    let body = lines(&found);
    let answer = answer::<_, Item>(
        env,
        "copies",
        address(&defs[i].path, &defs[i].def.name),
        &commit,
        found,
        Remainder::whole(Vec::new()),
        None,
        unread,
        false,
        notes(&[COPIES_NOTE]),
    );
    write(&answer, body, as_json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_of_the_diff_in_neither_revision_is_a_failure() {
        let first: BTreeMap<String, (&str, &str)> =
            [("a.x:f".to_string(), ("a.x", "function"))].into();
        let second: BTreeMap<String, (&str, &str)> =
            [("b.x:C".to_string(), ("b.x", "class"))].into();
        assert_eq!(
            def_at("a.x:f", &first, &second).ok(),
            Some(("a.x", "function"))
        );
        // The other revision when not in the one named first.
        assert_eq!(
            def_at("b.x:C", &first, &second).ok(),
            Some(("b.x", "class"))
        );
        let Err(failure) = def_at("a.x:gone", &first, &second) else {
            panic!("a failure")
        };
        assert_eq!(failure.code, 1);
        assert_eq!(
            failure.message,
            "leyline: the diff names a.x:gone, which is no definition of either revision"
        );
        assert!(!failure.message.contains('\n'));
    }
}
