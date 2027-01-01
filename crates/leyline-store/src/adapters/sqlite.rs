//! `SqliteStore`, the store over SQLite: its tables, and `Store`, the per-blob cache of
//! definitions, implemented over them.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sorcerer_leyline_lang::{Definition, FileDefs, Hash};

use crate::adapters::sqlite_lineage::delete_lineages;
use crate::{Holder, Language, SCHEMA_VERSION, Store, StoreError, StoreState};

/// Stamped into every store (`PRAGMA application_id`, "MJOY") so an old store is
/// recognised whatever its tables or schema version.
const APPLICATION_ID: u32 = 0x4D4A_4F59;

/// How long a connection waits for another to be done.
pub const BUSY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

const SCHEMA: &str = "
CREATE TABLE languages (
    name TEXT PRIMARY KEY,
    norm_version INTEGER NOT NULL,
    data BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE blobs (
    blob BLOB NOT NULL,
    language TEXT NOT NULL,
    norm_version INTEGER NOT NULL,
    PRIMARY KEY (blob, language)
) WITHOUT ROWID;
CREATE TABLE defs (
    blob BLOB NOT NULL,
    language TEXT NOT NULL,
    idx INTEGER NOT NULL,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    parent INTEGER,
    start_byte INTEGER NOT NULL,
    end_byte INTEGER NOT NULL,
    start_line INTEGER NOT NULL,
    end_line INTEGER NOT NULL,
    partial INTEGER NOT NULL,
    shape BLOB NOT NULL,
    skeleton BLOB NOT NULL,
    tree BLOB NOT NULL,
    size INTEGER NOT NULL,
    PRIMARY KEY (blob, language, idx)
) WITHOUT ROWID;
CREATE INDEX defs_by_tree ON defs (tree, kind, name);
CREATE TABLE meta (
    key TEXT PRIMARY KEY,
    value BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE commits (
    commit_id BLOB PRIMARY KEY,
    ord INTEGER NOT NULL UNIQUE,
    author_time INTEGER NOT NULL,
    missing_parents INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE commit_parents (
    commit_id BLOB NOT NULL,
    idx INTEGER NOT NULL,
    parent BLOB NOT NULL,
    PRIMARY KEY (commit_id, idx)
) WITHOUT ROWID;
CREATE TABLE file_states (
    commit_id BLOB NOT NULL,
    path TEXT NOT NULL,
    blob BLOB NOT NULL,
    lineages BLOB NOT NULL,
    PRIMARY KEY (commit_id, path)
) WITHOUT ROWID;
CREATE INDEX file_states_by_path_blob ON file_states (path, blob);
CREATE TABLE events (
    lineage BLOB NOT NULL,
    ord INTEGER NOT NULL,
    seq INTEGER NOT NULL,
    commit_id BLOB NOT NULL,
    kind TEXT NOT NULL,
    path TEXT NOT NULL,
    name TEXT NOT NULL,
    from_path TEXT,
    from_name TEXT,
    renaming TEXT NOT NULL,
    copied_from BLOB,
    guess INTEGER, -- the f64's bits, so -0.0 and every other value survive exactly
    PRIMARY KEY (lineage, ord, seq)
) WITHOUT ROWID;
";

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> StoreError {
        StoreError::Sqlite(e.to_string())
    }
}

pub struct SqliteStore {
    pub(crate) conn: Connection,
    /// The one commit whose record is held in memory and never written.
    pub(crate) unwritten: Option<crate::adapters::sqlite_lineage::Unwritten>,
}

impl SqliteStore {
    /// Opens or creates the store, creating parent directories.
    /// `languages` is every registered language: its name, its normalisation version,
    /// and the fingerprint of its data files.
    /// If the file's schema version differs, or a language's recorded version differs
    /// from the one given, the file is deleted and recreated. A language with no
    /// recorded version is recorded. A database that is not recognisably a Leyline
    /// store (by `application_id`) is never deleted: it is an error.
    ///
    /// A language whose data fingerprint is not the one recorded had its definitions
    /// extracted under other data files: they are dropped, with every lineage (the
    /// lineages were computed from them), and the new fingerprint is recorded. The
    /// other languages' definitions stay.
    ///
    /// A rebuild deletes the file while another process may still hold it open; this is
    /// a cache, so that process's writes are lost and redone.
    pub fn open(path: &Path, languages: &[Language]) -> Result<SqliteStore, StoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        if !is_current(&conn, path, languages)? {
            drop(conn);
            remove_store_files(path)?;
            conn = Connection::open(path)?;
            conn.busy_timeout(BUSY_TIMEOUT)?;
        }
        enable_wal(&conn)?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        init(&mut conn, languages)?;
        Ok(SqliteStore {
            conn,
            unwritten: None,
        })
    }
}

impl SqliteStore {
    /// What is at `path`, without creating or changing anything: see [`probe`].
    pub fn probe(path: &Path) -> StoreState {
        probe(path, APPLICATION_ID)
    }
}

/// The length of SQLite's file header, and where in it `user_version` and
/// `application_id` are, each four bytes, big-endian.
const HEADER: usize = 100;
const USER_VERSION_AT: usize = 60;
const APPLICATION_ID_AT: usize = 68;

/// What is at `path`, for a file stamped with `application_id`, without opening it for
/// writing and without creating anything beside it.
///
/// The header is read as bytes: it holds both numbers. While a write-ahead log beside
/// the file is not empty, the header in the file may be older than the database, so it
/// is opened read-only instead, which reads through the log (and, if the shared memory
/// file beside it is missing, SQLite may create it). An empty file is schema 0; a file
/// too short for a header, without SQLite's magic, with another `application_id`, a
/// directory, and what cannot be read are [`StoreState::Foreign`].
pub fn probe(path: &Path, application_id: u32) -> StoreState {
    let meta = match std::fs::metadata(path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return StoreState::Absent,
        Err(_) => return StoreState::Foreign,
    };
    if !meta.is_file() {
        return StoreState::Foreign;
    }
    if meta.len() == 0 {
        return StoreState::Schema(0);
    }
    let mut wal = path.as_os_str().to_owned();
    wal.push("-wal");
    let numbers = if std::fs::metadata(PathBuf::from(wal)).is_ok_and(|m| m.len() > 0) {
        read_through_sqlite(path)
    } else {
        read_header(path)
    };
    match numbers {
        Some((id, version)) if id == application_id => StoreState::Schema(version),
        _ => StoreState::Foreign,
    }
}

/// `application_id` and `user_version` from the file's header.
fn read_header(path: &Path) -> Option<(u32, u32)> {
    use std::io::Read;
    let mut header = [0u8; HEADER];
    std::fs::File::open(path)
        .ok()?
        .read_exact(&mut header)
        .ok()?;
    if &header[..16] != b"SQLite format 3\0" {
        return None;
    }
    let at =
        |i: usize| u32::from_be_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]]);
    Some((at(APPLICATION_ID_AT), at(USER_VERSION_AT)))
}

