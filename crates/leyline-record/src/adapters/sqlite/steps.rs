//! Steps and their notes in their tables.

use rusqlite::{Connection, OptionalExtension, Params, Row, Transaction, params};
use sorcerer_leyline_lang::domain::parts::TextId;
use sorcerer_leyline_store::Oid;

use super::texts::{author, has_text};
use crate::domain::ids::{AuthorId, DefinitionId, StepId};
use crate::domain::step::{
    Cause, Cut, KeptStep, Link, Note, NotedStep, Parent, Parents, Place, Said, Score, Step,
    certainty_byte, certainty_of, link_byte, link_of,
};
use crate::error::RecordError;

pub(super) fn put_steps(tx: &Transaction, steps: &[NotedStep]) -> Result<(), RecordError> {
    for NotedStep { step, .. } in steps {
        let id = step.id();
        if definition_of(tx, &id)?.is_none() {
            let definition = check(tx, step)?;
            insert(tx, &id, &definition, step)?;
        }
    }
    // After all the steps: a note may name a step that comes later than its own.
    steps.iter().try_for_each(|noted| put_note(tx, noted))
}

/// That all a new step names is there, and the definition it belongs to.
fn check(conn: &Connection, step: &Step) -> Result<DefinitionId, RecordError> {
    if let Some(text) = &step.text
        && !has_text(conn, text)?
    {
        return Err(RecordError::NoText(*text));
    }
    let mut went_on = Vec::new();
    for parent in step.parents.as_slice() {
        let definition =
            definition_of(conn, &parent.step)?.ok_or(RecordError::NoStep(parent.step))?;
        if parent.link == Link::Went {
            went_on.push(definition);
        }
    }
    step.definition(&went_on)
}

/// The definition of a step that is there.
pub(super) fn definition_of(
    conn: &Connection,
    id: &StepId,
) -> Result<Option<DefinitionId>, RecordError> {
    Ok(conn
        .prepare_cached("SELECT definition FROM steps WHERE id = ?1")?
        .query_row([id.0], |r| r.get(0))
        .optional()?
        .map(DefinitionId))
}

fn insert(
    tx: &Transaction,
    id: &StepId,
    definition: &DefinitionId,
    step: &Step,
) -> Result<(), RecordError> {
    tx.prepare_cached(
        "INSERT INTO steps (id, definition, text, path, name) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?
    .execute(params![
        id.0,
        definition.0,
        step.text.map(|text| text.0),
        step.place.path,
        step.place.name,
    ])?;
    let mut put = tx.prepare_cached(
        "INSERT INTO step_parents (step, parent, link, guessed) VALUES (?1, ?2, ?3, ?4)",
    )?;
    for parent in step.parents.as_slice() {
        let guessed = certainty_byte(parent.certainty);
        put.execute(params![
            id.0,
            parent.step.0,
            link_byte(parent.link),
            guessed
        ])?;
    }
    Ok(())
}

/// Adds a note to its step, which is there. The very same note is kept once.
fn put_note(tx: &Transaction, noted: &NotedStep) -> Result<(), RecordError> {
    let id = noted.step.id();
    let note = &noted.note;
    if !noted.step.has_its_scores(note) {
        return Err(RecordError::Scores(id));
    }
    if author(tx, &note.author)?.is_none() {
        return Err(RecordError::NoAuthor(note.author));
    }
    if let Cause::BroughtBack(step) = &note.cause
        && definition_of(tx, step)?.is_none()
    {
        return Err(RecordError::NoStep(*step));
    }
    let (cause, named) = note.cause.words();
    let bits = |score: &Score| score.value().to_bits().to_le_bytes();
    let scores: Vec<u8> = note.scores.iter().flat_map(bits).collect();
    tx.prepare_cached(
        "INSERT OR IGNORE INTO notes (step, at_unix_ms, author, cause, named, language, kind,
                                      rules, scores)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
    )?
    .execute(params![
        id.0,
        note.at_unix_ms,
        note.author.0,
        cause,
        named,
        note.cut.language,
        note.cut.kind,
        note.cut.rules,
        scores,
    ])?;
    Ok(())
}

