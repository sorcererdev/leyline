use sorcerer_leyline_lang::{Definition, FileDefs, Hash};
use sorcerer_leyline_store::{
    CommitRecord, Event, EventKind, FileState, LineageId, LineageStore, Oid, SqliteStore, Store,
    StoreError,
};

const LANGS: &[(&str, u32, [u8; 32])] = &[("lang", 1, [0; 32])];

fn open(dir: &tempfile::TempDir) -> SqliteStore {
    SqliteStore::open(&dir.path().join("s.db"), LANGS).unwrap()
}

fn oid(seed: u8, len: usize) -> Oid {
    Oid((0..len as u8).map(|i| seed.wrapping_add(i)).collect())
}

fn lid(seed: u8) -> LineageId {
    LineageId([seed; 16])
}

fn event(lineage: u8, commit: &Oid, seq: u32, kind: EventKind) -> Event {
    Event {
        lineage: lid(lineage),
        commit: commit.clone(),
        seq,
        kind,
        path: format!("p{lineage}.{seq}"),
        name: format!("n{lineage}.{seq}"),
        from: None,
        renaming: vec![],
        copied_from: None,
        guess: None,
    }
}

fn record(commit: &Oid) -> CommitRecord {
    CommitRecord {
        commit: commit.clone(),
        parents: vec![oid(50, 20), oid(60, 20)],
        missing_parents: false,
        author_time: -1_234_567,
        states: vec![],
        events: vec![],
    }
}

#[test]
fn derive_is_stable_and_separates_its_fields() {
    let c = Oid((0..20).collect());
    let id = LineageId::derive(&c, "src/a.rs", "f");
    // Cross-checked against an independent implementation of BLAKE3 (pure Python).
    assert_eq!(id.to_hex(), "db7a99d4dccd4360faa48fd1b1c6a179");
    assert_eq!(id.short(), "db7a99d4dccd");
    assert_eq!(id, LineageId::derive(&c, "src/a.rs", "f"));
    assert_ne!(
        LineageId::derive(&c, "a", "bc"),
        LineageId::derive(&c, "ab", "c")
    );
    assert_ne!(
        id,
        LineageId::derive(&Oid((1..21).collect()), "src/a.rs", "f")
    );
    // A second, differently written computation: one-shot over the joined bytes.
    let mut bytes = b"lineage\0".to_vec();
    bytes.extend_from_slice(&c.0);
    bytes.extend_from_slice(b"\0src/a.rs\0f");
    assert_eq!(&blake3::hash(&bytes).as_bytes()[..16], &id.0);
}

#[test]
fn a_commit_round_trips() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    store.begin_lineages(&[7; 32]).unwrap();
    let c = oid(1, 20);
    let blob_a = oid(100, 20);
    let blob_b = oid(120, 32);
    let mut rec = record(&c);
    rec.states = vec![
        FileState {
            path: "src/a b\"c\n\u{e9}.x".into(),
            blob: blob_a.clone(),
            lineages: vec![lid(3), lid(1), lid(2), lid(3)],
        },
        FileState {
            path: "z".into(),
            blob: blob_b.clone(),
            lineages: vec![],
        },
    ];
    let mut e0 = event(3, &c, 0, EventKind::Created);
    e0.copied_from = Some(lid(9));
    e0.guess = Some(0.1 + 0.2);
    let mut e1 = event(3, &c, 1, EventKind::Renamed);
    e1.from = Some(("old p\n".into(), "old \"n\"".into()));
    e1.renaming = vec![
        ("a'b".into(), "c\u{1F600}d".into()),
        (String::new(), "\n".into()),
    ];
    e1.guess = Some(0.9999999999999999);
    rec.events = vec![e0.clone(), e1.clone(), event(4, &c, 0, EventKind::Deleted)];
    store.put_commit(&rec).unwrap();

    assert!(store.has_commit(&c).unwrap());
    assert!(!store.has_commit(&oid(2, 20)).unwrap());
    assert_eq!(
        store.commit_parents(&c).unwrap(),
        Some((vec![oid(50, 20), oid(60, 20)], -1_234_567))
    );
    assert_eq!(store.commit_parents(&oid(2, 20)).unwrap(), None);
    assert_eq!(
        store.file_state(&c, "src/a b\"c\n\u{e9}.x").unwrap(),
        Some(rec.states[0].clone())
    );
    assert_eq!(
        store.file_state(&c, "z").unwrap(),
        Some(rec.states[1].clone())
    );
    assert_eq!(store.file_state(&c, "missing").unwrap(), None);
    assert_eq!(store.file_state(&oid(2, 20), "z").unwrap(), None);
    assert_eq!(store.states_of("z", &blob_b).unwrap(), vec![c.clone()]);
    assert_eq!(store.states_of("z", &blob_a).unwrap(), Vec::<Oid>::new());
    assert_eq!(store.events(lid(3)).unwrap(), vec![e0, e1]);
    assert_eq!(store.events(lid(4)).unwrap(), vec![rec.events[2].clone()]);
    assert_eq!(store.events(lid(5)).unwrap(), vec![]);
}

