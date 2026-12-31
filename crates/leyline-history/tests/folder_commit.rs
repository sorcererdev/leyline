//! The working folder, read as a commit that is never stored.

mod common;

use std::collections::BTreeMap;
use std::sync::Once;

use sorcerer_leyline_history::{
    CommitId, Error, Folder, IgnoreSet, Options, Repo, events_at, index_folder_step, index_history,
    lineages_at, semantic_diff,
};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_platform::testing;
use sorcerer_leyline_store::{Event, EventKind, LineageId, LineageStore, SqliteStore};
use sorcerer_leyline_testkit::{TestRepo, empty_git_config};

/// Keeps the machine's git configuration and excludes files out of every read.
fn isolate() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let home = std::env::temp_dir().join(format!("leyline-folder-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        // SAFETY: runs once, before any test reads the environment.
        unsafe {
            for (name, value) in testing::user_home_vars(&home) {
                std::env::set_var(name, value);
            }
            std::env::set_var("XDG_CONFIG_HOME", home.join("xdg"));
            std::env::set_var("GIT_CONFIG_GLOBAL", empty_git_config());
            std::env::set_var("GIT_CONFIG_SYSTEM", empty_git_config());
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        }
    });
}

const RENAME_ME: &str = "def rename_me(items):\n    total = 0\n    for item in items:\n        total += item * 2\n    return total + len(items)\n";
const MOVE_ME: &str = "def move_me(text):\n    parts = text.split(',')\n    cleaned = [p.strip() for p in parts]\n    return '|'.join(cleaned)\n";
const EDIT_ME: &str = "def edit_me(a, b):\n    return a + b\n";
const EDIT_ME_2: &str = "def edit_me(a, b):\n    total = a + b\n    return total * 3\n";
const KEEP: &str = "def keep():\n    return 'kept'\n";
const DELETE_ME: &str = "def delete_me(value):\n    squares = [v * v for v in value]\n    return sum(squares) - len(squares)\n";
const COPYABLE: &str = "def copyable(rows):\n    out = {}\n    for key, val in rows:\n        out.setdefault(key, []).append(val)\n    return {k: sorted(v) for k, v in out.items()}\n";
const FRESH: &str = "def fresh(name):\n    return 'hello ' + name.upper()\n";

/// A root commit, and a second that renames, moves, edits, adds, deletes and copies.
struct World {
    r: TestRepo,
    c0: CommitId,
    c1: CommitId,
}

fn id_of(r: &TestRepo, rev: &str) -> CommitId {
    Repo::discover(r.path()).unwrap().resolve(rev).unwrap()
}

fn world() -> World {
    isolate();
    let r = TestRepo::new();
    r.write(
        "a.py",
        format!("{RENAME_ME}\n\n{MOVE_ME}\n\n{EDIT_ME}\n\n{KEEP}"),
    );
    r.write("b.py", DELETE_ME);
    r.write("c.py", COPYABLE);
    let c0 = r.commit("one");
    r.write(
        "a.py",
        format!(
            "{}\n\n{EDIT_ME_2}\n\n{KEEP}",
            RENAME_ME.replace("rename_me", "renamed")
        ),
    );
    r.write("d.py", MOVE_ME);
    r.write("e.py", FRESH);
    r.remove("b.py");
    r.write("c2.py", COPYABLE);
    let c1 = r.commit("two");
    World {
        c0: id_of(&r, &c0),
        c1: id_of(&r, &c1),
        r,
    }
}

/// HEAD on `c1`'s parent, the files of `c1` in the folder.
fn folder_on_c1(w: &World) {
    w.r.git(&["reset", "--soft", &w.c0.0.to_hex()]);
}

fn open(dir: &tempfile::TempDir, name: &str) -> SqliteStore {
    common::open_store(dir, name)
}

fn with_folder(w: &World) -> (Repo, CommitId) {
    let repo = Repo::discover(w.r.path()).unwrap();
    let folder = Folder::read(&repo, grammars(), &w.c0, &Options::default()).unwrap();
    let id = folder.id.clone();
    (repo.with_folder(folder), id)
}

