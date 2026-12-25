//! `LineageStore` over SQLite. A file's lineage ids are one BLOB of concatenated 16-byte
//! ids (a file can have thousands of definitions); an event's `renaming` list is JSON text.

use rusqlite::{OptionalExtension, Transaction, TransactionBehavior, params};

use crate::adapters::sqlite::read_err;
use crate::{
    CommitRecord, Event, EventKind, FileState, LineageId, LineageStore, Oid, SqliteStore,
    StoreError,
};

const PARAMS_KEY: &str = "lineage_params";

/// A commit whose record is kept in memory: its id, and its record once it is put.
pub(crate) struct Unwritten {
    commit: Oid,
    record: Option<CommitRecord>,
}

impl SqliteStore {
    /// From now on the record of `commit` is held in memory and never written: reads
    /// answer for it as for a stored commit, after every commit stored. The record is
    /// dropped by `clear_lineages` and when the parameters change; the file never has it.
    pub fn keep_unwritten(&mut self, commit: &Oid) {
        self.unwritten = Some(Unwritten {
            commit: commit.clone(),
            record: None,
        });
    }

    /// The held record, if it is the one of `commit`.
    fn held(&self, commit: &Oid) -> Option<&CommitRecord> {
        self.unwritten
            .as_ref()
            .and_then(|u| u.record.as_ref())
            .filter(|r| &r.commit == commit)
    }
}

fn corrupt(what: impl std::fmt::Display) -> StoreError {
    StoreError::Corrupt(what.to_string())
}

fn lineage_from(bytes: &[u8]) -> Result<LineageId, StoreError> {
    let arr: [u8; 16] = bytes
        .try_into()
        .map_err(|_| corrupt(format!("lineage id of {} bytes", bytes.len())))?;
    Ok(LineageId(arr))
}

fn lineages_from(bytes: &[u8]) -> Result<Vec<LineageId>, StoreError> {
    if !bytes.len().is_multiple_of(16) {
        return Err(corrupt(format!("lineage list of {} bytes", bytes.len())));
    }
    let (chunks, _) = bytes.as_chunks::<16>();
    Ok(chunks.iter().map(|c| LineageId(*c)).collect())
}

/// An event row as stored, before it is checked.
struct RawEvent {
    lineage: Vec<u8>,
    commit: Vec<u8>,
    seq: i64,
    kind: String,
    path: String,
    name: String,
    from_path: Option<String>,
    from_name: Option<String>,
    renaming: String,
    copied_from: Option<Vec<u8>>,
    guess: Option<i64>,
}

impl RawEvent {
    fn into_event(self) -> Result<Event, StoreError> {
        let kind = EventKind::parse(&self.kind)
            .ok_or_else(|| corrupt(format!("unknown event kind {:?}", self.kind)))?;
        let from = match (self.from_path, self.from_name) {
            (Some(p), Some(n)) => Some((p, n)),
            (None, None) => None,
            _ => return Err(corrupt("event with half a `from`")),
        };
        let renaming: Vec<(String, String)> = serde_json::from_str(&self.renaming)
            .map_err(|e| corrupt(format!("event renaming: {e}")))?;
        Ok(Event {
            lineage: lineage_from(&self.lineage)?,
            commit: Oid(self.commit),
            seq: u32::try_from(self.seq).map_err(|_| corrupt("event seq out of range"))?,
            kind,
            path: self.path,
            name: self.name,
            from,
            renaming,
            copied_from: self.copied_from.as_deref().map(lineage_from).transpose()?,
            guess: self.guess.map(|bits| f64::from_bits(bits as u64)),
        })
    }
}

fn check_oid(what: &str, oid: &Oid) -> Result<(), StoreError> {
    match oid.0.len() {
        20 | 32 => Ok(()),
        n => Err(StoreError::Invalid(format!("{what} of {n} bytes"))),
    }
}

