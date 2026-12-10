//! The dependency file: what an indexer said about a tree, by every field of its key.

use std::path::Path;

use sorcerer_leyline_store::{
    DEPS_SCHEMA_VERSION, DepsKey, DepsStore, Oid, SqliteDepsStore, StoreError,
};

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
    conn.pragma_update(None, "user_version", 1).unwrap();
    drop(conn);
    let mut deps = SqliteDepsStore::open(&path).unwrap();
    assert_eq!(deps.positions(&key()).unwrap(), None);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let version: u32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, 3);
    assert_eq!(DEPS_SCHEMA_VERSION, 3);
    drop(conn);
    deps.put_positions(&key(), b"again").unwrap();
    assert_eq!(deps.positions(&key()).unwrap(), Some(b"again".to_vec()));
}

#[test]
fn a_file_of_version_2_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.db");
    let mut deps = SqliteDepsStore::open(&path).unwrap();
    deps.put_positions(&key(), b"bytes").unwrap();
    deps.put_places(&key(), &[1; 32], b"table").unwrap();
    drop(deps);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", 2).unwrap();
    drop(conn);
    let mut deps = SqliteDepsStore::open(&path).unwrap();
    assert_eq!(deps.positions(&key()).unwrap(), None);
    assert_eq!(deps.places(&key(), &[1; 32]).unwrap(), None);
    deps.put_places(&key(), &[1; 32], b"again").unwrap();
    assert_eq!(
        deps.places(&key(), &[1; 32]).unwrap(),
        Some(b"again".to_vec())
    );
}

#[test]
fn a_table_round_trips_under_its_key_and_derived() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.db");
    let mut deps = SqliteDepsStore::open(&path).unwrap();
    assert_eq!(deps.places(&key(), &[1; 32]).unwrap(), None);
    deps.put_places(&key(), &[1; 32], b"table").unwrap();
    assert_eq!(
        deps.places(&key(), &[1; 32]).unwrap(),
        Some(b"table".to_vec())
    );
    // Another `derived` for the same key finds nothing; another key neither.
    assert_eq!(deps.places(&key(), &[2; 32]).unwrap(), None);
    let other = DepsKey {
        config: [4; 32],
        ..key()
    };
    assert_eq!(deps.places(&other, &[1; 32]).unwrap(), None);
    // A table is not what the index says.
    assert_eq!(deps.positions(&key()).unwrap(), None);
    drop(deps);
    let deps = SqliteDepsStore::open(&path).unwrap();
    assert_eq!(
        deps.places(&key(), &[1; 32]).unwrap(),
        Some(b"table".to_vec())
    );
}

#[test]
fn the_last_table_of_a_key_is_kept_whatever_its_derived() {
    let dir = tempfile::tempdir().unwrap();
    let mut deps = SqliteDepsStore::open(&dir.path().join("d.db")).unwrap();
    deps.put_places(&key(), &[1; 32], b"first").unwrap();
    deps.put_places(&key(), &[1; 32], b"second").unwrap();
    assert_eq!(
        deps.places(&key(), &[1; 32]).unwrap(),
        Some(b"second".to_vec())
    );
    deps.put_places(&key(), &[2; 32], b"third").unwrap();
    assert_eq!(deps.places(&key(), &[1; 32]).unwrap(), None);
    assert_eq!(
        deps.places(&key(), &[2; 32]).unwrap(),
        Some(b"third".to_vec())
    );
}

#[test]
fn a_failure_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("d.db");
    let mut deps = SqliteDepsStore::open(&path).unwrap();
    assert_eq!(deps.failure(&key()).unwrap(), None);
    deps.put_failure(&key(), b"failed").unwrap();
    assert_eq!(deps.failure(&key()).unwrap(), Some(b"failed".to_vec()));
    // A failure is not what the index says.
    assert_eq!(deps.positions(&key()).unwrap(), None);
    drop(deps);
    let deps = SqliteDepsStore::open(&path).unwrap();
    assert_eq!(deps.failure(&key()).unwrap(), Some(b"failed".to_vec()));
}

#[test]
fn the_last_failure_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut deps = SqliteDepsStore::open(&dir.path().join("d.db")).unwrap();
    deps.put_failure(&key(), b"first").unwrap();
    deps.put_failure(&key(), b"second").unwrap();
    assert_eq!(deps.failure(&key()).unwrap(), Some(b"second".to_vec()));
}

#[test]
fn forgetting_failures_takes_every_key_of_the_tree_and_language() {
    let dir = tempfile::tempdir().unwrap();
    let mut deps = SqliteDepsStore::open(&dir.path().join("d.db")).unwrap();
    let same: Vec<DepsKey> = vec![
        key(),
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
    let other_tree = DepsKey {
        tree: Oid(vec![8; 20]),
        ..key()
    };
    let other_language = DepsKey {
        language: "other".to_string(),
        ..key()
    };
    // What an index said is not a failure.
    deps.put_positions(&key(), b"index").unwrap();
    for k in same.iter().chain([&other_tree, &other_language]) {
        deps.put_failure(k, b"failed").unwrap();
    }
    assert_eq!(deps.forget_failures(&key().tree, "python").unwrap(), 5);
    for (i, k) in same.iter().enumerate() {
        assert_eq!(deps.failure(k).unwrap(), None, "key {i}");
    }
    assert_eq!(deps.failure(&other_tree).unwrap(), Some(b"failed".to_vec()));
    assert_eq!(
        deps.failure(&other_language).unwrap(),
        Some(b"failed".to_vec())
    );
    assert_eq!(deps.positions(&key()).unwrap(), Some(b"index".to_vec()));
    assert_eq!(deps.forget_failures(&key().tree, "python").unwrap(), 0);
}

#[test]
fn storing_positions_removes_the_keys_failure() {
    let dir = tempfile::tempdir().unwrap();
    let mut deps = SqliteDepsStore::open(&dir.path().join("d.db")).unwrap();
    let other = DepsKey {
        config: [4; 32],
        ..key()
    };
    deps.put_failure(&key(), b"failed").unwrap();
    deps.put_failure(&other, b"failed").unwrap();
    deps.put_positions(&key(), b"bytes").unwrap();
    assert_eq!(deps.failure(&key()).unwrap(), None);
    assert_eq!(deps.positions(&key()).unwrap(), Some(b"bytes".to_vec()));
    assert_eq!(deps.failure(&other).unwrap(), Some(b"failed".to_vec()));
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
    sorcerer_leyline_store::SqliteStore::open(&store, &[]).unwrap();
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