#[test]
fn putting_a_commit_twice_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let c = oid(1, 32);
    let mut rec = record(&c);
    rec.states = vec![FileState {
        path: "p".into(),
        blob: oid(9, 32),
        lineages: vec![lid(1)],
    }];
    rec.events = vec![event(1, &c, 0, EventKind::Created)];
    store.put_commit(&rec).unwrap();
    let mut other = rec.clone();
    other.author_time = 5;
    other.parents = vec![];
    other.states[0].lineages = vec![lid(8)];
    other.events = vec![
        event(1, &c, 0, EventKind::Deleted),
        event(1, &c, 1, EventKind::Moved),
    ];
    store.put_commit(&other).unwrap();
    store.put_commit(&rec).unwrap();
    assert_eq!(store.events(lid(1)).unwrap(), rec.events);
    assert_eq!(
        store.file_state(&c, "p").unwrap(),
        Some(rec.states[0].clone())
    );
    assert_eq!(store.commit_parents(&c).unwrap().unwrap().1, -1_234_567);
    assert_eq!(store.states_of("p", &oid(9, 32)).unwrap(), vec![c]);
}

#[test]
fn a_put_is_all_or_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut writer = open(&dir);
    let reader = open(&dir);
    let c = oid(1, 20);
    let mut rec = record(&c);
    rec.states = vec![FileState {
        path: "p".into(),
        blob: oid(9, 20),
        lineages: vec![lid(1)],
    }];
    rec.events = (0..1000)
        .map(|i| event(1, &c, i, EventKind::BodyChanged))
        .collect();
    let handle = std::thread::spawn(move || {
        writer.put_commit(&rec).unwrap();
    });
    loop {
        let present = reader.has_commit(&c).unwrap();
        let n = reader.events(lid(1)).unwrap().len();
        assert!(n == 0 || n == 1000, "saw {n} events");
        if present {
            assert_eq!(n, 1000);
            assert!(reader.file_state(&c, "p").unwrap().is_some());
            break;
        }
        if handle.is_finished() {
            break;
        }
    }
    handle.join().unwrap();
    assert!(reader.has_commit(&c).unwrap());
    assert_eq!(reader.events(lid(1)).unwrap().len(), 1000);
}

#[test]
fn a_failed_put_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let c = oid(1, 20);
    let mut rec = record(&c);
    // Two events with the same (lineage, commit, seq): the second insert fails.
    rec.events = vec![
        event(1, &c, 0, EventKind::Created),
        event(1, &c, 0, EventKind::Deleted),
    ];
    assert!(store.put_commit(&rec).is_err());
    assert!(!store.has_commit(&c).unwrap());
    assert_eq!(store.events(lid(1)).unwrap(), vec![]);
}