/// Everything `put_commit` refuses, checked before anything is written.
fn validate(record: &CommitRecord) -> Result<(), StoreError> {
    check_oid("commit id", &record.commit)?;
    for p in &record.parents {
        check_oid("parent id", p)?;
    }
    let mut paths = std::collections::HashSet::new();
    for s in &record.states {
        check_oid("blob id", &s.blob)?;
        if !paths.insert(s.path.as_str()) {
            return Err(StoreError::Invalid(format!(
                "two states for path {:?}",
                s.path
            )));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for e in &record.events {
        if e.commit != record.commit {
            return Err(StoreError::Invalid(
                "event names a different commit than its record".into(),
            ));
        }
        if e.guess.is_some_and(f64::is_nan) {
            return Err(StoreError::Invalid("event guess is NaN".into()));
        }
        if !seen.insert((e.lineage, e.seq)) {
            return Err(StoreError::Invalid(format!(
                "two events with seq {} for lineage {}",
                e.seq,
                e.lineage.short()
            )));
        }
    }
    Ok(())
}

fn insert_commit(tx: &Transaction, record: &CommitRecord) -> Result<(), StoreError> {
    let ord: i64 = tx
        .prepare_cached("SELECT COALESCE(MAX(ord), 0) + 1 FROM commits")?
        .query_row([], |r| r.get(0))?;
    tx.prepare_cached(
        "INSERT INTO commits (commit_id, ord, author_time, missing_parents)
         VALUES (?1, ?2, ?3, ?4)",
    )?
    .execute(params![
        record.commit.0,
        ord,
        record.author_time,
        record.missing_parents
    ])?;
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO commit_parents (commit_id, idx, parent) VALUES (?1, ?2, ?3)",
        )?;
        for (i, parent) in record.parents.iter().enumerate() {
            stmt.execute(params![record.commit.0, i as i64, parent.0])?;
        }
    }
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO file_states (commit_id, path, blob, lineages) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for s in &record.states {
            let mut packed = Vec::with_capacity(s.lineages.len() * 16);
            for l in &s.lineages {
                packed.extend_from_slice(&l.0);
            }
            stmt.execute(params![record.commit.0, s.path, s.blob.0, packed])?;
        }
    }
    {
        let mut stmt = tx.prepare_cached(
            "INSERT INTO events (lineage, ord, seq, commit_id, kind, path, name, from_path,
                                 from_name, renaming, copied_from, guess)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
        )?;
        for e in &record.events {
            let renaming = serde_json::to_string(&e.renaming)
                .map_err(|err| corrupt(format!("event renaming: {err}")))?;
            stmt.execute(params![
                e.lineage.0.as_slice(),
                ord,
                e.seq,
                e.commit.0,
                e.kind.as_str(),
                e.path,
                e.name,
                e.from.as_ref().map(|f| f.0.as_str()),
                e.from.as_ref().map(|f| f.1.as_str()),
                renaming,
                e.copied_from.as_ref().map(|l| l.0.as_slice()),
                e.guess.map(|g| g.to_bits() as i64),
            ])?;
        }
    }
    Ok(())
}

/// Deletes every commit, state and event.
pub(crate) fn delete_lineages(tx: &Transaction) -> Result<(), StoreError> {
    for table in ["events", "file_states", "commit_parents", "commits"] {
        tx.execute(&format!("DELETE FROM {table}"), [])?;
    }
    Ok(())
}

impl LineageStore for SqliteStore {
    fn keeps_unwritten(&self, commit: &Oid) -> bool {
        self.unwritten.as_ref().is_some_and(|u| &u.commit == commit)
    }

    fn begin_lineages(&mut self, params: &[u8; 32]) -> Result<(), StoreError> {
        let mut dropped = false;
        let tx = Transaction::new(&mut self.conn, TransactionBehavior::Immediate)?;
        let recorded: Option<Vec<u8>> = tx
            .query_row("SELECT value FROM meta WHERE key = ?1", [PARAMS_KEY], |r| {
                r.get(0)
            })
            .optional()
            .map_err(read_err)?;
        if recorded.as_deref() != Some(params.as_slice()) {
            delete_lineages(&tx)?;
            dropped = true;
            tx.execute(
                "INSERT OR REPLACE INTO meta (key, value) VALUES (?1, ?2)",
                params![PARAMS_KEY, params.as_slice()],
            )?;
        }
        tx.commit()?;
        if dropped && let Some(u) = &mut self.unwritten {
            u.record = None;
        }
        Ok(())
    }