fn held_defs(repo: &Repo, store: &SqliteStore, at: &CommitId) -> Vec<(String, String, LineageId)> {
    lineages_at(repo, store, at, &Options::default())
        .unwrap()
        .into_iter()
        .map(|t| (t.def.path, t.def.def.name, t.lineage))
        .collect()
}

/// What an event says, but for the commit and, for a copy, the source's lineage id
/// (the source's address is given instead).
type Said = (
    EventKind,
    String,
    String,
    Option<(String, String)>,
    Vec<(String, String)>,
    Option<u64>,
    Option<(String, String)>,
);

fn said(e: &Event, address: &BTreeMap<LineageId, (String, String)>) -> Said {
    (
        e.kind,
        e.path.clone(),
        e.name.clone(),
        e.from.clone(),
        e.renaming.clone(),
        e.guess.map(f64::to_bits),
        e.copied_from.map(|l| {
            address
                .get(&l)
                .cloned()
                .unwrap_or_else(|| (l.to_hex(), String::new()))
        }),
    )
}

#[test]
fn the_folder_answers_as_the_commit_it_becomes() {
    let w = world();
    folder_on_c1(&w);
    let dir = tempfile::tempdir().unwrap();
    let (repo, fid) = with_folder(&w);
    let plain = Repo::discover(w.r.path()).unwrap();
    let options = Options::default();

    let mut a = open(&dir, "a.db");
    a.keep_unwritten(&fid.0);
    index_history(
        &repo,
        &mut a,
        grammars(),
        std::slice::from_ref(&fid),
        &options,
    )
    .unwrap();
    let mut b = open(&dir, "b.db");
    index_history(
        &plain,
        &mut b,
        grammars(),
        std::slice::from_ref(&w.c1),
        &options,
    )
    .unwrap();

    let in_folder = held_defs(&repo, &a, &fid);
    let in_commit = held_defs(&plain, &b, &w.c1);
    assert_eq!(in_folder.len(), in_commit.len());
    let created_here = |store: &SqliteStore, repo: &Repo, at: &CommitId, l: LineageId| {
        events_at(repo, store, l, at)
            .unwrap()
            .last()
            .is_some_and(|e| e.kind == EventKind::Created && &CommitId(e.commit.clone()) == at)
    };
    let mut created = 0;
    for (f, c) in in_folder.iter().zip(&in_commit) {
        assert_eq!((&f.0, &f.1), (&c.0, &c.1));
        let new_in_folder = created_here(&a, &repo, &fid, f.2);
        assert_eq!(new_in_folder, created_here(&b, &plain, &w.c1, c.2), "{c:?}");
        if new_in_folder {
            created += 1;
            assert_eq!(f.2, LineageId::derive(&fid.0, &f.0, &f.1));
        } else {
            assert_eq!(f.2, c.2, "{c:?}");
        }
    }
    assert!(created >= 2, "the new file and the copy create definitions");

    let address = |held: &[(String, String, LineageId)]| -> BTreeMap<_, _> {
        held.iter()
            .map(|(p, n, l)| (*l, (p.clone(), n.clone())))
            .collect()
    };
    let (addr_f, addr_c) = (address(&in_folder), address(&in_commit));
    let mut kinds = Vec::new();
    for (f, c) in in_folder.iter().zip(&in_commit) {
        let ef = events_at(&repo, &a, f.2, &fid).unwrap();
        let ec = events_at(&plain, &b, c.2, &w.c1).unwrap();
        let sf: Vec<Said> = ef.iter().map(|e| said(e, &addr_f)).collect();
        let sc: Vec<Said> = ec.iter().map(|e| said(e, &addr_c)).collect();
        assert_eq!(sf, sc, "{c:?}");
        kinds.extend(ec.iter().map(|e| e.kind));
    }
    for kind in [
        EventKind::Renamed,
        EventKind::Moved,
        EventKind::BodyChanged,
        EventKind::Created,
    ] {
        assert!(kinds.contains(&kind), "{kind:?} is in the history");
    }
}