#[test]
fn events_come_back_in_processing_order() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    // Written order c3, c1, c2: neither commit id order nor author time matches it.
    let (c1, c2, c3) = (oid(1, 20), oid(2, 20), oid(3, 20));
    let mut r3 = record(&c3);
    r3.author_time = 1;
    r3.events = vec![
        event(1, &c3, 0, EventKind::Created),
        event(2, &c3, 0, EventKind::Created),
    ];
    let mut r1 = record(&c1);
    r1.author_time = 3;
    r1.events = vec![
        event(2, &c1, 0, EventKind::Renamed),
        event(1, &c1, 1, EventKind::Moved),
        event(1, &c1, 0, EventKind::BodyChanged),
    ];
    let mut r2 = record(&c2);
    r2.author_time = 2;
    r2.events = vec![
        event(1, &c2, 0, EventKind::Deleted),
        event(2, &c2, 0, EventKind::Reordered),
    ];
    for r in [&r3, &r1, &r2] {
        store.put_commit(r).unwrap();
    }
    let got: Vec<(Oid, u32, EventKind)> = store
        .events(lid(1))
        .unwrap()
        .into_iter()
        .map(|e| (e.commit, e.seq, e.kind))
        .collect();
    assert_eq!(
        got,
        vec![
            (c3.clone(), 0, EventKind::Created),
            (c1.clone(), 0, EventKind::BodyChanged),
            (c1.clone(), 1, EventKind::Moved),
            (c2.clone(), 0, EventKind::Deleted),
        ]
    );
    let got: Vec<(Oid, EventKind)> = store
        .events(lid(2))
        .unwrap()
        .into_iter()
        .map(|e| (e.commit, e.kind))
        .collect();
    assert_eq!(
        got,
        vec![
            (c3, EventKind::Created),
            (c1, EventKind::Renamed),
            (c2, EventKind::Reordered)
        ]
    );
}

#[test]
fn changing_params_clears_lineages_and_keeps_blobs() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let fd = FileDefs {
        language: "lang".into(),
        norm_version: 1,
        defs: vec![Definition {
            name: "f".into(),
            kind: "function".into(),
            parent: None,
            start_byte: 0,
            end_byte: 1,
            start_line: 1,
            end_line: 1,
            partial: false,
            shape: Hash([1; 32]),
            skeleton: Hash([2; 32]),
            tree: Hash([3; 32]),
            size: 4,
        }],
    };
    store.put_blob_defs(&[(vec![9; 20], fd.clone())]).unwrap();
    store.begin_lineages(&[1; 32]).unwrap();
    let c = oid(1, 20);
    let mut rec = record(&c);
    rec.states = vec![FileState {
        path: "p".into(),
        blob: oid(9, 20),
        lineages: vec![lid(1)],
    }];
    rec.events = vec![event(1, &c, 0, EventKind::Created)];
    store.put_commit(&rec).unwrap();

    // The same parameters: nothing is cleared.
    store.begin_lineages(&[1; 32]).unwrap();
    assert!(store.has_commit(&c).unwrap());
    drop(store);
    let mut store = open(&dir);
    store.begin_lineages(&[1; 32]).unwrap();
    assert!(store.has_commit(&c).unwrap());

    store.begin_lineages(&[2; 32]).unwrap();
    assert!(!store.has_commit(&c).unwrap());
    assert_eq!(store.commit_parents(&c).unwrap(), None);
    assert_eq!(store.file_state(&c, "p").unwrap(), None);
    assert_eq!(
        store.states_of("p", &oid(9, 20)).unwrap(),
        Vec::<Oid>::new()
    );
    assert_eq!(store.events(lid(1)).unwrap(), vec![]);
    assert_eq!(store.blob_defs(&[9; 20], "lang").unwrap(), Some(fd));
    // The cleared store takes the commit again.
    store.put_commit(&rec).unwrap();
    assert_eq!(store.events(lid(1)).unwrap(), rec.events);
}

