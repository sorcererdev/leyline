//! `leyline lineage`.

use std::collections::BTreeMap;

use sorcerer_leyline_history::{CommitId, DefAt, Error, events_at, lineages_at, names_at};
use sorcerer_leyline_lang::address;
use sorcerer_leyline_store::{Event, EventKind, LineageId, LineageStore, Oid, SqliteStore};

use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::cli::render::{EventJson, LineageJson, clean, json};
use crate::domain::target::pick;
use crate::usecases::index_history::index_revs;

/// `(year, month, day)` of the day `days` after 1970-01-01 (proleptic Gregorian).
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// `YYYY-MM-DD` of a time in seconds since the epoch, in UTC.
pub fn date(seconds: i64) -> String {
    let (y, m, d) = civil(seconds.div_euclid(86_400));
    format!("{y:04}-{m:02}-{d:02}")
}

/// `YYYY-MM-DDTHH:MM:SSZ`.
pub fn timestamp(seconds: i64) -> String {
    let in_day = seconds.rem_euclid(86_400);
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        date(seconds),
        in_day / 3600,
        in_day % 3600 / 60,
        in_day % 60
    )
}

/// What stands where a commit and its date would, for the step of the working folder.
pub const NOT_COMMITTED: &str = "not committed";

/// `YYYY-MM-DDTHH:MM:SSZ` of a commit's time; none for the working folder, which is not
/// committed.
pub fn stamp(env: &Env, commit: &Oid, seconds: i64) -> Option<String> {
    (!env.is_folder(commit)).then(|| timestamp(seconds))
}

/// The definition's address after the event (before it, for a deletion).
pub fn event_address(e: &Event) -> String {
    address(&e.path, &e.name)
}

/// Its address before the event, for an event that changed it.
pub fn from_address(e: &Event) -> Option<String> {
    e.from.as_ref().map(|(path, name)| address(path, name))
}

/// A definition's own name and its container's name before and after an event that
/// changed its address, as the engine has them: names are never split here (an
/// operator's name can hold a `.`). `None` on a side the engine cannot answer for.
#[derive(Default)]
struct Names {
    old: Option<(String, String)>,
    new: Option<(String, String)>,
}

/// The [`Names`] of a `renamed` or `moved` event: after it, in the event's commit;
/// before it, in that commit's first parent, which the event's `from` is about.
fn names(env: &Env, store: &SqliteStore, e: &Event) -> Result<Names, Failure> {
    if !matches!(e.kind, EventKind::Renamed | EventKind::Moved) {
        return Ok(Names::default());
    }
    let commit = CommitId(e.commit.clone());
    let new = names_at(&env.repo, store, &commit, &e.path, &e.name)?;
    let first = store
        .commit_parents(&e.commit)?
        .and_then(|(parents, _)| parents.into_iter().next());
    let old = match (&e.from, first) {
        (Some((path, name)), Some(parent)) => {
            names_at(&env.repo, store, &CommitId(parent), path, name)?
        }
        _ => None,
    };
    Ok(Names { old, new })
}

/// Where `source` lived when `e` copied it: its address after its last event before the
/// commit of `e`, among that commit and its ancestors. The source existed in a parent, so
/// it has such an event; `None` if it somehow has none.
pub fn copy_source(
    env: &Env,
    store: &SqliteStore,
    e: &Event,
    source: LineageId,
) -> Result<Option<String>, Failure> {
    let events = events_at(&env.repo, store, source, &CommitId(e.commit.clone()))?;
    Ok(events
        .iter()
        .rfind(|o| o.commit != e.commit)
        .map(event_address))
}

/// `  (guess 0.74)` for a guess, else nothing.
pub fn guess_suffix(guess: Option<f64>) -> String {
    guess.map_or(String::new(), |score| format!("  (guess {score:.2})"))
}

/// The definitions at `commit` with their lineages, and the index of the one `target`
/// names, resolved as `show` resolves it: exit code 2 for none or several. The history
/// must be indexed.
pub fn tracked(
    env: &Env,
    store: &SqliteStore,
    commit: &CommitId,
    target: &str,
) -> Result<(Vec<DefAt>, Vec<LineageId>, usize), Failure> {
    let (defs, lineages): (Vec<_>, Vec<_>) = lineages_at(&env.repo, store, commit, &env.options)?
        .into_iter()
        .map(|t| (t.def, t.lineage))
        .unzip();
    let at_index = pick(&defs, target)?;
    Ok((defs, lineages, at_index))
}

/// The author time of the commit of each of `events`.
pub fn times(store: &SqliteStore, events: &[Event]) -> Result<BTreeMap<Oid, i64>, Failure> {
    let mut times: BTreeMap<Oid, i64> = BTreeMap::new();
    for e in events {
        if !times.contains_key(&e.commit) {
            let (_, time) = store
                .commit_parents(&e.commit)?
                .ok_or_else(|| Failure::error(Error::HistoryNotIndexed(e.commit.to_hex())))?;
            times.insert(e.commit.clone(), time);
        }
    }
    Ok(times)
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

pub fn run(
    env: &mut Env,
    target: &str,
    at: &str,
    all: bool,
    as_json: bool,
) -> Result<String, Failure> {
    let commit = env.resolve(at)?;
    let env = &*env;
    let mut store = env.open_store()?;
    index_revs(&mut env.reading(&mut store), std::slice::from_ref(&commit))?;
    let (defs, lineages, at_index) = tracked(env, &store, &commit, target)?;
    let chosen = &defs[at_index];
    let lineage = lineages[at_index];
    let here = address(&chosen.path, &chosen.def.name);
    let events = events_at(&env.repo, &store, lineage, &commit)?;

    let times = times(&store, &events)?;
    let mut copies: Vec<Option<String>> = Vec::new();
    for e in &events {
        copies.push(match e.copied_from {
            Some(source) => copy_source(env, &store, e, source)?,
            None => None,
        });
    }

    if as_json {
        let events = events
            .iter()
            .map(|e| EventJson {
                commit: env.shown_oid(&e.commit),
                time: stamp(env, &e.commit, times[&e.commit]),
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
        return Ok(json(&LineageJson {
            lineage: lineage.to_hex(),
            address: here,
            commit: env.shown(&commit),
            events,
            folder: env.folder_keys(),
        })?);
    }

    let mut out = format!("lineage {}  {}\n", lineage.short(), clean(&here));
    for (e, copied) in events.iter().zip(&copies) {
        let quiet = matches!(
            e.kind,
            EventKind::ReferencesUpdated | EventKind::MembersChanged | EventKind::MovedWithParent
        );
        // An event that rests on a guess is never left out.
        if quiet && !all && e.guess.is_none() {
            continue;
        }
        let names = names(env, &store, e)?;
        let when = if env.is_folder(&e.commit) {
            NOT_COMMITTED.to_string()
        } else {
            format!("{}  {}", date(times[&e.commit]), e.commit.short())
        };
        out.push_str(&format!(
            "{when}  {}\n",
            clean(&describe(e, copied.as_deref(), &names))
        ));
    }
    Ok(out)
}
