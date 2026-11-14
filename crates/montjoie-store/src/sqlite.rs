use std::path::{Path, PathBuf};

use montjoie_lang::{Definition, FileDefs, Hash};
use rusqlite::{Connection, OptionalExtension, params};

use crate::{SCHEMA_VERSION, Store, StoreError};

const SCHEMA: &str = "
CREATE TABLE languages (
    name TEXT PRIMARY KEY,
    norm_version INTEGER NOT NULL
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
    PRIMARY KEY (blob, language, idx)
) WITHOUT ROWID;
CREATE INDEX defs_by_shape ON defs (shape);
CREATE INDEX defs_by_skeleton ON defs (skeleton);
";

pub struct SqliteStore {
    conn: Connection,
}

impl SqliteStore {
    /// Opens or creates the store, creating parent directories.
    /// `languages` is every registered (name, normalization_version).
    /// If the file's schema version differs, or a language's recorded version differs
    /// from the one given, the file is deleted and recreated. A language with no
    /// recorded version is recorded. A database that is not recognisably a Montjoie
    /// store is never deleted: it is an error.
    pub fn open(path: &Path, languages: &[(&str, u32)]) -> Result<SqliteStore, StoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)?;
        if !is_current(&conn, path, languages)? {
            drop(conn);
            remove_store_files(path)?;
            conn = Connection::open(path)?;
        }
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        init(&mut conn, languages)?;
        Ok(SqliteStore { conn })
    }
}

/// Whether the existing file can be used as is. `Ok(false)` means it is a stale
/// Montjoie store (or empty) and may be rebuilt; a foreign database is an error.
fn is_current(
    conn: &Connection,
    path: &Path,
    languages: &[(&str, u32)],
) -> Result<bool, StoreError> {
    let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    if tables == 0 {
        return Ok(true); // brand new or empty; `init` creates the schema
    }
    let version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let ours: i64 = conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name IN ('languages', 'blobs', 'defs')",
        [],
        |r| r.get(0),
    )?;
    if ours != 3 {
        return Err(StoreError::Foreign(path.display().to_string()));
    }
    if version != SCHEMA_VERSION {
        return Ok(false);
    }
    let mut stmt = conn.prepare("SELECT norm_version FROM languages WHERE name = ?1")?;
    for (name, norm) in languages {
        let recorded: Option<u32> = stmt.query_row([name], |r| r.get(0)).optional()?;
        if recorded.is_some_and(|v| v != *norm) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn remove_store_files(path: &Path) -> Result<(), StoreError> {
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

fn init(conn: &mut Connection, languages: &[(&str, u32)]) -> Result<(), StoreError> {
    let tx = conn.transaction()?;
    let tables: i64 = tx.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    if tables == 0 {
        tx.execute_batch(SCHEMA)?;
        tx.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    for (name, norm) in languages {
        tx.execute(
            "INSERT OR IGNORE INTO languages (name, norm_version) VALUES (?1, ?2)",
            params![name, norm],
        )?;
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
            .optional()?;
        let Some(norm_version) = norm_version else {
            return Ok(None);
        };
        let mut stmt = self.conn.prepare(
            "SELECT name, kind, parent, start_byte, end_byte, start_line, end_line, partial, shape, skeleton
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
                },
                r.get::<_, Vec<u8>>(8)?,
                r.get::<_, Vec<u8>>(9)?,
            ))
        })?;
        let mut defs = Vec::new();
        for row in rows {
            let (mut def, shape, skeleton) = row?;
            def.shape = to_hash(&shape)?;
            def.skeleton = to_hash(&skeleton)?;
            defs.push(def);
        }
        Ok(Some(FileDefs {
            language: language.to_string(),
            norm_version,
            defs,
        }))
    }

    fn put_blob_defs(&mut self, entries: &[(Vec<u8>, FileDefs)]) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        {
            let mut blob_stmt = tx.prepare(
                "INSERT OR IGNORE INTO blobs (blob, language, norm_version) VALUES (?1, ?2, ?3)",
            )?;
            let mut def_stmt = tx.prepare(
                "INSERT INTO defs (blob, language, idx, name, kind, parent, start_byte, end_byte,
                                   start_line, end_line, partial, shape, skeleton)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }
}

fn to_hash(bytes: &[u8]) -> Result<Hash, StoreError> {
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| StoreError::Corrupt(format!("hash of {} bytes", bytes.len())))?;
    Ok(Hash(arr))
}