#[test]
fn semantic_diff_reads_the_folder_as_the_second_commit() {
    let w = world();
    folder_on_c1(&w);
    let dir = tempfile::tempdir().unwrap();
    let (repo, fid) = with_folder(&w);
    let plain = Repo::discover(w.r.path()).unwrap();
    let options = Options::default();
    let mut a = open(&dir, "a.db");
    a.keep_unwritten(&fid.0);
    let mut b = open(&dir, "b.db");
    let from_folder = semantic_diff(&repo, &mut a, grammars(), &w.c0, &fid, &options).unwrap();
    let from_commit = semantic_diff(&plain, &mut b, grammars(), &w.c0, &w.c1, &options).unwrap();
    assert_eq!(from_folder, from_commit);
    assert!(!from_commit.added.is_empty());
    assert!(!from_commit.removed.is_empty());
    assert!(!from_commit.changed.is_empty());
    assert!(!from_commit.moved.is_empty());
}

#[test]
fn the_folder_leaves_no_row_in_the_store() {
    let w = world();
    folder_on_c1(&w);
    let dir = tempfile::tempdir().unwrap();
    let (repo, fid) = with_folder(&w);
    let plain = Repo::discover(w.r.path()).unwrap();
    let options = Options::default();
    let mut a = open(&dir, "a.db");
    a.keep_unwritten(&fid.0);
    let base_only = index_history(
        &repo,
        &mut a,
        grammars(),
        std::slice::from_ref(&w.c0),
        &options,
    )
    .unwrap();
    let with = semantic_diff(&repo, &mut a, grammars(), &w.c0, &fid, &options).unwrap();
    assert!(!with.added.is_empty());
    assert!(a.has_commit(&fid.0).unwrap());
    drop(a);

    let reopened = open(&dir, "a.db");
    assert!(!reopened.has_commit(&fid.0).unwrap());
    let mut fresh = open(&dir, "fresh.db");
    index_history(
        &plain,
        &mut fresh,
        grammars(),
        std::slice::from_ref(&w.c0),
        &options,
    )
    .unwrap();
    let mut total = 0;
    for (_, _, l) in held_defs(&plain, &reopened, &w.c0) {
        let stored = reopened.events(l).unwrap();
        assert_eq!(stored, fresh.events(l).unwrap());
        total += stored.len() as u32;
    }
    assert_eq!(total, base_only.events);
}

#[test]
fn a_commit_is_read_as_before() {
    let w = world();
    folder_on_c1(&w);
    // Dirty the folder further, with an untracked file.
    w.r.write("extra.py", FRESH);
    let dir = tempfile::tempdir().unwrap();
    let (dirty, fid) = with_folder(&w);
    assert!(dirty.folder().is_some_and(|f| f.id == fid));
    let plain = Repo::discover(w.r.path()).unwrap();
    let options = Options::default();
    let mut store = open(&dir, "s.db");
    index_history(
        &plain,
        &mut store,
        grammars(),
        &[w.c0.clone(), w.c1.clone()],
        &options,
    )
    .unwrap();
    for at in [&w.c0, &w.c1] {
        let listed = |r: &Repo| {
            r.files_at(at, &IgnoreSet::empty())
                .unwrap()
                .files
                .into_iter()
                .map(|f| (f.path, f.blob, f.size))
                .collect::<Vec<_>>()
        };
        assert_eq!(listed(&dirty), listed(&plain));
        for path in ["a.py", "d.py", "extra.py", "missing.py"] {
            assert_eq!(
                dirty.blob_at(at, path).unwrap(),
                plain.blob_at(at, path).unwrap()
            );
        }
        assert_eq!(
            dirty.changed_paths(Some(&w.c0), at).unwrap(),
            plain.changed_paths(Some(&w.c0), at).unwrap()
        );
        assert_eq!(held_defs(&dirty, &store, at), held_defs(&plain, &store, at));
        assert_eq!(dirty.tree_id(at).unwrap(), plain.tree_id(at).unwrap());
    }
    // Asking of the folder what has no tree is an error, and a commit is not hurt.
    assert!(dirty.tree_id(&fid).is_err());
    assert!(dirty.changed_paths(Some(&fid), &w.c1).is_err());
}

