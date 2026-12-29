//! `leyline changes`, `origin` and `copies`: three of the four history questions, in the
//! answer's shape (design 6.3), as text or as JSON; and how each of the four is written.

use std::collections::BTreeMap;

use serde::Serialize;
use sorcerer_leyline_history::Folder;
use sorcerer_leyline_store::{Event, EventKind, Oid};

use crate::adapters::env::{Env, GlobalOptions};
use crate::adapters::typed_revision::EnvTypedRevisions;
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::lineage::{NOT_COMMITTED, guess_suffix, is_folder, shown_oid, stamp};
use crate::cli::render::json;
use crate::cli::status_line::{lines, status_line};
use crate::domain::answer::{Answer, Remainder};
use crate::domain::clean::clean;
use crate::domain::events::{event_address, from_address};
use crate::domain::folder_keys::refuse_worktree;
use crate::domain::reports::changes::{Changes, CommitEvents};
use crate::domain::reports::origin::Origin;
use crate::domain::time::date;
use crate::usecases::changes::{self, Since, changes};
use crate::usecases::copies::{self, copies};
use crate::usecases::origin::{self, origin};

/// `leyline changes TARGET [--since REV] [--at REV]`: refuses `WORKTREE` as `since`,
/// opens the repository at the revision `at` (as typed), resolves `since`, opens the
/// store, asks the use case for each commit that changed the definition `target` names,
/// and gives them in `format`; the commits that rest on a guess are the remainder.
pub(crate) fn run_changes(
    global: &GlobalOptions,
    target: &str,
    since: Option<&str>,
    at: &str,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    if let Some(typed) = since {
        refuse_worktree(typed)?;
    }
    let commit = env.resolve(at)?;
    let since = match since {
        Some(typed) => Some(Since {
            commit: env.resolve(typed)?,
            typed: typed.to_string(),
        }),
        None => None,
    };
    let mut store = env.open_store()?;
    let request = changes::Request {
        commit,
        since,
        target: target.to_string(),
    };
    let found = changes(
        &mut env.reading(&mut store),
        &EnvTypedRevisions::new(&env),
        &request,
    )?;
    let folder = env.repo.folder();
    let items: Vec<CommitItemJson> = found
        .commits
        .iter()
        .map(|c| commit_item(folder, c))
        .collect();
    let guessed = items
        .iter()
        .filter(|i| i.guess.is_some())
        .cloned()
        .collect();
    let body = changes_lines(folder, &found);
    let answer = found.answer(folder, items, Remainder::whole(guessed));
    write(&answer, body, format)
}

/// `leyline origin TARGET [--at REV]`: opens the repository at the revision `at` (as
/// typed) and the store, asks the use case where the lineage of the definition `target`
/// names began and each move since, and gives them in `format`; the steps that rest on a
/// guess are the remainder.
pub(crate) fn run_origin(
    global: &GlobalOptions,
    target: &str,
    at: &str,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let commit = env.resolve(at)?;
    let mut store = env.open_store()?;
    let request = origin::Request {
        commit,
        target: target.to_string(),
    };
    let found = origin(&mut env.reading(&mut store), &request)?;
    let folder = env.repo.folder();
    let guessed = found
        .guessed
        .iter()
        .map(|e| step(folder, e, &found.times))
        .collect();
    let answer = found.answer(
        folder,
        origin_json(folder, &found),
        Remainder::whole(guessed),
    );
    write(&answer, origin_lines(folder, &found), format)
}

/// `leyline copies TARGET [--at REV]`: opens the repository at the revision `at` (as
/// typed) and the store, asks the use case for the copies of the definition `target`
/// names, and gives them in `format`: in text, one address a line, `-` for none.
pub(crate) fn run_copies(
    global: &GlobalOptions,
    target: &str,
    at: &str,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let commit = env.resolve(at)?;
    let mut store = env.open_store()?;
    let request = copies::Request {
        commit,
        target: target.to_string(),
    };
    let found = copies(&mut env.reading(&mut store), &request)?;
    let body = lines(&found.found);
    write(&found.answer(env.repo.folder()), body, format)
}

/// `answer` in JSON, or `body` and the status line.
pub(crate) fn write<T: Serialize, I: Serialize>(
    answer: &Answer<T, I>,
    body: String,
    format: Format,
) -> Result<String, Failure> {
    match format {
        Format::Json => Ok(json(answer)?),
        Format::Text => Ok(format!("{body}{}\n", status_line(answer))),
    }
}

