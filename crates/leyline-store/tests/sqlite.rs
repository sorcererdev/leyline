use sorcerer_leyline_lang::{Definition, FileDefs, Hash};
use sorcerer_leyline_store::{Holder, SqliteStore, Store};

fn def(name: &str, parent: Option<u32>, partial: bool, seed: u8) -> Definition {
    Definition {
        name: name.to_string(),
        kind: "function".to_string(),
        parent,
        start_byte: 1,
        end_byte: 40 + seed as u32,
        start_line: 2,
        end_line: 9,
        partial,
        shape: Hash([seed; 32]),
        skeleton: Hash([seed.wrapping_add(100); 32]),
        tree: Hash([seed.wrapping_add(200); 32]),
        size: 7 + seed as u32,
    }
}

fn file_defs(language: &str) -> FileDefs {
    FileDefs {
        language: language.to_string(),
        norm_version: 1,
        defs: vec![
            def("", None, false, 1),
            def("f", Some(0), true, 2),
            def("g", Some(0), false, 3),
        ],
    }
}

const PY: &[(&str, u32, [u8; 32])] = &[("python", 1, [0; 32])];

#[test]
fn round_trips_a_blob() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().join("s.db"), PY).unwrap();
    let fd = file_defs("python");
    store
        .put_blob_defs(&[(b"blob1".to_vec(), fd.clone())])
        .unwrap();
    assert_eq!(store.blob_defs(b"blob1", "python").unwrap(), Some(fd));
}

#[test]
fn a_missing_blob_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let store = SqliteStore::open(&dir.path().join("s.db"), PY).unwrap();
    assert_eq!(store.blob_defs(b"nope", "python").unwrap(), None);
}

#[test]
fn the_same_blob_under_two_languages_is_two_entries() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = SqliteStore::open(
        &dir.path().join("s.db"),
        &[("haskell", 1, [0; 32]), ("python", 1, [0; 32])],
    )
    .unwrap();
    let (py, hs) = (file_defs("python"), file_defs("haskell"));
    store
        .put_blob_defs(&[(b"b".to_vec(), py.clone()), (b"b".to_vec(), hs.clone())])
        .unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), Some(py));
    assert_eq!(store.blob_defs(b"b", "haskell").unwrap(), Some(hs));
}

#[test]
fn putting_twice_is_a_no_op() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let mut store = SqliteStore::open(&path, PY).unwrap();
    let fd = file_defs("python");
    store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
    store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), Some(fd));
    drop(store);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let blobs: i64 = conn
        .query_row("SELECT count(*) FROM blobs", [], |r| r.get(0))
        .unwrap();
    let defs: i64 = conn
        .query_row("SELECT count(*) FROM defs", [], |r| r.get(0))
        .unwrap();
    assert_eq!((blobs, defs), (1, 3));
}

#[test]
fn data_survives_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let fd = file_defs("python");
    let mut store = SqliteStore::open(&path, PY).unwrap();
    store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
    drop(store);
    let store = SqliteStore::open(&path, PY).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), Some(fd));
}

#[test]
fn open_creates_parent_directories() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a").join("b").join("store.db");
    SqliteStore::open(&path, PY).unwrap();
    assert!(path.exists());
}

#[test]
fn a_schema_mismatch_rebuilds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let mut store = SqliteStore::open(&path, PY).unwrap();
    store
        .put_blob_defs(&[(b"b".to_vec(), file_defs("python"))])
        .unwrap();
    drop(store);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", 999).unwrap();
    drop(conn);
    let store = SqliteStore::open(&path, PY).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), None);
}

#[test]
fn a_normalization_version_change_rebuilds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let mut store = SqliteStore::open(&path, &[("python", 1, [0; 32])]).unwrap();
    store
        .put_blob_defs(&[(b"b".to_vec(), file_defs("python"))])
        .unwrap();
    drop(store);
    let store = SqliteStore::open(&path, &[("python", 2, [0; 32])]).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), None);
}

