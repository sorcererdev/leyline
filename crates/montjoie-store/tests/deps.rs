//! The dependency file: what an indexer said about a tree, by every field of its key.

use std::path::Path;

use montjoie_store::{DepsKey, DepsStore, Oid, SqliteDepsStore, StoreError};

fn key() -> DepsKey {
    DepsKey {
        tree: Oid(vec![7; 20]),
        language: "python".to_string(),
        indexer: "scip-python".to_string(),
        version: "0.6.8".to_string(),
        mode: "isolated".to_string(),
        config: [3; 32],
    }
}

#[test]
fn put_then_get() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a").join("store.deps.db");
    let mut deps = SqliteDepsStore::open(&path).unwrap();
    assert_eq!(deps.positions(&key()).unwrap(), None);
    deps.put_positions(&key(), b"bytes").unwrap();
    assert_eq!(deps.positions(&key()).unwrap(), Some(b"bytes".to_vec()));
    drop(deps);
    let deps = SqliteDepsStore::open(&path).unwrap();
    assert_eq!(deps.positions(&key()).unwrap(), Some(b"bytes".to_vec()));
}

#[test]
fn the_first_entry_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut deps = SqliteDepsStore::open(&dir.path().join("d.db")).unwrap();
    deps.put_positions(&key(), b"first").unwrap();
    deps.put_positions(&key(), b"second").unwrap();
    assert_eq!(deps.positions(&key()).unwrap(), Some(b"first".to_vec()));
}

#[test]
fn keys_differ_by_every_field() {
    let dir = tempfile::tempdir().unwrap();
    let mut deps = SqliteDepsStore::open(&dir.path().join("d.db")).unwrap();
    let variants: Vec<DepsKey> = vec![
        DepsKey {
            tree: Oid(vec![8; 20]),
            ..key()
        },
        DepsKey {
            language: "other".to_string(),
            ..key()
        },
        DepsKey {
            indexer: "other".to_string(),
            ..key()
        },
        DepsKey {
            version: "0.6.9".to_string(),
            ..key()
        },
        DepsKey {
            mode: "other".to_string(),
            ..key()
        },
        DepsKey {
            config: [4; 32],
            ..key()
        },
    ];
    deps.put_positions(&key(), b"base").unwrap();
    for (i, k) in variants.iter().enumerate() {
        assert_eq!(deps.positions(k).unwrap(), None, "variant {i}");
        deps.put_positions(k, format!("v{i}").as_bytes()).unwrap();
    }
    assert_eq!(deps.positions(&key()).unwrap(), Some(b"base".to_vec()));
    for (i, k) in variants.iter().enumerate() {
        assert_eq!(
            deps.positions(k).unwrap(),
            Some(format!("v{i}").into_bytes()),
            "variant {i}"
        );
    }
}

#[test]
fn a_new_schema_version_recreates_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.db");
    let mut deps = SqliteDepsStore::open(&path).unwrap();
    deps.put_positions(&key(), b"bytes").unwrap();
    drop(deps);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", 999).unwrap();
    drop(conn);
    let mut deps = SqliteDepsStore::open(&path).unwrap();
    assert_eq!(deps.positions(&key()).unwrap(), None);
    deps.put_positions(&key(), b"again").unwrap();
    assert_eq!(deps.positions(&key()).unwrap(), Some(b"again".to_vec()));
}

#[test]
fn a_foreign_database_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let other = dir.path().join("other.db");
    let conn = rusqlite::Connection::open(&other).unwrap();
    conn.execute_batch("CREATE TABLE t (x); INSERT INTO t VALUES (1);")
        .unwrap();
    drop(conn);
    // Named by the file's name alone: the reason reaches output that holds no path.
    assert!(matches!(
        SqliteDepsStore::open(&other),
        Err(StoreError::Foreign(name)) if name == "other.db"
    ));
    let conn = rusqlite::Connection::open(&other).unwrap();
    let n: i64 = conn
        .query_row("SELECT count(*) FROM t", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
    // The lineage store is not a dependency file either.
    let store = dir.path().join("store.db");
    montjoie_store::SqliteStore::open(&store, &[]).unwrap();
    assert!(matches!(
        SqliteDepsStore::open(&store),
        Err(StoreError::Foreign(_))
    ));
}

#[test]
fn the_file_is_named_without_its_directory() {
    let dir = tempfile::tempdir().unwrap();
    let deps = SqliteDepsStore::open(&dir.path().join("x").join("store.deps.db")).unwrap();
    assert_eq!(deps.file_name(), "store.deps.db");
}

#[test]
fn path_beside() {
    assert_eq!(
        SqliteDepsStore::path_beside(Path::new("/x/store.db")),
        Path::new("/x/store.deps.db")
    );
}
