//! What a file is, as `montjoie doctor` reports it: looked at without opening it for
//! writing, and without creating anything beside it.

use std::path::{Path, PathBuf};

use sorcerer_leyline_store::{
    DEPS_SCHEMA_VERSION, SCHEMA_VERSION, SqliteDepsStore, SqliteStore, StoreState,
};

/// Every entry of `dir`, by name, with its length and modification time.
fn listing(dir: &Path) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let m = e.metadata().unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                m.len(),
                m.modified().unwrap(),
            )
        })
        .collect();
    out.sort();
    out
}

fn store_at(dir: &Path) -> PathBuf {
    dir.join("store.db")
}

#[test]
fn nothing_there_is_absent_and_nothing_is_created() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sub").join("store.db");
    assert_eq!(SqliteStore::probe(&path), StoreState::Absent);
    assert_eq!(SqliteDepsStore::probe(&path), StoreState::Absent);
    assert!(listing(dir.path()).is_empty());
}

#[test]
fn each_file_is_its_own_kind_at_its_schema() {
    let dir = tempfile::tempdir().unwrap();
    let store = store_at(dir.path());
    let deps = SqliteDepsStore::path_beside(&store);
    drop(SqliteStore::open(&store, &[]).unwrap());
    drop(SqliteDepsStore::open(&deps).unwrap());
    let before = listing(dir.path());
    assert_eq!(
        SqliteStore::probe(&store),
        StoreState::Schema(SCHEMA_VERSION)
    );
    assert_eq!(
        SqliteDepsStore::probe(&deps),
        StoreState::Schema(DEPS_SCHEMA_VERSION)
    );
    // Neither is taken for the other.
    assert_eq!(SqliteStore::probe(&deps), StoreState::Foreign);
    assert_eq!(SqliteDepsStore::probe(&store), StoreState::Foreign);
    assert_eq!(listing(dir.path()), before);
}

#[test]
fn a_store_in_use_is_read_and_nothing_is_added_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let store = store_at(dir.path());
    // Held open: its write-ahead log and shared memory are beside it.
    let open = SqliteStore::open(&store, &[]).unwrap();
    let before: Vec<String> = listing(dir.path()).into_iter().map(|e| e.0).collect();
    assert_eq!(
        SqliteStore::probe(&store),
        StoreState::Schema(SCHEMA_VERSION)
    );
    let after: Vec<String> = listing(dir.path()).into_iter().map(|e| e.0).collect();
    assert_eq!(after, before);
    drop(open);
}

#[test]
fn another_schema_version_is_named() {
    let dir = tempfile::tempdir().unwrap();
    let deps = dir.path().join("d.db");
    drop(SqliteDepsStore::open(&deps).unwrap());
    // `user_version` is the four bytes at offset 60 of the header.
    let mut bytes = std::fs::read(&deps).unwrap();
    bytes[60..64].copy_from_slice(&7u32.to_be_bytes());
    std::fs::write(&deps, bytes).unwrap();
    assert_eq!(SqliteDepsStore::probe(&deps), StoreState::Schema(7));
}

#[test]
fn an_empty_file_is_schema_0() {
    // What `open` takes for a new file and sets up.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.db");
    std::fs::write(&path, "").unwrap();
    assert_eq!(SqliteStore::probe(&path), StoreState::Schema(0));
    assert_eq!(SqliteDepsStore::probe(&path), StoreState::Schema(0));
}

#[test]
fn what_is_not_a_store_is_foreign() {
    let dir = tempfile::tempdir().unwrap();
    let text = dir.path().join("text.db");
    std::fs::write(
        &text,
        "hello, this is not a database at all, not even close\n",
    )
    .unwrap();
    let a_dir = dir.path().join("dir.db");
    std::fs::create_dir(&a_dir).unwrap();
    let short = dir.path().join("short.db");
    std::fs::write(&short, "SQLite format 3\0").unwrap();
    for path in [&text, &a_dir, &short] {
        assert_eq!(SqliteStore::probe(path), StoreState::Foreign, "{path:?}");
        assert_eq!(
            SqliteDepsStore::probe(path),
            StoreState::Foreign,
            "{path:?}"
        );
    }
}

#[test]
fn the_states_are_written_as_doctor_says_them() {
    assert_eq!(StoreState::Absent.to_string(), "absent");
    assert_eq!(StoreState::Schema(6).to_string(), "schema 6");
    assert_eq!(StoreState::Foreign.to_string(), "not a Montjoie store");
}