/// A language's data files changed, with no new normalisation version: the definitions
/// extracted under the old files go, the other languages' stay, and the definitions
/// extracted next are kept.
#[test]
fn a_changed_data_fingerprint_drops_that_languages_definitions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let (py, hs) = (file_defs("python"), file_defs("haskell"));
    let before: &[(&str, u32, [u8; 32])] = &[("haskell", 1, [7; 32]), ("python", 1, [1; 32])];
    let after: &[(&str, u32, [u8; 32])] = &[("haskell", 1, [7; 32]), ("python", 1, [2; 32])];
    let mut store = SqliteStore::open(&path, before).unwrap();
    store
        .put_blob_defs(&[(b"b".to_vec(), py.clone()), (b"b".to_vec(), hs.clone())])
        .unwrap();
    drop(store);
    let mut store = SqliteStore::open(&path, after).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), None);
    assert_eq!(store.blob_defs(b"b", "haskell").unwrap(), Some(hs.clone()));
    assert_eq!(
        store
            .defs_like(&py.defs[1].tree, "function", false, None)
            .unwrap()
            .iter()
            .map(|h| h.language.as_str())
            .collect::<Vec<_>>(),
        ["haskell"]
    );
    // What is extracted now is extracted under the new files, and stays.
    store.put_blob_defs(&[(b"b".to_vec(), py.clone())]).unwrap();
    drop(store);
    let store = SqliteStore::open(&path, after).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), Some(py));
    // And going back to the old files drops it again: the store records one fingerprint.
    drop(store);
    let store = SqliteStore::open(&path, before).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), None);
    assert_eq!(store.blob_defs(b"b", "haskell").unwrap(), Some(hs));
}

/// The same data files: nothing goes, however often the store is opened.
#[test]
fn an_unchanged_data_fingerprint_keeps_the_definitions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let fd = file_defs("python");
    let langs: &[(&str, u32, [u8; 32])] = &[("python", 1, [9; 32])];
    let mut store = SqliteStore::open(&path, langs).unwrap();
    store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
    drop(store);
    for _ in 0..2 {
        let store = SqliteStore::open(&path, langs).unwrap();
        assert_eq!(store.blob_defs(b"b", "python").unwrap(), Some(fd.clone()));
    }
}

#[test]
fn a_new_language_does_not_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let fd = file_defs("python");
    let mut store = SqliteStore::open(&path, &[("python", 1, [0; 32])]).unwrap();
    store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
    drop(store);
    let store =
        SqliteStore::open(&path, &[("haskell", 1, [0; 32]), ("python", 1, [0; 32])]).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), Some(fd));
}

#[test]
fn a_foreign_file_is_an_error_and_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    std::fs::write(
        &path,
        b"this is not a database, just some text padding it out to look real",
    )
    .unwrap();
    assert!(SqliteStore::open(&path, PY).is_err());
    assert!(path.exists());
    let other = dir.path().join("other.db");
    let conn = rusqlite::Connection::open(&other).unwrap();
    conn.execute_batch("CREATE TABLE t (x); INSERT INTO t VALUES (1);")
        .unwrap();
    drop(conn);
    assert!(SqliteStore::open(&other, PY).is_err());
    let conn = rusqlite::Connection::open(&other).unwrap();
    let n: i64 = conn
        .query_row("SELECT count(*) FROM t", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 1);
}

const APPLICATION_ID: i64 = 0x4D4A_4F59;

#[test]
fn concurrent_first_opens_both_succeed() {
    for round in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.db");
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
        let handles: Vec<_> = (0..2)
            .map(|_| {
                let (path, barrier) = (path.clone(), barrier.clone());
                std::thread::spawn(move || {
                    barrier.wait();
                    SqliteStore::open(&path, PY)
                })
            })
            .collect();
        let mut stores: Vec<SqliteStore> = handles
            .into_iter()
            .map(|h| {
                h.join()
                    .unwrap()
                    .unwrap_or_else(|e| panic!("round {round}: {e}"))
            })
            .collect();
        let fd = file_defs("python");
        stores[0]
            .put_blob_defs(&[(b"b".to_vec(), fd.clone())])
            .unwrap();
        assert_eq!(stores[1].blob_defs(b"b", "python").unwrap(), Some(fd));
    }
}