/// `application_id` and `user_version` as a read-only connection sees them.
fn read_through_sqlite(path: &Path) -> Option<(u32, u32)> {
    use rusqlite::OpenFlags;
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    conn.busy_timeout(BUSY_TIMEOUT).ok()?;
    let id: u32 = conn
        .query_row("PRAGMA application_id", [], |r| r.get(0))
        .ok()?;
    let version: u32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .ok()?;
    Some((id, version))
}

/// Switching a fresh file to WAL needs an exclusive lock, and SQLite may report busy
/// at once instead of waiting when another connection is doing the same, so retry.
pub fn enable_wal(conn: &Connection) -> Result<(), StoreError> {
    let deadline = std::time::Instant::now() + BUSY_TIMEOUT;
    loop {
        match conn.pragma_update(None, "journal_mode", "WAL") {
            Ok(()) => return Ok(()),
            Err(rusqlite::Error::SqliteFailure(e, _))
                if matches!(
                    e.code,
                    rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked
                ) && std::time::Instant::now() < deadline =>
            {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            Err(e) => return Err(e.into()),
        }
    }
}

/// Whether the existing file can be used as is. `Ok(false)` means it is a stale
/// Leyline store (or empty) and may be rebuilt; a foreign database is an error.
fn is_current(conn: &Connection, path: &Path, languages: &[Language]) -> Result<bool, StoreError> {
    let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    let app_id: u32 = conn.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    if app_id != APPLICATION_ID {
        if tables == 0 && app_id == 0 {
            return Ok(true); // brand new or empty; `init` creates the schema
        }
        return Err(StoreError::Foreign(path.display().to_string()));
    }
    let version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version != SCHEMA_VERSION {
        return Ok(false);
    }
    // The bookkeeping of a store that is ours: if it cannot be read, rebuild.
    let mut stmt = match conn.prepare("SELECT norm_version, data FROM languages WHERE name = ?1") {
        Ok(stmt) => stmt,
        Err(e) if is_unreadable(&e) => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    for (name, norm, _) in languages {
        // The data fingerprint is compared in `init`; here it only has to be readable.
        let row = |r: &rusqlite::Row| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?));
        let recorded = match stmt.query_row([name], row).optional() {
            Ok(recorded) => recorded,
            Err(e) if is_unreadable(&e) => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        if recorded.is_some_and(|(v, _)| u32::try_from(v) != Ok(*norm)) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Whether an error says the stored data does not have the shape this schema gives it
/// (a value of the wrong type or range, a missing table, a corrupt page), as opposed to
/// the database being busy or the disk failing.
fn is_unreadable(e: &rusqlite::Error) -> bool {
    match e {
        rusqlite::Error::InvalidColumnType(..)
        | rusqlite::Error::FromSqlConversionFailure(..)
        | rusqlite::Error::Utf8Error(..)
        | rusqlite::Error::IntegralValueOutOfRange(..) => true,
        rusqlite::Error::SqliteFailure(f, _) => matches!(
            f.code,
            rusqlite::ErrorCode::Unknown | rusqlite::ErrorCode::DatabaseCorrupt
        ),
        _ => false,
    }
}

/// An error reading a stored row: invalid data is `Corrupt`, whose message says how to
/// recover; anything else is the database's own error.
pub(crate) fn read_err(e: rusqlite::Error) -> StoreError {
    if is_unreadable(&e) {
        StoreError::Corrupt(e.to_string())
    } else {
        e.into()
    }
}

pub(crate) fn remove_store_files(path: &Path) -> Result<(), StoreError> {
    for suffix in ["", "-wal", "-shm", "-journal"] {
        let mut p = path.as_os_str().to_owned();
        p.push(suffix);
        match std::fs::remove_file(PathBuf::from(p)) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn init(conn: &mut Connection, languages: &[Language]) -> Result<(), StoreError> {
    // Immediate: take the write lock up front so a concurrent open cannot invalidate
    // our read snapshot (which SQLite reports as an unretryable busy error).
    let tx = Transaction::new(conn, TransactionBehavior::Immediate)?;
    let tables: i64 = tx.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    if tables == 0 {
        tx.execute_batch(SCHEMA)?;
        tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    for (name, norm, data) in languages {
        let recorded: Option<Vec<u8>> = tx
            .query_row("SELECT data FROM languages WHERE name = ?1", [name], |r| {
                r.get(0)
            })
            .optional()
            .map_err(read_err)?;
        match recorded {
            None => {
                tx.execute(
                    "INSERT INTO languages (name, norm_version, data) VALUES (?1, ?2, ?3)",
                    params![name, norm, data.as_slice()],
                )?;
            }
            Some(recorded) if recorded == data => {}
            // The language's data files are not the ones its definitions were extracted
            // under: what a definition is may have changed. Its definitions go, and the
            // lineages with them, since they were computed from definitions and name
            // them by their place in a file; the next command extracts them again.
            Some(_) => {
                tx.execute("DELETE FROM defs WHERE language = ?1", [name])?;
                tx.execute("DELETE FROM blobs WHERE language = ?1", [name])?;
                delete_lineages(&tx)?;
                tx.execute(
                    "UPDATE languages SET data = ?2 WHERE name = ?1",
                    params![name, data.as_slice()],
                )?;
            }
        }
    }
    tx.commit()?;
    Ok(())
}

impl Store for SqliteStore {
    fn blob_defs(&self, blob: &[u8], language: &str) -> Result<Option<FileDefs>, StoreError> {
        let norm_version: Option<u32> = self
            .conn
            .query_row(
                "SELECT norm_version FROM blobs WHERE blob = ?1 AND language = ?2",
                params![blob, language],
                |r| r.get(0),
            )
            .optional()
            .map_err(read_err)?;
        let Some(norm_version) = norm_version else {
            return Ok(None);
        };
        let mut stmt = self.conn.prepare(
            "SELECT name, kind, parent, start_byte, end_byte, start_line, end_line, partial, shape, skeleton, tree, size
             FROM defs WHERE blob = ?1 AND language = ?2 ORDER BY idx",
        )?;
        let rows = stmt.query_map(params![blob, language], |r| {
            Ok((
                Definition {
                    name: r.get(0)?,
                    kind: r.get(1)?,
                    parent: r.get(2)?,
                    start_byte: r.get(3)?,
                    end_byte: r.get(4)?,
                    start_line: r.get(5)?,
                    end_line: r.get(6)?,
                    partial: r.get::<_, i64>(7)? != 0,
                    shape: Hash([0; 32]),
                    skeleton: Hash([0; 32]),
                    tree: Hash([0; 32]),
                    size: r.get(11)?,
                },
                r.get::<_, Vec<u8>>(8)?,
                r.get::<_, Vec<u8>>(9)?,
                r.get::<_, Vec<u8>>(10)?,
            ))
        })?;
        let mut defs = Vec::new();
        for row in rows {
            let (mut def, shape, skeleton, tree) = row.map_err(read_err)?;
            def.shape = to_hash(&shape)?;
            def.skeleton = to_hash(&skeleton)?;
            def.tree = to_hash(&tree)?;
            defs.push(def);
        }
        Ok(Some(FileDefs {
            language: language.to_string(),
            norm_version,
            defs,
        }))
    }

    fn put_blob_defs(&mut self, entries: &[(Vec<u8>, FileDefs)]) -> Result<(), StoreError> {
        let tx = Transaction::new(&mut self.conn, TransactionBehavior::Immediate)?;
        {
            let mut blob_stmt = tx.prepare(
                "INSERT OR IGNORE INTO blobs (blob, language, norm_version) VALUES (?1, ?2, ?3)",
            )?;
            let mut def_stmt = tx.prepare(
                "INSERT INTO defs (blob, language, idx, name, kind, parent, start_byte, end_byte,
                                   start_line, end_line, partial, shape, skeleton, tree, size)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            )?;
            for (blob, fd) in entries {
                let inserted = blob_stmt.execute(params![blob, fd.language, fd.norm_version])?;
                if inserted == 0 {
                    continue;
                }
                for (idx, d) in fd.defs.iter().enumerate() {
                    def_stmt.execute(params![
                        blob,
                        fd.language,
                        idx as i64,
                        d.name,
                        d.kind,
                        d.parent,
                        d.start_byte,
                        d.end_byte,
                        d.start_line,
                        d.end_line,
                        d.partial,
                        d.shape.0.as_slice(),
                        d.skeleton.0.as_slice(),
                        d.tree.0.as_slice(),
                        d.size,
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn defs_like(
        &self,
        tree: &Hash,
        kind: &str,
        module: bool,
        name: Option<&str>,
    ) -> Result<Vec<Holder>, StoreError> {
        // Two statements, so that a name is looked up in the index on (tree, kind,
        // name) and not filtered out of every row of the tree.
        let holder = |r: &rusqlite::Row| {
            Ok(Holder {
                blob: r.get(0)?,
                language: r.get(1)?,
                index: r.get(2)?,
                name: r.get(3)?,
            })
        };
        let rows = match name {
            Some(name) => self
                .conn
                .prepare_cached(
                    "SELECT blob, language, idx, name FROM defs
                     WHERE tree = ?1 AND kind = ?2 AND name = ?3 AND (idx = 0) = ?4
                     ORDER BY blob, language, idx",
                )?
                .query_map(params![tree.0.as_slice(), kind, name, module], holder)?
                .collect::<Result<Vec<_>, _>>(),
            None => self
                .conn
                .prepare_cached(
                    "SELECT blob, language, idx, name FROM defs
                     WHERE tree = ?1 AND kind = ?2 AND (idx = 0) = ?3
                     ORDER BY blob, language, idx",
                )?
                .query_map(params![tree.0.as_slice(), kind, module], holder)?
                .collect::<Result<Vec<_>, _>>(),
        };
        rows.map_err(read_err)
    }
}

fn to_hash(bytes: &[u8]) -> Result<Hash, StoreError> {
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| StoreError::Corrupt(format!("hash of {} bytes", bytes.len())))?;
    Ok(Hash(arr))
}
