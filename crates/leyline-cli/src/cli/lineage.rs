//! `leyline lineage`: the events of the definition a target names at a revision, as lines
//! of text or as JSON; and the words of a lineage's events that the history questions
//! share with it.

use sorcerer_leyline_history::{CommitId, Folder};
use sorcerer_leyline_store::{Event, EventKind, Oid};

use crate::adapters::env::{Env, GlobalOptions};
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::{EventJson, LineageJson, json};
use crate::domain::clean::clean;
use crate::domain::events::{Listed, event_address, from_address};
use crate::domain::reports::lineage::{Lineage, Names};
use crate::domain::shown::{folder_keys, shown};
use crate::domain::time::{date, timestamp};
use crate::error::Error;
use crate::usecases::lineage::{Request, Wanted, lineage};

/// Opens the repository at the revision `at` (as typed) and the store, asks the use case
/// for the lineage of the definition `target` names, and gives it in `format`: the text
/// lists the events as `listed` says, with the names of each rename and move, which only
/// the text asks for.
pub(crate) fn run(
    global: &GlobalOptions,
    target: &str,
    at: &str,
    listed: Listed,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let commit = env.resolve(at)?;
    let mut store = env.open_store()?;
    let request = Request {
        commit,
        target: target.to_string(),
        names: match format {
            Format::Text => Wanted::OfEventsListed(listed),
            Format::Json => Wanted::NoNames,
        },
    };
    let lineage = lineage(&mut env.reading(&mut store), &request)?;
    let folder = env.repo.folder();
    match format {
        Format::Text => Ok(text(folder, &lineage, listed)),
        Format::Json => Ok(json_answer(folder, &lineage)?),
    }
}

// ---- the words of an event, shared with the history questions ----

/// What stands where a commit and its date would, for the step of the working folder.
pub(crate) const NOT_COMMITTED: &str = "not committed";

/// Whether `commit` is the id of `folder`, the working folder attached, if any.
pub(crate) fn is_folder(folder: Option<&Folder>, commit: &Oid) -> bool {
    folder.is_some_and(|f| &f.id.0 == commit)
}

/// A commit of the store's as an answer names it: `WORKTREE` for the folder's id, else
/// the full id.
pub(crate) fn shown_oid(folder: Option<&Folder>, commit: &Oid) -> String {
    shown(folder, &CommitId(commit.clone()))
}

/// `YYYY-MM-DDTHH:MM:SSZ` of a commit's time; none for the working folder, which is not
/// committed.
pub(crate) fn stamp(folder: Option<&Folder>, commit: &Oid, seconds: i64) -> Option<String> {
    (!is_folder(folder, commit)).then(|| timestamp(seconds))
}

/// `  (guess 0.74)` for a guess, else nothing.
pub(crate) fn guess_suffix(guess: Option<f64>) -> String {
    guess.map_or(String::new(), |score| format!("  (guess {score:.2})"))
}

// ---- the answer's text ----

/// `lineage {short id}  {address}`, then one line for each event listed: its date and
/// short commit (`not committed` for the working folder) and what happened.
fn text(folder: Option<&Folder>, lineage: &Lineage, listed: Listed) -> String {
    let mut out = format!(
        "lineage {}  {}\n",
        lineage.id.short(),
        clean(&lineage.address)
    );
    let no_names = Names::default();
    for (i, (e, copied)) in lineage.events.iter().zip(&lineage.copies).enumerate() {
        if !listed.lists(e) {
            continue;
        }
        let names = lineage
            .names
            .as_ref()
            .and_then(|n| n.get(i))
            .unwrap_or(&no_names);
        let when = if is_folder(folder, &e.commit) {
            NOT_COMMITTED.to_string()
        } else {
            format!("{}  {}", date(lineage.times[&e.commit]), e.commit.short())
        };
        out.push_str(&format!(
            "{when}  {}\n",
            clean(&describe(e, copied.as_deref(), names))
        ));
    }
    out
}

/// What happened, as one line of text.
fn describe(e: &Event, copied: Option<&str>, names: &Names) -> String {
    let mut text = match e.kind {
        EventKind::Created => match copied {
            Some(from) => format!("created as {}, copied from {from}", event_address(e)),
            None => format!("created as {}", event_address(e)),
        },
        EventKind::BodyChanged => "body changed".to_string(),
        EventKind::IdentifiersChanged => {
            let pairs: Vec<String> = e
                .renaming
                .iter()
                .map(|(old, new)| format!("{old} -> {new}"))
                .collect();
            format!("identifiers changed: {}", pairs.join(", "))
        }
        EventKind::ReferencesUpdated => "references updated".to_string(),
        EventKind::MembersChanged => "members changed".to_string(),
        EventKind::Renamed => {
            // The own names; the whole names where the engine cannot tell them.
            let old = match (&names.old, &e.from) {
                (Some((own, _)), _) => own.as_str(),
                (None, Some((_, name))) => name.as_str(),
                (None, None) => "",
            };
            let new = names.new.as_ref().map_or(e.name.as_str(), |(own, _)| own);
            format!("renamed {old} -> {new}")
        }
        EventKind::Moved => match (&e.from, &names.old, &names.new) {
            // Only the file changed: its path is enough. A change of container (another
            // class, or none) needs the whole address.
            (Some((path, _)), Some((_, was_in)), Some((_, is_in)))
                if *path != e.path && was_in == is_in =>
            {
                format!("moved to {}", e.path)
            }
            _ => format!("moved to {}", event_address(e)),
        },
        EventKind::MovedWithParent => {
            format!("moved with its container to {}", event_address(e))
        }
        EventKind::Reordered => "members reordered".to_string(),
        // The definition exists at REV, so a deletion in its list was made on a branch
        // that a merge did not follow.
        EventKind::Deleted => "deleted on a branch; a merge kept it".to_string(),
    };
    text.push_str(&guess_suffix(e.guess));
    text
}

// ---- the answer's JSON ----

/// The lineage's id, the definition's address, the commit asked about, every event, and
/// the keys of the working folder at `WORKTREE`.
fn json_answer(folder: Option<&Folder>, lineage: &Lineage) -> Result<String, Error> {
    let events = lineage
        .events
        .iter()
        .map(|e| EventJson {
            commit: shown_oid(folder, &e.commit),
            time: stamp(folder, &e.commit, lineage.times[&e.commit]),
            kind: e.kind.as_str().to_string(),
            address: event_address(e),
            from: from_address(e),
            renaming: e
                .renaming
                .iter()
                .map(|(a, b)| [a.clone(), b.clone()])
                .collect(),
            copied_from: e.copied_from.map(|l| l.to_hex()),
            guess: e.guess,
        })
        .collect();
    json(&LineageJson {
        lineage: lineage.id.to_hex(),
        address: lineage.address.clone(),
        commit: shown(folder, &lineage.commit),
        events,
        folder: folder_keys(folder),
    })
}
