//! Texts and authors in their tables.

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use sorcerer_leyline_lang::domain::parts::TextId;

use crate::domain::author::{Author, Person};
use crate::domain::ids::AuthorId;
use crate::domain::text::{Body, Erasure, HeldText, Stored, assemble};
use crate::error::RecordError;

/// The bytes of one entry of the column `members`: where the member goes, then its id.
const MEMBER: usize = 4 + 32;

pub(super) fn put_texts(tx: &Transaction, texts: &[HeldText]) -> Result<(), RecordError> {
    let mut put = tx.prepare_cached(
        "INSERT INTO texts (id, own, members, erased_by, erased_at) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for text in texts {
        let id = text.id();
        if has_text(tx, &id)? {
            continue;
        }
        match text.body() {
            Body::Pieces { pieces, members } => {
                let (own, entries) = columns(pieces, members)?;
                refuse_other_bytes(tx, &id, &own, &entries)?;
                put.execute(params![id.0, own, entries, None::<[u8; 32]>, None::<i64>])?;
            }
            Body::Erased(Erasure { by, at_unix_ms }) => {
                let none = None::<&[u8]>;
                put.execute(params![id.0, none, none, by.0, at_unix_ms])?;
            }
        }
    }
    Ok(())
}

/// Refuses a new text unless what its row would hold, put together with the members that
/// are there, gives its id. A row under a wrong id could never be mended: the right bytes
/// would find the id taken. A text that holds an erased one can be neither read nor checked.
fn refuse_other_bytes(
    conn: &Connection,
    id: &TextId,
    own: &[u8],
    entries: &[u8],
) -> Result<(), RecordError> {
    // Read once: a text that names itself finds nothing there the second time.
    let mut new = pieces(own, entries);
    let stored = assemble(id, |text| match text == id {
        true => Ok(new.take()),
        false => body(conn, text),
    })?;
    match stored {
        Stored::Bytes(bytes) if TextId::of(&bytes) != *id => Err(RecordError::OtherBytes(*id)),
        Stored::Missing(member) => Err(RecordError::NoText(member)),
        Stored::Bytes(_) | Stored::Erased { .. } => Ok(()),
    }
}

pub(super) fn has_text(conn: &Connection, id: &TextId) -> Result<bool, RecordError> {
    Ok(conn
        .prepare_cached("SELECT 1 FROM texts WHERE id = ?1")?
        .exists([id.0])?)
}

/// The whole bytes of a text, checked to give its id.
pub(super) fn text(conn: &Connection, id: &TextId) -> Result<Stored, RecordError> {
    let stored = assemble(id, |text| body(conn, text))?;
    match &stored {
        Stored::Bytes(bytes) if TextId::of(bytes) != *id => Err(RecordError::Damaged(format!(
            "the bytes kept for the text {} do not give its id",
            id.to_hex()
        ))),
        Stored::Missing(member) if member != id => Err(RecordError::Damaged(format!(
            "the text {} names {}, which is not there",
            id.to_hex(),
            member.to_hex()
        ))),
        _ => Ok(stored),
    }
}

/// A row of `texts` after the id.
type Row = (
    Option<Vec<u8>>,
    Option<Vec<u8>>,
    Option<[u8; 32]>,
    Option<i64>,
);

pub(super) fn body(conn: &Connection, id: &TextId) -> Result<Option<Body>, RecordError> {
    let row: Option<Row> = conn
        .prepare_cached("SELECT own, members, erased_by, erased_at FROM texts WHERE id = ?1")?
        .query_row([id.0], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
        .optional()?;
    let body = match row {
        None => return Ok(None),
        Some((Some(own), Some(members), None, None)) => pieces(&own, &members),
        Some((None, None, Some(by), Some(at_unix_ms))) => Some(Body::Erased(Erasure {
            by: AuthorId(by),
            at_unix_ms,
        })),
        Some(_) => None,
    };
    let damaged = || RecordError::Damaged(format!("the row of the text {}", id.to_hex()));
    body.map(Some).ok_or_else(damaged)
}

/// The columns `own` and `members` of a text.
fn columns(pieces: &[Vec<u8>], members: &[TextId]) -> Result<(Vec<u8>, Vec<u8>), RecordError> {
    let mut entries = Vec::with_capacity(members.len() * MEMBER);
    let mut at = 0;
    for (piece, member) in pieces.iter().zip(members) {
        at += piece.len();
        let place = u32::try_from(at)
            .map_err(|_| std::io::Error::other("a text of more than 4 GiB of its own"))?;
        entries.extend_from_slice(&place.to_le_bytes());
        entries.extend_from_slice(&member.0);
    }
    Ok((pieces.concat(), entries))
}

/// The pieces and members that [`columns`] made these of; `None` when it made no such.
fn pieces(own: &[u8], entries: &[u8]) -> Option<Body> {
    let (entries, rest) = entries.as_chunks::<MEMBER>();
    if !rest.is_empty() {
        return None;
    }
    let mut pieces = Vec::with_capacity(entries.len() + 1);
    let mut members = Vec::with_capacity(entries.len());
    let mut from = 0;
    for entry in entries {
        let (place, id) = entry.split_first_chunk::<4>()?;
        let to = u32::from_le_bytes(*place) as usize;
        pieces.push(own.get(from..to)?.to_vec());
        members.push(TextId(id.try_into().ok()?));
        from = to;
    }
    pieces.push(own.get(from..)?.to_vec());
    Some(Body::Pieces { pieces, members })
}

pub(super) fn put_authors(tx: &Transaction, authors: &[Author]) -> Result<(), RecordError> {
    let mut put = tx.prepare_cached(
        "INSERT INTO authors (id, kind, name, email, agent, session)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for author in authors {
        let id = author.id().0;
        match author {
            Author::Person(p) => put.execute(params![id, "person", p.name, p.email, "", ""])?,
            Author::Agent {
                name,
                session,
                worked_for: p,
            } => put.execute(params![id, "agent", p.name, p.email, name, session])?,
            Author::Unknown => put.execute(params![id, "unknown", "", "", "", ""])?,
        };
    }
    Ok(())
}

pub(super) fn author(conn: &Connection, id: &AuthorId) -> Result<Option<Author>, RecordError> {
    let row = conn
        .prepare_cached("SELECT kind, name, email, agent, session FROM authors WHERE id = ?1")?
        .query_row([id.0], |r| {
            let person = Person {
                name: r.get(1)?,
                email: r.get(2)?,
            };
            Ok((r.get::<_, String>(0)?, person, r.get(3)?, r.get(4)?))
        })
        .optional()?;
    let Some((kind, person, name, session)) = row else {
        return Ok(None);
    };
    let author = match kind.as_str() {
        "person" => Some(Author::Person(person)),
        "agent" => Some(Author::Agent {
            name,
            session,
            worked_for: person,
        }),
        "unknown" => Some(Author::Unknown),
        _ => None,
    };
    let damaged = || RecordError::Damaged(format!("the row of the author {}", id.to_hex()));
    author
        .filter(|author| author.id() == *id)
        .map(Some)
        .ok_or_else(damaged)
}