#[test]
fn states_of_lists_every_commit_for_a_path_and_blob() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let blob = oid(9, 20);
    let other = oid(10, 20);
    let commits = [oid(7, 20), oid(3, 20), oid(5, 20), oid(1, 20)];
    for (i, c) in commits.iter().enumerate() {
        let mut rec = record(c);
        rec.states = vec![
            FileState {
                path: "p".into(),
                blob: if i == 2 { other.clone() } else { blob.clone() },
                lineages: vec![],
            },
            FileState {
                path: "q".into(),
                blob: blob.clone(),
                lineages: vec![],
            },
        ];
        store.put_commit(&rec).unwrap();
    }
    assert_eq!(
        store.states_of("p", &blob).unwrap(),
        vec![commits[0].clone(), commits[1].clone(), commits[3].clone()]
    );
    assert_eq!(
        store.states_of("p", &other).unwrap(),
        vec![commits[2].clone()]
    );
    assert_eq!(store.states_of("q", &blob).unwrap(), commits.to_vec());
}

#[test]
fn event_kinds_round_trip_as_strings() {
    let all = [
        (EventKind::Created, "created"),
        (EventKind::BodyChanged, "body_changed"),
        (EventKind::IdentifiersChanged, "identifiers_changed"),
        (EventKind::ReferencesUpdated, "references_updated"),
        (EventKind::MembersChanged, "members_changed"),
        (EventKind::Renamed, "renamed"),
        (EventKind::Moved, "moved"),
        (EventKind::MovedWithParent, "moved_with_parent"),
        (EventKind::Reordered, "reordered"),
        (EventKind::Deleted, "deleted"),
    ];
    for (kind, s) in all {
        assert_eq!(kind.as_str(), s);
        assert_eq!(EventKind::parse(s), Some(kind));
    }
    assert_eq!(EventKind::parse("Created"), None);
    assert_eq!(EventKind::parse(""), None);

    // And through the store.
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let c = oid(1, 20);
    let mut rec = record(&c);
    rec.events = all
        .iter()
        .enumerate()
        .map(|(i, (k, _))| event(1, &c, i as u32, *k))
        .collect();
    store.put_commit(&rec).unwrap();
    let kinds: Vec<EventKind> = store
        .events(lid(1))
        .unwrap()
        .iter()
        .map(|e| e.kind)
        .collect();
    assert_eq!(kinds, all.iter().map(|(k, _)| *k).collect::<Vec<_>>());
}

#[test]
fn unreadable_rows_are_corrupt_not_a_panic() {
    let dir = tempfile::tempdir().unwrap();
    let c = oid(1, 20);
    {
        let mut store = open(&dir);
        let mut rec = record(&c);
        rec.states = vec![FileState {
            path: "p".into(),
            blob: oid(9, 20),
            lineages: vec![lid(1)],
        }];
        rec.events = vec![event(1, &c, 0, EventKind::Created)];
        store.put_commit(&rec).unwrap();
    }
    let conn = rusqlite::Connection::open(dir.path().join("s.db")).unwrap();
    conn.execute("UPDATE file_states SET lineages = x'0102030405'", [])
        .unwrap();
    conn.execute("UPDATE events SET kind = 'exploded'", [])
        .unwrap();
    drop(conn);
    let store = open(&dir);
    assert!(matches!(
        store.file_state(&c, "p"),
        Err(StoreError::Corrupt(_))
    ));
    assert!(matches!(store.events(lid(1)), Err(StoreError::Corrupt(_))));
    let conn = rusqlite::Connection::open(dir.path().join("s.db")).unwrap();
    conn.execute(
        "UPDATE events SET kind = 'created', renaming = 'not json'",
        [],
    )
    .unwrap();
    assert!(matches!(store.events(lid(1)), Err(StoreError::Corrupt(_))));
    conn.execute("UPDATE events SET renaming = '[]', copied_from = x'00'", [])
        .unwrap();
    assert!(matches!(store.events(lid(1)), Err(StoreError::Corrupt(_))));
}

