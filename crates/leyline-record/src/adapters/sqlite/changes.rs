//! The changes that the record has, in their table.

use rusqlite::{Connection, OptionalExtension, Transaction, params};

use crate::domain::change::KeptChange;
use crate::domain::ids::ChangeId;
use crate::error::RecordError;

/// Whether the record has not the change yet.
pub(super) fn is_new(conn: &Connection, change: &KeptChange) -> Result<bool, RecordError> {
    let there: Option<[u8; 32]> = conn
        .prepare_cached("SELECT said FROM changes WHERE id = ?1")?
        .query_row([change.id.0], |r| r.get(0))
        .optional()?;
    match there {
        Some(said) if said != change.said => Err(RecordError::OtherChange(change.id)),
        there => Ok(there.is_none()),
    }
}

pub(super) fn put(tx: &Transaction, change: &KeptChange) -> Result<(), RecordError> {
    if is_new(tx, change)? {
        tx.prepare_cached("INSERT INTO changes (id, said) VALUES (?1, ?2)")?
            .execute(params![change.id.0, change.said])?;
    }
    Ok(())
}

pub(super) fn all(conn: &Connection) -> Result<Vec<KeptChange>, RecordError> {
    let mut query = conn.prepare("SELECT id, said FROM changes ORDER BY id")?;
    let changes = query.query_map([], |r| {
        Ok(KeptChange {
            id: ChangeId(r.get(0)?),
            said: r.get(1)?,
        })
    })?;
    Ok(changes.collect::<Result<_, _>>()?)
}