    fn recorded_params(&self) -> Result<Option<[u8; 32]>, StoreError> {
        let recorded: Option<Vec<u8>> = self
            .conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [PARAMS_KEY], |r| {
                r.get(0)
            })
            .optional()
            .map_err(read_err)?;
        Ok(recorded.and_then(|v| <[u8; 32]>::try_from(v.as_slice()).ok()))
    }

    fn has_commit(&self, commit: &Oid) -> Result<bool, StoreError> {
        if self.held(commit).is_some() {
            return Ok(true);
        }
        self.conn
            .prepare_cached("SELECT EXISTS (SELECT 1 FROM commits WHERE commit_id = ?1)")?
            .query_row([&commit.0], |r| r.get(0))
            .map_err(read_err)
    }

    fn put_commit(&mut self, record: &CommitRecord) -> Result<(), StoreError> {
        validate(record)?;
        if let Some(u) = &mut self.unwritten
            && u.commit == record.commit
        {
            if u.record.is_none() {
                u.record = Some(record.clone());
            }
            return Ok(());
        }
        let tx = Transaction::new(&mut self.conn, TransactionBehavior::Immediate)?;
        let present: bool = tx
            .prepare_cached("SELECT EXISTS (SELECT 1 FROM commits WHERE commit_id = ?1)")?
            .query_row([&record.commit.0], |r| r.get(0))?;
        if present {
            return Ok(());
        }
        insert_commit(&tx, record)?;
        tx.commit()?;
        Ok(())
    }

    fn commit_parents(&self, commit: &Oid) -> Result<Option<(Vec<Oid>, i64)>, StoreError> {
        if let Some(r) = self.held(commit) {
            return Ok(Some((r.parents.clone(), r.author_time)));
        }
        // One statement, so the commit's time and parents come from one snapshot.
        let mut stmt = self.conn.prepare_cached(
            "SELECT c.author_time, p.parent FROM commits c
             LEFT JOIN commit_parents p ON p.commit_id = c.commit_id
             WHERE c.commit_id = ?1 ORDER BY p.idx",
        )?;
        let rows = stmt
            .query_map([&commit.0], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Option<Vec<u8>>>(1)?))
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(read_err)?;
        let Some(&(time, _)) = rows.first() else {
            return Ok(None);
        };
        let parents = rows.into_iter().filter_map(|(_, p)| p.map(Oid)).collect();
        Ok(Some((parents, time)))
    }

    fn commit_ord(&self, commit: &Oid) -> Result<Option<u64>, StoreError> {
        if self.held(commit).is_some() {
            let last: i64 = self
                .conn
                .prepare_cached("SELECT COALESCE(MAX(ord), 0) + 1 FROM commits")?
                .query_row([], |r| r.get(0))
                .map_err(read_err)?;
            return u64::try_from(last)
                .map(Some)
                .map_err(|_| corrupt("commit ord out of range"));
        }
        let ord: Option<i64> = self
            .conn
            .prepare_cached("SELECT ord FROM commits WHERE commit_id = ?1")?
            .query_row([&commit.0], |r| r.get(0))
            .optional()
            .map_err(read_err)?;
        ord.map(|o| u64::try_from(o).map_err(|_| corrupt("commit ord out of range")))
            .transpose()
    }

    fn file_state(&self, commit: &Oid, path: &str) -> Result<Option<FileState>, StoreError> {
        if let Some(r) = self.held(commit) {
            return Ok(r.states.iter().find(|s| s.path == path).cloned());
        }
        let row: Option<(Vec<u8>, Vec<u8>)> = self
            .conn
            .prepare_cached(
                "SELECT blob, lineages FROM file_states WHERE commit_id = ?1 AND path = ?2",
            )?
            .query_row(params![commit.0, path], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()
            .map_err(read_err)?;
        row.map(|(blob, packed)| {
            Ok(FileState {
                path: path.to_string(),
                blob: Oid(blob),
                lineages: lineages_from(&packed)?,
            })
        })
        .transpose()
    }

    fn states_of(&self, path: &str, blob: &Oid) -> Result<Vec<Oid>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT s.commit_id FROM file_states s JOIN commits c ON c.commit_id = s.commit_id
             WHERE s.path = ?1 AND s.blob = ?2 ORDER BY c.ord",
        )?;
        let mut out = stmt
            .query_map(params![path, blob.0], |r| r.get::<_, Vec<u8>>(0).map(Oid))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(read_err)?;
        if let Some(r) = self.unwritten.as_ref().and_then(|u| u.record.as_ref())
            && r.states.iter().any(|s| s.path == path && &s.blob == blob)
        {
            out.push(r.commit.clone());
        }
        Ok(out)
    }

    fn events(&self, lineage: LineageId) -> Result<Vec<Event>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT lineage, commit_id, seq, kind, path, name, from_path, from_name, renaming,
                    copied_from, guess
             FROM events WHERE lineage = ?1 ORDER BY ord, seq",
        )?;
        let rows = stmt
            .query_map([lineage.0.as_slice()], |r| {
                Ok(RawEvent {
                    lineage: r.get(0)?,
                    commit: r.get(1)?,
                    seq: r.get(2)?,
                    kind: r.get(3)?,
                    path: r.get(4)?,
                    name: r.get(5)?,
                    from_path: r.get(6)?,
                    from_name: r.get(7)?,
                    renaming: r.get(8)?,
                    copied_from: r.get(9)?,
                    guess: r.get(10)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()
            .map_err(read_err)?;
        let mut out = rows
            .into_iter()
            .map(RawEvent::into_event)
            .collect::<Result<Vec<_>, _>>()?;
        if let Some(r) = self.unwritten.as_ref().and_then(|u| u.record.as_ref()) {
            let mut held: Vec<&Event> = r.events.iter().filter(|e| e.lineage == lineage).collect();
            held.sort_by_key(|e| e.seq);
            out.extend(held.into_iter().cloned());
        }
        Ok(out)
    }

    fn commits_missing_parents(&self) -> Result<Vec<Oid>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT commit_id FROM commits WHERE missing_parents != 0 ORDER BY ord",
        )?;
        let mut out = stmt
            .query_map([], |r| r.get::<_, Vec<u8>>(0).map(Oid))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(read_err)?;
        if let Some(r) = self.unwritten.as_ref().and_then(|u| u.record.as_ref())
            && r.missing_parents
        {
            out.push(r.commit.clone());
        }
        Ok(out)
    }

    fn clear_lineages(&mut self) -> Result<(), StoreError> {
        let tx = Transaction::new(&mut self.conn, TransactionBehavior::Immediate)?;
        delete_lineages(&tx)?;
        tx.commit()?;
        if let Some(u) = &mut self.unwritten {
            u.record = None;
        }
        Ok(())
    }
}