/// Lineages are computed from the definitions: when a language's definitions go
/// because its data files changed, every commit, state and event goes with them,
/// whatever lineage parameters are recorded.
#[test]
fn a_changed_data_fingerprint_clears_the_lineages() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let c = oid(1, 20);
    let langs = |data: u8| [("lang", 1, [data; 32]), ("other", 1, [0; 32])];
    {
        let mut store = SqliteStore::open(&path, &langs(1)).unwrap();
        store.begin_lineages(&[1; 32]).unwrap();
        let mut rec = record(&c);
        rec.states = vec![FileState {
            path: "a".into(),
            blob: oid(9, 20),
            lineages: vec![lid(1)],
        }];
        rec.events = vec![event(1, &c, 0, EventKind::Created)];
        store.put_commit(&rec).unwrap();
    }
    // The same files: everything is there.
    {
        let mut store = SqliteStore::open(&path, &langs(1)).unwrap();
        store.begin_lineages(&[1; 32]).unwrap();
        assert!(store.has_commit(&c).unwrap());
        assert_eq!(store.events(lid(1)).unwrap().len(), 1);
    }
    let mut store = SqliteStore::open(&path, &langs(2)).unwrap();
    store.begin_lineages(&[1; 32]).unwrap();
    assert!(!store.has_commit(&c).unwrap());
    assert_eq!(store.commit_parents(&c).unwrap(), None);
    assert_eq!(store.file_state(&c, "a").unwrap(), None);
    assert_eq!(store.events(lid(1)).unwrap(), vec![]);
}

#[test]
fn a_store_of_an_older_schema_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.db");
    let c = oid(1, 20);
    {
        let mut store = SqliteStore::open(&path, LANGS).unwrap();
        store.begin_lineages(&[1; 32]).unwrap();
        let mut rec = record(&c);
        rec.events = vec![event(1, &c, 0, EventKind::Created)];
        store.put_commit(&rec).unwrap();
        store
            .put_blob_defs(&[(
                vec![9; 20],
                FileDefs {
                    language: "lang".into(),
                    norm_version: 1,
                    defs: vec![],
                },
            )])
            .unwrap();
    }
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.pragma_update(None, "user_version", 5).unwrap();
    drop(conn);
    let mut store = SqliteStore::open(&path, LANGS).unwrap();
    store.begin_lineages(&[1; 32]).unwrap();
    assert!(!store.has_commit(&c).unwrap());
    assert_eq!(store.events(lid(1)).unwrap(), vec![]);
    assert_eq!(store.blob_defs(&[9; 20], "lang").unwrap(), None);
    drop(store);
    let conn = rusqlite::Connection::open(&path).unwrap();
    let v: u32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, 6);
    // The two indexes no query used are gone, and the one on `tree` is the only one
    // on the definitions.
    let indexes: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'defs' AND sql IS NOT NULL")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(indexes, ["defs_by_tree"]);
}

#[test]
fn commits_processed_with_missing_parents_are_listed_and_lineages_can_be_cleared() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    store.begin_lineages(&[1; 32]).unwrap();
    let (a, b, c) = (oid(1, 20), oid(2, 20), oid(3, 20));
    for (commit, missing) in [(&a, false), (&b, true), (&c, true)] {
        let mut rec = record(commit);
        rec.missing_parents = missing;
        rec.events = vec![event(1, commit, 0, EventKind::BodyChanged)];
        store.put_commit(&rec).unwrap();
    }
    store
        .put_blob_defs(&[(
            vec![9; 20],
            FileDefs {
                language: "lang".into(),
                norm_version: 1,
                defs: vec![],
            },
        )])
        .unwrap();
    assert_eq!(store.commits_missing_parents().unwrap(), [b.clone(), c]);
    store.clear_lineages().unwrap();
    assert_eq!(store.commits_missing_parents().unwrap(), []);
    assert!(!store.has_commit(&a).unwrap());
    assert!(!store.has_commit(&b).unwrap());
    assert_eq!(store.events(lid(1)).unwrap(), vec![]);
    // The parameters and the blob cache stay: recording the same parameters clears
    // nothing more, and a commit can be written again.
    assert!(store.blob_defs(&[9; 20], "lang").unwrap().is_some());
    store.begin_lineages(&[1; 32]).unwrap();
    store.put_commit(&record(&a)).unwrap();
    assert!(store.has_commit(&a).unwrap());
}

