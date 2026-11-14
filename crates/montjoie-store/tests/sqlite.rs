use montjoie_lang::{Definition, FileDefs, Hash};
use montjoie_store::{SqliteStore, Store};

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

const PY: &[(&str, u32)] = &[("python", 1)];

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
    let mut store =
        SqliteStore::open(&dir.path().join("s.db"), &[("haskell", 1), ("python", 1)]).unwrap();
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
    let mut store = SqliteStore::open(&path, &[("python", 1)]).unwrap();
    store
        .put_blob_defs(&[(b"b".to_vec(), file_defs("python"))])
        .unwrap();
    drop(store);
    let store = SqliteStore::open(&path, &[("python", 2)]).unwrap();
    assert_eq!(store.blob_defs(b"b", "python").unwrap(), None);
}

#[test]
fn a_new_language_does_not_rebuild() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let fd = file_defs("python");
    let mut store = SqliteStore::open(&path, &[("python", 1)]).unwrap();
    store.put_blob_defs(&[(b"b".to_vec(), fd.clone())]).unwrap();
    drop(store);
    let store = SqliteStore::open(&path, &[("haskell", 1), ("python", 1)]).unwrap();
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