#[test]
fn a_held_file_changes_nothing() {
    isolate();
    let r = TestRepo::new();
    r.write("a.py", format!("{EDIT_ME}\n\n{KEEP}"));
    let c = r.commit("one");
    let base = id_of(&r, &c);
    r.write(
        "a.py",
        format!("def edit_me(a, b):\n    return (a + b\n\n\n{KEEP}"),
    );
    let repo = Repo::discover(r.path()).unwrap();
    let folder = Folder::read(&repo, grammars(), &base, &Options::default()).unwrap();
    assert_eq!(folder.held, vec!["a.py".to_string()]);
    let fid = folder.id.clone();
    let repo = repo.with_folder(folder);
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir, "s.db");
    store.keep_unwritten(&fid.0);
    let diff = semantic_diff(
        &repo,
        &mut store,
        grammars(),
        &base,
        &fid,
        &Options::default(),
    )
    .unwrap();
    assert_eq!(diff, Default::default());
    assert_eq!(
        held_defs(&repo, &store, &fid),
        held_defs(&repo, &store, &base)
    );
}

#[test]
fn the_folder_step_alone_runs_only_on_a_stored_base_under_the_same_parameters() {
    let w = world();
    folder_on_c1(&w);
    let dir = tempfile::tempdir().unwrap();
    let (repo, fid) = with_folder(&w);
    let plain = Repo::discover(w.r.path()).unwrap();
    let options = Options::default();

    // Nothing stored: nothing is run, and nothing is held.
    let mut a = open(&dir, "a.db");
    a.keep_unwritten(&fid.0);
    assert!(!index_folder_step(&repo, &mut a, grammars(), &options).unwrap());
    assert!(!a.has_commit(&fid.0).unwrap());

    // The base stored: the folder's step is run, and equals the full run's.
    let summary = index_history(
        &plain,
        &mut a,
        grammars(),
        std::slice::from_ref(&w.c0),
        &options,
    )
    .unwrap();
    assert!(index_folder_step(&repo, &mut a, grammars(), &options).unwrap());
    let mut b = open(&dir, "b.db");
    b.keep_unwritten(&fid.0);
    let full = index_history(
        &repo,
        &mut b,
        grammars(),
        std::slice::from_ref(&fid),
        &options,
    )
    .unwrap();
    assert_eq!(held_defs(&repo, &a, &fid), held_defs(&repo, &b, &fid));
    // The folder is not counted among the commits.
    assert_eq!(full.commits, summary.commits);
    assert_eq!(full.processed, summary.processed);
    assert_eq!(full.events, summary.events);
    drop((a, b));

    // Other parameters: refused, and the store is left as it was.
    let other = Options {
        ignore: IgnoreSet::parse("e.py\n").unwrap(),
        ..Options::default()
    };
    let mut c = open(&dir, "a.db");
    c.keep_unwritten(&fid.0);
    assert!(!index_folder_step(&repo, &mut c, grammars(), &other).unwrap());
    assert!(!c.has_commit(&fid.0).unwrap());
    assert!(c.has_commit(&w.c0.0).unwrap());
    assert!(c.recorded_params().unwrap().is_some());
}

#[test]
fn a_store_not_told_to_keep_the_folder_is_refused() {
    let w = world();
    folder_on_c1(&w);
    let (repo, fid) = with_folder(&w);
    let options = Options::default();
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir, "s.db");
    let tips = [w.c0.clone(), fid.clone()];
    let refused = index_history(&repo, &mut store, grammars(), &tips, &options);
    assert!(
        matches!(refused, Err(Error::FolderNotKept)),
        "the folder was indexed or the error is another: {refused:?}"
    );
    assert!(!store.has_commit(&fid.0).unwrap());
    // Nothing of the folder in the file, whatever was done before the refusal.
    drop(store);
    let store = open(&dir, "s.db");
    assert!(!store.has_commit(&fid.0).unwrap());
    // The step alone, with the base indexed, is refused too.
    let mut store = open(&dir, "s.db");
    index_history(
        &repo,
        &mut store,
        grammars(),
        std::slice::from_ref(&w.c0),
        &options,
    )
    .unwrap();
    assert!(matches!(
        index_folder_step(&repo, &mut store, grammars(), &options),
        Err(Error::FolderNotKept)
    ));
    assert!(!store.has_commit(&fid.0).unwrap());
    // Told, it is held.
    store.keep_unwritten(&fid.0);
    assert!(index_folder_step(&repo, &mut store, grammars(), &options).unwrap());
}