/// A step, checked to give its id, with its notes.
pub(super) fn step(conn: &Connection, id: &StepId) -> Result<Option<KeptStep>, RecordError> {
    let row = conn
        .prepare_cached("SELECT definition, text, path, name FROM steps WHERE id = ?1")?
        .query_row([id.0], |r| {
            let step = Step {
                text: r.get::<_, Option<[u8; 32]>>(1)?.map(TextId),
                parents: Parents::none(),
                place: Place {
                    path: r.get(2)?,
                    name: r.get(3)?,
                },
            };
            Ok((DefinitionId(r.get(0)?), step))
        })
        .optional()?;
    let Some((definition, mut step)) = row else {
        return Ok(None);
    };
    let damaged = |what: &str| RecordError::Damaged(format!("the step {}: {what}", id.to_hex()));
    step.parents = parents(conn, id)?.ok_or_else(|| damaged("a row of its parents"))?;
    if step.id() != *id {
        return Err(damaged("what is kept does not give its id"));
    }
    let notes = notes(conn, id)?.ok_or_else(|| damaged("a row of its notes"))?;
    if notes.is_empty() {
        return Err(damaged("it has no note"));
    }
    Ok(Some(KeptStep {
        id: *id,
        definition,
        step,
        notes,
    }))
}

pub(super) fn said(conn: &Connection, id: &StepId) -> Result<Said, RecordError> {
    conn.prepare_cached("SELECT id, path, name, text FROM steps WHERE id = ?1")?
        .query_row([id.0], said_of)
        .optional()?
        .ok_or(RecordError::NoStep(*id))
}

pub(super) fn newest_at(
    conn: &Connection,
    place: &Place,
    text: Option<&TextId>,
) -> Result<Option<Said>, RecordError> {
    let Place { path, name } = place;
    let said = match text {
        None => conn
            .prepare_cached(
                "SELECT id, path, name, text FROM steps WHERE path = ?1 AND name = ?2
                 ORDER BY ord DESC LIMIT 1",
            )?
            .query_row(params![path, name], said_of),
        Some(text) => conn
            .prepare_cached(
                "SELECT id, path, name, text FROM steps
                 WHERE path = ?1 AND name = ?2 AND text = ?3 ORDER BY ord DESC LIMIT 1",
            )?
            .query_row(params![path, name, text.0], said_of),
    };
    Ok(said.optional()?)
}

pub(super) fn file_elsewhere(
    conn: &Connection,
    text: &TextId,
    path: &str,
) -> Result<Option<Said>, RecordError> {
    Ok(conn
        .prepare_cached(
            "SELECT id, path, name, text FROM steps
             WHERE text = ?1 AND name = '' AND path != ?2 ORDER BY ord DESC LIMIT 1",
        )?
        .query_row(params![text.0, path], said_of)
        .optional()?)
}

fn said_of(r: &Row) -> rusqlite::Result<Said> {
    Ok(Said {
        step: StepId(r.get(0)?),
        place: Place {
            path: r.get(1)?,
            name: r.get(2)?,
        },
        text: r.get::<_, Option<[u8; 32]>>(3)?.map(TextId),
    })
}

/// A step's parents; `None` when a row says none there is.
fn parents(conn: &Connection, id: &StepId) -> Result<Option<Parents>, RecordError> {
    let mut query =
        conn.prepare_cached("SELECT parent, link, guessed FROM step_parents WHERE step = ?1")?;
    let rows = query.query_map([id.0], |r| {
        let (step, link, guessed) = (StepId(r.get(0)?), r.get(1)?, r.get(2)?);
        let both = link_of(link).zip(certainty_of(guessed));
        Ok(both.map(|(link, certainty)| Parent {
            step,
            link,
            certainty,
        }))
    })?;
    let parents: Option<Vec<Parent>> = rows.collect::<Result<_, _>>()?;
    Ok(parents.and_then(Parents::of))
}

