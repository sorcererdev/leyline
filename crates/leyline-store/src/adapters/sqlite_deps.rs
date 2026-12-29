//! The dependency cache in its own SQLite file beside the store, so that nothing that
//! rebuilds the store costs an indexer run.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

use crate::adapters::sqlite::{BUSY_TIMEOUT, enable_wal, probe, read_err, remove_store_files};
use crate::{DEPS_SCHEMA_VERSION, DepsKey, DepsStore, Oid, StoreError, StoreState};

/// Stamped into every dependency file (`PRAGMA application_id`, "MJDP"): not the
/// store's, so neither file is taken for the other.
const APPLICATION_ID: u32 = 0x4D4A_4450;

const SCHEMA: &str = "
CREATE TABLE positions (
    tree BLOB NOT NULL,
    language TEXT NOT NULL,
    indexer TEXT NOT NULL,
    version TEXT NOT NULL,
    mode TEXT NOT NULL,
    config BLOB NOT NULL,
    bytes BLOB NOT NULL,
    PRIMARY KEY (tree, language, indexer, version, mode, config)
) WITHOUT ROWID;
CREATE TABLE failures (
    tree BLOB NOT NULL,
    language TEXT NOT NULL,
    indexer TEXT NOT NULL,
    version TEXT NOT NULL,
    mode TEXT NOT NULL,
    config BLOB NOT NULL,
    bytes BLOB NOT NULL,
    PRIMARY KEY (tree, language, indexer, version, mode, config)
) WITHOUT ROWID;
CREATE TABLE places (
    tree BLOB NOT NULL,
    language TEXT NOT NULL,
    indexer TEXT NOT NULL,
    version TEXT NOT NULL,
    mode TEXT NOT NULL,
    config BLOB NOT NULL,
    derived BLOB NOT NULL,
    bytes BLOB NOT NULL,
    PRIMARY KEY (tree, language, indexer, version, mode, config)
) WITHOUT ROWID;
";

/// The condition that picks a key's row in any table, its parameters numbered from 1.
const KEY_IS: &str = "tree = ?1 AND language = ?2 AND indexer = ?3 AND version = ?4
                      AND mode = ?5 AND config = ?6";

/// The dependency cache as a SQLite file.
pub struct SqliteDepsStore {
    conn: Connection,
    /// The file's name, without its directory.
    name: String,
}

impl SqliteDepsStore {
    /// `store_path` is the lineage store's file; this one is beside it with the extension
    /// `deps.db`.
    pub fn path_beside(store_path: &Path) -> PathBuf {
        store_path.with_extension("deps.db")
    }

    /// What is at `path`, without creating or changing anything, as
    /// [`SqliteStore::probe`](crate::SqliteStore::probe) says it for the store.
    pub fn probe(path: &Path) -> StoreState {
        probe(path, APPLICATION_ID)
    }

    /// Opens or creates the file, creating parent directories. A file with another
    /// schema version is deleted and created again. A database that is not recognisably
    /// a dependency file (by `application_id`) is never deleted: it is an error.
    pub fn open(path: &Path) -> Result<SqliteDepsStore, StoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        if !is_current(&conn, path)? {
            drop(conn);
            remove_store_files(path)?;
            conn = Connection::open(path)?;
            conn.busy_timeout(BUSY_TIMEOUT)?;
        }
        enable_wal(&conn)?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let tx = rusqlite::Transaction::new(&mut conn, rusqlite::TransactionBehavior::Immediate)?;
        let tables: i64 = tx.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
        if tables == 0 {
            tx.execute_batch(SCHEMA)?;
            tx.pragma_update(None, "application_id", APPLICATION_ID)?;
            tx.pragma_update(None, "user_version", DEPS_SCHEMA_VERSION)?;
        }
        tx.commit()?;
        Ok(SqliteDepsStore {
            conn,
            name: file_name(path),
        })
    }
}

/// `path`'s last component, or the whole of it when it has none.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(|| path.display().to_string(), |n| n.display().to_string())
}

/// Whether the existing file can be used as is. `Ok(false)` means it is a dependency
/// file of another version and may be recreated; a foreign database is an error.
fn is_current(conn: &Connection, path: &Path) -> Result<bool, StoreError> {
    let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))?;
    let app_id: u32 = conn.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    if app_id != APPLICATION_ID {
        if tables == 0 && app_id == 0 {
            return Ok(true); // brand new or empty; `open` creates the schema
        }
        // By its name alone: the reason reaches output that must not hold a path.
        return Err(StoreError::Foreign(file_name(path)));
    }
    let version: u32 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    Ok(version == DEPS_SCHEMA_VERSION)
}

/// Reads the bytes of `key`'s row in `table`, if it has one.
fn bytes_of(conn: &Connection, table: &str, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
    conn.query_row(
        &format!("SELECT bytes FROM {table} WHERE {KEY_IS}"),
        params![
            key.tree.0,
            key.language,
            key.indexer,
            key.version,
            key.mode,
            key.config.as_slice()
        ],
        |r| r.get(0),
    )
    .optional()
    .map_err(read_err)
}

impl DepsStore for SqliteDepsStore {
    fn positions(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
        bytes_of(&self.conn, "positions", key)
    }

    fn file_name(&self) -> String {
        self.name.clone()
    }

    fn put_positions(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT OR IGNORE INTO positions (tree, language, indexer, version, mode, config, bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                key.tree.0,
                key.language,
                key.indexer,
                key.version,
                key.mode,
                key.config.as_slice(),
                bytes
            ],
        )?;
        tx.execute(
            &format!("DELETE FROM failures WHERE {KEY_IS}"),
            params![
                key.tree.0,
                key.language,
                key.indexer,
                key.version,
                key.mode,
                key.config.as_slice()
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn failure(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
        bytes_of(&self.conn, "failures", key)
    }

    fn put_failure(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO failures (tree, language, indexer, version, mode, config, bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                key.tree.0,
                key.language,
                key.indexer,
                key.version,
                key.mode,
                key.config.as_slice(),
                bytes
            ],
        )?;
        Ok(())
    }

    fn places(&self, key: &DepsKey, derived: &[u8; 32]) -> Result<Option<Vec<u8>>, StoreError> {
        self.conn
            .query_row(
                &format!("SELECT bytes FROM places WHERE {KEY_IS} AND derived = ?7"),
                params![
                    key.tree.0,
                    key.language,
                    key.indexer,
                    key.version,
                    key.mode,
                    key.config.as_slice(),
                    derived.as_slice()
                ],
                |r| r.get(0),
            )
            .optional()
            .map_err(read_err)
    }

    fn put_places(
        &mut self,
        key: &DepsKey,
        derived: &[u8; 32],
        bytes: &[u8],
    ) -> Result<(), StoreError> {
        self.conn.execute(
            "INSERT OR REPLACE INTO places
             (tree, language, indexer, version, mode, config, derived, bytes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                key.tree.0,
                key.language,
                key.indexer,
                key.version,
                key.mode,
                key.config.as_slice(),
                derived.as_slice(),
                bytes
            ],
        )?;
        Ok(())
    }

    fn forget_failures(&mut self, tree: &Oid, language: &str) -> Result<u64, StoreError> {
        let removed = self.conn.execute(
            "DELETE FROM failures WHERE tree = ?1 AND language = ?2",
            params![tree.0, language],
        )?;
        Ok(removed as u64)
    }
}