/// `{date}  {12 hex}  ` of a commit; `not committed  ` for the working folder.
fn dated(folder: Option<&Folder>, seconds: i64, commit: &Oid) -> String {
    if is_folder(folder, commit) {
        return format!("{NOT_COMMITTED}  ");
    }
    let hex = commit.to_hex();
    format!("{}  {}  ", date(seconds), &hex[..12.min(hex.len())])
}

// ---- changes ----

/// What one commit did to a definition.
#[derive(Serialize, Clone)]
struct CommitItemJson {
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

fn commit_item(folder: Option<&Folder>, c: &CommitEvents) -> CommitItemJson {
    CommitItemJson {
        commit: shown_oid(folder, &c.commit),
        time: stamp(folder, &c.commit, c.seconds),
        kinds: c.kinds(),
        address: c.address(),
        from: c.from(),
        guess: c.guess(),
    }
}

/// One line for each commit: its date and commit, the kinds of its events, and the
/// lowest guess among them; `-` for none.
fn changes_lines(folder: Option<&Folder>, changes: &Changes) -> String {
    let mut body = String::new();
    for c in &changes.commits {
        body.push_str(&format!(
            "{}{}{}\n",
            dated(folder, c.seconds, &c.commit),
            c.kinds().join(", "),
            guess_suffix(c.guess())
        ));
    }
    if changes.commits.is_empty() {
        body.push_str("-\n");
    }
    body
}

// ---- origin ----

/// A step of a lineage: one event.
#[derive(Serialize, Clone)]
struct StepJson {
    commit: String,
    time: Option<String>,
    kind: &'static str,
    address: String,
    from: Option<String>,
    guess: Option<f64>,
}

fn step(folder: Option<&Folder>, e: &Event, times: &BTreeMap<Oid, i64>) -> StepJson {
    StepJson {
        commit: shown_oid(folder, &e.commit),
        time: stamp(folder, &e.commit, times[&e.commit]),
        kind: e.kind.as_str(),
        address: event_address(e),
        from: from_address(e),
        guess: e.guess,
    }
}

/// What `origin` answers: the first event of a definition's lineage, and each move since.
#[derive(Serialize)]
struct OriginJson {
    address: String,
    commit: String,
    time: Option<String>,
    kind: &'static str,
    /// For a copy, where the definition it was copied from was then.
    copied_from: Option<String>,
    /// Each `renamed`, `moved` and `moved_with_parent` event after the first.
    moves: Vec<StepJson>,
}

/// The first event and each move since, as the answer's JSON holds them.
fn origin_json(folder: Option<&Folder>, origin: &Origin) -> OriginJson {
    let first = &origin.first;
    OriginJson {
        address: event_address(first),
        commit: shown_oid(folder, &first.commit),
        time: stamp(folder, &first.commit, origin.times[&first.commit]),
        kind: first.kind.as_str(),
        copied_from: origin.copied_from.clone(),
        moves: origin
            .moves
            .iter()
            .map(|e| step(folder, e, &origin.times))
            .collect(),
    }
}

/// The line of the first event (where, and for a copy from where), then one line for
/// each move: what it did, where to, and where from.
fn origin_lines(folder: Option<&Folder>, origin: &Origin) -> String {
    let first = &origin.first;
    let mut head = format!(
        "{}{} at {}",
        dated(folder, origin.times[&first.commit], &first.commit),
        match first.kind {
            EventKind::Created => "created",
            kind => kind.as_str(),
        },
        event_address(first)
    );
    if let Some(source) = &origin.copied_from {
        head.push_str(&format!(", copied from {source}"));
    }
    head.push_str(&guess_suffix(first.guess));
    let mut body = format!("{}\n", clean(&head));
    for e in &origin.moves {
        body.push_str(&format!(
            "{}\n",
            clean(&step_line(folder, e, origin.times[&e.commit]))
        ));
    }
    body
}

/// One line of text for a move: what it did, where to, and where from.
fn step_line(folder: Option<&Folder>, e: &Event, seconds: i64) -> String {
    let mut line = format!(
        "{}{} to {}",
        dated(folder, seconds, &e.commit),
        e.kind.as_str(),
        event_address(e)
    );
    if let Some(from) = from_address(e) {
        line.push_str(&format!(" (was {from})"));
    }
    line.push_str(&guess_suffix(e.guess));
    line
}
