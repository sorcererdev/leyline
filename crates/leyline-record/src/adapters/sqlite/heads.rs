//! Each view's heads in their table.

use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use super::steps::definition_of;
use crate::domain::heads::{FileHeads, Moved};
use crate::domain::ids::{StepId, ViewId};
use crate::error::RecordError;

pub(super) fn heads(
    conn: &Connection,
    view: &ViewId,
    path: &str,
) -> Result<Option<FileHeads>, RecordError> {
    conn.prepare_cached(
        "SELECT file, steps, parsed, rules FROM heads WHERE view = ?1 AND path = ?2",
    )?
    .query_row(params![view.0, path], read)
    .optional()?
    .transpose()
}

pub(super) fn paths_with_heads(conn: &Connection) -> Result<Vec<(ViewId, String)>, RecordError> {
    let mut query = conn.prepare("SELECT view, path FROM heads ORDER BY view, path")?;
    let rows = query.query_map([], |r| Ok((ViewId(r.get(0)?), r.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The heads of a row. The outer error is the database's, the inner one says that the row
/// makes no heads.
fn read(r: &Row) -> rusqlite::Result<Result<FileHeads, RecordError>> {
    let steps: Vec<u8> = r.get(1)?;
    let (ids, rest) = steps.as_chunks::<32>();
    if !rest.is_empty() {
        return Ok(Err(RecordError::Damaged("a row of the heads".to_string())));
    }
    Ok(Ok(FileHeads {
        file: StepId(r.get(0)?),
        steps: ids.iter().map(|id| StepId(*id)).collect(),
        parsed: r.get(2)?,
        rules: r.get(3)?,
    }))
}

pub(super) fn move_heads(
    tx: &Transaction,
    view: &ViewId,
    path: &str,
    from: Option<&FileHeads>,
    to: Option<&FileHeads>,
) -> Result<Moved, RecordError> {
    let now = heads(tx, view, path)?;
    if now.as_ref() != from {
        return Ok(Moved::No(now));
    }
    let Some(to) = to else {
        tx.execute(
            "DELETE FROM heads WHERE view = ?1 AND path = ?2",
            params![view.0, path],
        )?;
        return Ok(Moved::Yes);
    };
    for step in to.steps.iter().chain([&to.file]) {
        if definition_of(tx, step)?.is_none() {
            return Err(RecordError::NoStep(*step));
        }
    }
    let steps: Vec<u8> = to.steps.iter().flat_map(|step| step.0).collect();
    tx.prepare_cached(
        "INSERT OR REPLACE INTO heads (view, path, file, steps, parsed, rules)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![view.0, path, to.file.0, steps, to.parsed, to.rules])?;
    Ok(Moved::Yes)
}