fn stored_state(dir: &tempfile::TempDir) -> (Oid, rusqlite::Connection) {
    let c = oid(1, 20);
    let mut store = open(dir);
    let mut rec = record(&c);
    rec.states = vec![FileState {
        path: "p".into(),
        blob: oid(9, 20),
        lineages: vec![lid(1)],
    }];
    rec.events = vec![event(1, &c, 0, EventKind::Created)];
    store.put_commit(&rec).unwrap();
    drop(store);
    (
        c,
        rusqlite::Connection::open(dir.path().join("s.db")).unwrap(),
    )
}

#[test]
fn wrongly_typed_or_non_utf8_values_are_corrupt() {
    let dir = tempfile::tempdir().unwrap();
    let (c, conn) = stored_state(&dir);
    let store = open(&dir);
    conn.execute("UPDATE file_states SET lineages = 'text'", [])
        .unwrap();
    assert!(matches!(
        store.file_state(&c, "p"),
        Err(StoreError::Corrupt(_))
    ));
    conn.execute("UPDATE events SET path = CAST(x'ff80' AS TEXT)", [])
        .unwrap();
    assert!(matches!(store.events(lid(1)), Err(StoreError::Corrupt(_))));
    conn.execute("UPDATE events SET path = 'p', kind = x'01'", [])
        .unwrap();
    assert!(matches!(store.events(lid(1)), Err(StoreError::Corrupt(_))));
    conn.execute("UPDATE commit_parents SET parent = 'text'", [])
        .unwrap();
    assert!(matches!(
        store.commit_parents(&c),
        Err(StoreError::Corrupt(_))
    ));
    conn.execute("UPDATE commits SET author_time = 'text'", [])
        .unwrap();
    assert!(matches!(
        store.commit_parents(&c),
        Err(StoreError::Corrupt(_))
    ));
}

#[test]
fn a_nan_guess_is_rejected_and_other_floats_round_trip_exactly() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let c = oid(1, 20);
    let mut rec = record(&c);
    rec.events = vec![event(1, &c, 0, EventKind::Created)];
    rec.events[0].guess = Some(f64::NAN);
    assert!(matches!(
        store.put_commit(&rec),
        Err(StoreError::Invalid(_))
    ));
    assert!(!store.has_commit(&c).unwrap());
    let values = [
        -0.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        5e-324,
        f64::MIN_POSITIVE / 3.0,
        0.0,
    ];
    rec.events = values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let mut e = event(1, &c, i as u32, EventKind::Created);
            e.guess = Some(*v);
            e
        })
        .collect();
    store.put_commit(&rec).unwrap();
    let got = store.events(lid(1)).unwrap();
    assert_eq!(got.len(), values.len());
    for (e, v) in got.iter().zip(values) {
        assert_eq!(e.guess.unwrap().to_bits(), v.to_bits());
    }
}