#[test]
fn an_old_store_with_other_tables_is_rebuilt_not_foreign() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "application_id", APPLICATION_ID)
        .unwrap();
    conn.pragma_update(None, "user_version", 999).unwrap();
    conn.execute_batch("CREATE TABLE renamed_in_some_future_schema (x);")
        .unwrap();
    drop(conn);
    let mut store = SqliteStore::open(&path, PY).unwrap();
    store
        .put_blob_defs(&[(b"b".to_vec(), file_defs("python"))])
        .unwrap();
}

#[test]
fn an_old_store_with_no_tables_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "application_id", APPLICATION_ID)
        .unwrap();
    conn.pragma_update(None, "user_version", 999).unwrap();
    drop(conn);
    let mut store = SqliteStore::open(&path, PY).unwrap();
    let fd = file_defs("python");
    store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), Some(fd));
}

#[test]
fn a_store_is_usable_after_a_rebuild_and_old_wal_files_are_gone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let mut store = SqliteStore::open(&path, &[("python", 1, [0; 32])]).unwrap();
    store
        .put_blob_defs(&[(b"old".to_vec(), file_defs("python"))])
        .unwrap();
    drop(store);
    // Leave stale side files as a crashed process would.
    let wal = dir.path().join("s.db-wal");
    let shm = dir.path().join("s.db-shm");
    std::fs::write(&wal, b"stale").unwrap();
    std::fs::write(&shm, b"stale").unwrap();
    let mut store = SqliteStore::open(&path, &[("python", 2, [0; 32])]).unwrap();
    assert_eq!(store.blob_defs(b"old", "python").unwrap(), None);
    let mut fd = file_defs("python");
    fd.norm_version = 2;
    store
        .put_blob_defs(&[(b"new".to_vec(), fd.clone())])
        .unwrap();
    assert_eq!(store.blob_defs(b"new", "python").unwrap(), Some(fd));
    drop(store);
    assert!(!wal.exists() || std::fs::read(&wal).unwrap() != b"stale");
    assert!(!shm.exists() || std::fs::read(&shm).unwrap() != b"stale");
}

#[test]
fn extreme_offsets_and_norm_versions_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().join("s.db"), &[("python", 7, [0; 32])]).unwrap();
    let mut fd = file_defs("python");
    fd.norm_version = 7;
    fd.defs[1].start_byte = u32::MAX;
    fd.defs[1].end_byte = u32::MAX;
    fd.defs[2].start_line = u32::MAX;
    store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), Some(fd));
}

const CURE: &str = "; the store is a cache: delete it, or pass --store";

/// A store holding one blob, then `sql` run on it directly.
fn tampered(sql: &str) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let mut store = SqliteStore::open(&path, PY).unwrap();
    store
        .put_blob_defs(&[(b"b".to_vec(), file_defs("python"))])
        .unwrap();
    drop(store);
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch(sql).unwrap();
    drop(conn);
    (dir, path)
}

#[test]
fn unreadable_bookkeeping_in_our_store_rebuilds_it() {
    for sql in [
        "UPDATE languages SET norm_version = 'one'",
        "UPDATE languages SET norm_version = -1",
        "UPDATE languages SET norm_version = 1.5",
        "UPDATE languages SET data = 5",
        "UPDATE languages SET data = 'text'",
        // A fingerprint of another length is another fingerprint.
        "UPDATE languages SET data = x'01'",
        "DROP TABLE languages",
    ] {
        let (_dir, path) = tampered(sql);
        let mut store = SqliteStore::open(&path, PY).unwrap_or_else(|e| panic!("{sql}: {e}"));
        assert_eq!(store.blob_defs(b"b", "python").unwrap(), None, "{sql}");
        let fd = file_defs("python");
        store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
        assert_eq!(store.blob_defs(b"b", "python").unwrap(), Some(fd), "{sql}");
    }
}