/// A step's notes in the order of the table's key; `None` when a row says none there is.
fn notes(conn: &Connection, id: &StepId) -> Result<Option<Vec<Note>>, RecordError> {
    let mut query = conn.prepare_cached(
        "SELECT at_unix_ms, author, cause, named, language, kind, rules, scores
         FROM notes WHERE step = ?1
         ORDER BY at_unix_ms, author, cause, named, language, kind, rules, scores",
    )?;
    let rows = query.query_map([id.0], note_of)?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn note_of(r: &Row) -> rusqlite::Result<Option<Note>> {
    let cause = cause_of(&r.get::<_, String>(2)?, r.get(3)?);
    let scores = scores_of(&r.get::<_, Vec<u8>>(7)?);
    let (Some(cause), Some(scores)) = (cause, scores) else {
        return Ok(None);
    };
    Ok(Some(Note {
        author: AuthorId(r.get(1)?),
        at_unix_ms: r.get(0)?,
        cause,
        cut: Cut {
            language: r.get(4)?,
            kind: r.get(5)?,
            rules: r.get(6)?,
        },
        scores,
    }))
}

fn scores_of(bytes: &[u8]) -> Option<Vec<Score>> {
    let (scores, rest) = bytes.as_chunks::<8>();
    if !rest.is_empty() {
        return None;
    }
    let score = |bits: &[u8; 8]| Score::of(f64::from_bits(u64::from_le_bytes(*bits)));
    scores.iter().map(score).collect()
}

pub(super) fn steps_of(
    conn: &Connection,
    definition: &DefinitionId,
) -> Result<Vec<KeptStep>, RecordError> {
    let query = "SELECT id FROM steps WHERE definition = ?1 ORDER BY ord";
    steps_that(conn, query, params![definition.0])
}

pub(super) fn newest_of(
    conn: &Connection,
    definition: &DefinitionId,
    count: usize,
) -> Result<Vec<KeptStep>, RecordError> {
    let query = "SELECT id FROM steps WHERE definition = ?1 ORDER BY ord DESC LIMIT ?2";
    let count = i64::try_from(count).unwrap_or(i64::MAX);
    steps_that(conn, query, params![definition.0, count])
}

pub(super) fn gone_at(conn: &Connection, path: &str) -> Result<Vec<KeptStep>, RecordError> {
    let query = "SELECT id FROM steps AS gone WHERE path = ?1 AND text IS NULL AND NOT EXISTS (
                     SELECT 1 FROM steps AS later
                     JOIN step_parents ON step = later.id AND parent = gone.id AND link = ?2
                     WHERE later.definition = gone.definition AND later.ord > gone.ord)
                 ORDER BY ord DESC";
    steps_that(conn, query, params![path, link_byte(Link::Went)])
}

/// The steps whose ids a query gives, in its order.
fn steps_that(
    conn: &Connection,
    query: &str,
    named: impl Params,
) -> Result<Vec<KeptStep>, RecordError> {
    let ids: Vec<[u8; 32]> = conn
        .prepare_cached(query)?
        .query_map(named, |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    ids.into_iter()
        .filter_map(|id| step(conn, &StepId(id)).transpose())
        .collect()
}

fn cause_of(cause: &str, named: Vec<u8>) -> Option<Cause> {
    match (cause, named.is_empty()) {
        ("saved", true) => Some(Cause::Saved),
        ("agent", true) => Some(Cause::ByAnAgent),
        ("disk", true) => Some(Cause::FromTheDisk),
        ("commit", false) => Some(Cause::InACommit(Oid(named))),
        ("pointed at", true) => Some(Cause::PointedAt),
        ("first seen", true) => Some(Cause::FirstSeen),
        ("cut anew", true) => Some(Cause::CutAnew),
        ("while uncut", true) => Some(Cause::WhileUncut),
        ("brought back", false) => Some(Cause::BroughtBack(StepId(named.try_into().ok()?))),
        _ => None,
    }
}