#[test]
fn invalid_records_are_refused_before_anything_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let c = oid(1, 20);
    let state = |p: &str, blob: Oid| FileState {
        path: p.into(),
        blob,
        lineages: vec![],
    };
    let mut cases: Vec<CommitRecord> = Vec::new();
    cases.push(record(&Oid(vec![1; 19])));
    cases.push(record(&Oid(vec![])));
    let mut r = record(&c);
    r.parents = vec![oid(2, 20), Oid(vec![3; 21])];
    cases.push(r);
    let mut r = record(&c);
    r.states = vec![state("p", Oid(vec![9; 7]))];
    cases.push(r);
    let mut r = record(&c);
    r.events = vec![event(1, &oid(2, 20), 0, EventKind::Created)];
    cases.push(r);
    let mut r = record(&c);
    r.states = vec![state("p", oid(9, 20)), state("p", oid(10, 20))];
    cases.push(r);
    let mut r = record(&c);
    r.events = vec![
        event(1, &c, 0, EventKind::Created),
        event(1, &c, 0, EventKind::Moved),
    ];
    cases.push(r);
    for (i, r) in cases.iter().enumerate() {
        assert!(
            matches!(store.put_commit(r), Err(StoreError::Invalid(_))),
            "case {i}"
        );
        assert!(!store.has_commit(&r.commit).unwrap(), "case {i}");
        assert_eq!(store.events(lid(1)).unwrap(), vec![], "case {i}");
    }
    // The same lineage with the same seq in different commits, and a shared path across
    // commits, are fine.
    let mut a = record(&c);
    a.events = vec![event(1, &c, 0, EventKind::Created)];
    a.states = vec![state("p", oid(9, 20))];
    let c2 = oid(2, 32);
    let mut b = record(&c2);
    b.events = vec![event(1, &c2, 0, EventKind::Moved)];
    b.states = vec![state("p", oid(9, 20))];
    store.put_commit(&a).unwrap();
    store.put_commit(&b).unwrap();
}

#[test]
fn nul_bytes_and_extreme_times_round_trip_and_blobs_may_be_shared() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let blob = oid(9, 20);
    for (n, time) in [(1u8, i64::MIN), (2, i64::MAX)] {
        let c = oid(n, 20);
        let mut rec = record(&c);
        rec.author_time = time;
        rec.states = vec![
            FileState {
                path: "a\0b".into(),
                blob: blob.clone(),
                lineages: vec![lid(1)],
            },
            FileState {
                path: "c".into(),
                blob: blob.clone(),
                lineages: vec![lid(2), lid(3)],
            },
        ];
        let mut e = event(1, &c, 0, EventKind::Renamed);
        e.path = "x\0y".into();
        e.name = "\0n\0".into();
        e.from = Some(("f\0".into(), "\0g".into()));
        e.renaming = vec![("o\0".into(), "\0p".into())];
        rec.events = vec![e];
        store.put_commit(&rec).unwrap();
        assert_eq!(store.commit_parents(&c).unwrap().unwrap().1, time);
        assert_eq!(
            store.events(lid(1)).unwrap().last().unwrap(),
            &rec.events[0]
        );
        assert_eq!(
            store.file_state(&c, "a\0b").unwrap().unwrap(),
            rec.states[0]
        );
        assert_eq!(store.file_state(&c, "c").unwrap().unwrap(), rec.states[1]);
    }
    assert_eq!(
        store.states_of("a\0b", &blob).unwrap(),
        vec![oid(1, 20), oid(2, 20)]
    );
    assert_eq!(
        store.states_of("c", &blob).unwrap(),
        vec![oid(1, 20), oid(2, 20)]
    );
}

#[test]
fn commit_ord_is_the_processing_position() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let (c1, c2, c3) = (oid(1, 20), oid(2, 20), oid(3, 20));
    for c in [&c3, &c1] {
        store.put_commit(&record(c)).unwrap();
    }
    assert_eq!(store.commit_ord(&c3).unwrap(), Some(1));
    assert_eq!(store.commit_ord(&c1).unwrap(), Some(2));
    assert_eq!(store.commit_ord(&c2).unwrap(), None);
    // Writing a commit twice does not move it.
    store.put_commit(&record(&c3)).unwrap();
    store.put_commit(&record(&c2)).unwrap();
    assert_eq!(store.commit_ord(&c3).unwrap(), Some(1));
    assert_eq!(store.commit_ord(&c2).unwrap(), Some(3));
}