#[test]
fn an_invalid_stored_row_is_an_error_that_names_the_cure() {
    for sql in [
        "UPDATE defs SET shape = x'0102'",
        "UPDATE defs SET skeleton = 'not a hash'",
        "UPDATE defs SET start_line = 'one'",
        "UPDATE defs SET end_byte = -5",
        "UPDATE blobs SET norm_version = 'one'",
    ] {
        let (_dir, path) = tampered(sql);
        let store = SqliteStore::open(&path, PY).unwrap();
        let err = store.blob_defs(b"b", "python").expect_err(sql).to_string();
        assert!(err.ends_with(CURE), "{sql}: {err}");
    }
}

#[test]
fn the_store_round_trips_tree_and_size() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = SqliteStore::open(&dir.path().join("s.db"), PY).unwrap();
    let fd = file_defs("python");
    store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
    let back = store.blob_defs(b"b", "python").unwrap().unwrap();
    assert_eq!(back.defs[1].tree, Hash([202; 32]));
    assert_eq!(back.defs[1].size, 9);
    assert_eq!(back, fd);
}

#[test]
fn defs_like_finds_the_holders_asked_for_in_a_fixed_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = SqliteStore::open(
        &dir.path().join("s.db"),
        &[("python", 1, [0; 32]), ("haskell", 1, [0; 32])],
    )
    .unwrap();
    // `g` (seed 3) has tree [203; 32]; a second `g` in the same blob is a later index,
    // and one of another kind and a module with the same tree are other answers.
    let mut twice = file_defs("python");
    twice.defs.push(def("g#2", Some(0), false, 3));
    let mut class = def("G", Some(0), false, 3);
    class.kind = "class".to_string();
    twice.defs.push(class);
    let mut same_as_module = file_defs("python");
    same_as_module.defs[0].tree = Hash([203; 32]);
    same_as_module.defs[0].kind = "function".to_string();
    store
        .put_blob_defs(&[
            (b"z".to_vec(), file_defs("python")),
            (b"a".to_vec(), twice),
            (b"m".to_vec(), file_defs("haskell")),
            (b"m".to_vec(), file_defs("python")),
            (b"q".to_vec(), same_as_module),
        ])
        .unwrap();
    let tree = Hash([203; 32]);
    let holder = |blob: &[u8], language: &str, index: u32, name: &str| Holder {
        blob: blob.to_vec(),
        language: language.to_string(),
        index,
        name: name.to_string(),
    };
    assert_eq!(
        store.defs_like(&tree, "function", false, None).unwrap(),
        [
            holder(b"a", "python", 2, "g"),
            holder(b"a", "python", 3, "g#2"),
            holder(b"m", "haskell", 2, "g"),
            holder(b"m", "python", 2, "g"),
            holder(b"q", "python", 2, "g"),
            holder(b"z", "python", 2, "g"),
        ]
    );
    assert_eq!(
        store
            .defs_like(&tree, "function", false, Some("g#2"))
            .unwrap(),
        [holder(b"a", "python", 3, "g#2")]
    );
    assert_eq!(
        store.defs_like(&tree, "class", false, None).unwrap(),
        [holder(b"a", "python", 4, "G")]
    );
    assert_eq!(
        store.defs_like(&tree, "function", true, None).unwrap(),
        [holder(b"q", "python", 0, "")]
    );
    assert_eq!(
        store.defs_like(&tree, "function", true, Some("g")).unwrap(),
        []
    );
    assert_eq!(
        store
            .defs_like(&Hash([9; 32]), "function", false, None)
            .unwrap(),
        []
    );
}