/// A stored commit and the record of `c`: one state, two events of one lineage and one of
/// another.
fn unwritten_fixture(c: &Oid) -> (CommitRecord, CommitRecord) {
    let before = oid(5, 20);
    let mut stored = record(&before);
    stored.parents = vec![];
    stored.states = vec![FileState {
        path: "a.x".into(),
        blob: oid(7, 20),
        lineages: vec![lid(1)],
    }];
    stored.events = vec![event(1, &before, 0, EventKind::Created)];
    let mut held = record(c);
    held.parents = vec![before];
    held.states = vec![FileState {
        path: "a.x".into(),
        blob: oid(8, 20),
        lineages: vec![lid(1), lid(2)],
    }];
    held.events = vec![
        event(1, c, 0, EventKind::BodyChanged),
        event(2, c, 0, EventKind::Created),
    ];
    (stored, held)
}

#[test]
fn an_unwritten_commit_reads_as_stored() {
    let dir = tempfile::tempdir().unwrap();
    let c = oid(90, 20);
    let (stored, held) = unwritten_fixture(&c);
    let mut kept = SqliteStore::open(&dir.path().join("kept.db"), LANGS).unwrap();
    let mut plain = SqliteStore::open(&dir.path().join("plain.db"), LANGS).unwrap();
    kept.keep_unwritten(&c);
    for s in [&mut kept, &mut plain] {
        s.put_commit(&stored).unwrap();
        s.put_commit(&held).unwrap();
        // Putting it again changes nothing.
        s.put_commit(&held).unwrap();
    }
    let other = oid(91, 20);
    for commit in [&c, &stored.commit, &other] {
        assert_eq!(
            kept.has_commit(commit).unwrap(),
            plain.has_commit(commit).unwrap()
        );
        assert_eq!(
            kept.commit_parents(commit).unwrap(),
            plain.commit_parents(commit).unwrap()
        );
        assert_eq!(
            kept.file_state(commit, "a.x").unwrap(),
            plain.file_state(commit, "a.x").unwrap()
        );
        assert_eq!(kept.file_state(commit, "b.x").unwrap(), None);
    }
    // The position is compared by its order, not its number.
    for s in [&kept, &plain] {
        assert!(
            s.commit_ord(&c).unwrap().unwrap() > s.commit_ord(&stored.commit).unwrap().unwrap()
        );
        assert_eq!(s.commit_ord(&other).unwrap(), None);
    }
    for (path, blob) in [
        ("a.x", oid(7, 20)),
        ("a.x", oid(8, 20)),
        ("a.x", oid(9, 20)),
    ] {
        assert_eq!(
            kept.states_of(path, &blob).unwrap(),
            plain.states_of(path, &blob).unwrap()
        );
    }
    for l in 1..=3 {
        assert_eq!(kept.events(lid(l)).unwrap(), plain.events(lid(l)).unwrap());
    }
    assert_eq!(
        kept.commits_missing_parents().unwrap(),
        plain.commits_missing_parents().unwrap()
    );
    kept.clear_lineages().unwrap();
    assert!(!kept.has_commit(&c).unwrap());
    assert_eq!(kept.events(lid(1)).unwrap(), vec![]);
}

#[test]
fn an_unwritten_commit_is_not_in_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let c = oid(90, 20);
    let (stored, held) = unwritten_fixture(&c);
    let path = dir.path().join("kept.db");
    {
        let mut kept = SqliteStore::open(&path, LANGS).unwrap();
        kept.put_commit(&stored).unwrap();
        kept.keep_unwritten(&c);
        kept.put_commit(&held).unwrap();
        assert!(kept.has_commit(&c).unwrap());
    }
    let reopened = SqliteStore::open(&path, LANGS).unwrap();
    assert!(!reopened.has_commit(&c).unwrap());
    assert!(reopened.has_commit(&stored.commit).unwrap());
    assert_eq!(reopened.commit_parents(&c).unwrap(), None);
    assert_eq!(reopened.events(lid(1)).unwrap(), stored.events);
    assert_eq!(reopened.events(lid(2)).unwrap(), vec![]);
}
