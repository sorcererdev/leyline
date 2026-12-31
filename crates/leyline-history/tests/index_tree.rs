use std::path::Path;

use sorcerer_leyline_history::{
    Error, IndexSummary, MAX_FILE_BYTES, Options, Repo, defs_at, index_tree,
};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_lang::address;
use sorcerer_leyline_platform::{files, testing};
use sorcerer_leyline_store::SqliteStore;
use sorcerer_leyline_testkit::TestRepo;

fn open_store(dir: &tempfile::TempDir) -> SqliteStore {
    let langs: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    SqliteStore::open(&dir.path().join("store.db"), &langs).unwrap()
}

const TWO_FNS: &str = "def f():\n    return 1\n\n\ndef g():\n    return 2\n";

fn setup() -> (TestRepo, Repo, tempfile::TempDir) {
    let r = TestRepo::new();
    let repo = Repo::discover(r.path()).unwrap();
    (r, repo, tempfile::tempdir().unwrap())
}

#[test]
fn indexes_only_language_files() {
    let (r, repo, dir) = setup();
    r.write("a.py", TWO_FNS);
    r.write("notes.txt", "hi\n");
    r.write(".venv/x.py", "x = 1\n");
    let c = repo.resolve(&r.commit("c")).unwrap();
    let mut store = open_store(&dir);
    let summary = index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    assert_eq!(
        summary,
        IndexSummary {
            files: 1,
            parsed: 1,
            cached: 0,
            skipped_large: 0,
            skipped_non_utf8: 0,
            skipped_symlinks: 0,
            skipped_submodules: 0,
            skipped_ignored: 0,
        }
    );
    let defs = defs_at(&repo, &store, &c, &Options::default()).unwrap();
    let addrs: Vec<String> = defs.iter().map(|d| address(&d.path, &d.def.name)).collect();
    assert_eq!(addrs, ["a.py", "a.py:f", "a.py:g"]);
    assert!(defs.iter().all(|d| !d.language.is_empty()));
}

#[test]
fn a_second_run_parses_nothing() {
    let (r, repo, dir) = setup();
    r.write("a.py", TWO_FNS);
    let c = repo.resolve(&r.commit("c")).unwrap();
    let mut store = open_store(&dir);
    index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    let s = index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    assert_eq!(s.parsed, 0);
    assert_eq!(s.cached, 1);
}

#[test]
fn identical_files_are_parsed_once() {
    let (r, repo, dir) = setup();
    r.write("a.py", TWO_FNS);
    r.write("b/copy.py", TWO_FNS);
    let c = repo.resolve(&r.commit("c")).unwrap();
    let mut store = open_store(&dir);
    let s = index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    assert_eq!(s.files, 2);
    assert_eq!(s.parsed, 1);
}

#[test]
fn only_changed_blobs_are_parsed_at_the_next_commit() {
    let (r, repo, dir) = setup();
    r.write("a.py", "a = 1\n");
    r.write("b.py", "b = 2\n");
    r.write("c.py", "c = 3\n");
    let c1 = repo.resolve(&r.commit("one")).unwrap();
    let mut store = open_store(&dir);
    index_tree(&repo, &mut store, grammars(), &c1, &Options::default()).unwrap();
    r.write("b.py", "b = 22\n");
    let c2 = repo.resolve(&r.commit("two")).unwrap();
    let s = index_tree(&repo, &mut store, grammars(), &c2, &Options::default()).unwrap();
    assert_eq!((s.files, s.parsed, s.cached), (3, 1, 2));
}

#[test]
fn large_files_are_skipped_and_counted() {
    let (r, repo, dir) = setup();
    let mut big = String::from("x = 1\n");
    big.push_str(&"#".repeat(MAX_FILE_BYTES as usize + 1 - big.len()));
    r.write("big.py", &big);
    r.write("a.py", "a = 1\n");
    let c = repo.resolve(&r.commit("c")).unwrap();
    let mut store = open_store(&dir);
    let s = index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    assert_eq!(s.skipped_large, 1);
    assert_eq!(s.files, 1);
    let defs = defs_at(&repo, &store, &c, &Options::default()).unwrap();
    assert!(defs.iter().all(|d| d.path != "big.py"));
}

#[test]
fn defs_at_an_older_commit_sees_the_older_tree() {
    let (r, repo, dir) = setup();
    r.write("a.py", "def f():\n    return 1\n");
    let c1 = repo.resolve(&r.commit("one")).unwrap();
    r.write(
        "a.py",
        "def f():\n    return 1\n\n\ndef g():\n    return 2\n",
    );
    r.write("b.py", "def h():\n    return 3\n");
    let c2 = repo.resolve(&r.commit("two")).unwrap();
    let mut store = open_store(&dir);
    index_tree(&repo, &mut store, grammars(), &c1, &Options::default()).unwrap();
    index_tree(&repo, &mut store, grammars(), &c2, &Options::default()).unwrap();
    let names = |c| -> Vec<String> {
        defs_at(&repo, &store, c, &Options::default())
            .unwrap()
            .iter()
            .map(|d| address(&d.path, &d.def.name))
            .collect()
    };
    assert_eq!(names(&c1), ["a.py", "a.py:f"]);
    assert_eq!(names(&c2), ["a.py", "a.py:f", "a.py:g", "b.py", "b.py:h"]);
}

#[test]
fn defs_at_is_the_same_with_one_thread_and_many() {
    let (r, repo, _dir) = setup();
    for i in 0..40 {
        r.write(
            &format!("d{}/m{i}.py", i % 5),
            format!("def f{i}():\n    return {i}\n\n\nclass C{i}:\n    def m(self):\n        return {i}\n"),
        );
    }
    let c = repo.resolve(&r.commit("c")).unwrap();
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .unwrap();
        pool.install(|| {
            let dir = tempfile::tempdir().unwrap();
            let mut store = open_store(&dir);
            index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
            defs_at(&repo, &store, &c, &Options::default())
                .unwrap()
                .into_iter()
                .map(|d| (d.path, d.index, d.def.shape))
                .collect::<Vec<_>>()
        })
    };
    let (one, many) = (run(1), run(8));
    assert!(!one.is_empty());
    assert_eq!(one, many);
}

#[test]
fn defs_at_without_index_tree_is_an_error() {
    let (r, repo, dir) = setup();
    r.write("a.py", TWO_FNS);
    let c = repo.resolve(&r.commit("c")).unwrap();
    let store = open_store(&dir);
    let err = defs_at(&repo, &store, &c, &Options::default())
        .err()
        .unwrap();
    assert!(
        matches!(&err, Error::NotIndexed(p) if p == "a.py"),
        "{err:?}"
    );
}

#[test]
fn a_tree_with_a_submodule_can_be_indexed() {
    let (r, repo, dir) = setup();
    r.write("a.py", TWO_FNS);
    r.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000,1111111111111111111111111111111111111111,sub",
    ]);
    r.git(&["add", "a.py"]);
    let c = repo.resolve(&r.commit_index("c")).unwrap();
    let mut store = open_store(&dir);
    let s = index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    assert_eq!((s.files, s.parsed), (1, 1));
    assert_eq!((s.skipped_submodules, s.skipped_symlinks), (1, 0));
}

#[test]
fn symlinks_are_skipped_and_counted() {
    let (r, repo, dir) = setup();
    r.write("a.py", TWO_FNS);
    for (target, link) in [("a.py", "link.py"), ("nowhere", "dangling.py")] {
        if let Err(e) = testing::link_to(Path::new(target), &r.path().join(link)) {
            testing::not_run(
                "symlinks_are_skipped_and_counted",
                &format!("this machine cannot make a link: {e}"),
            );
            return;
        }
    }
    let c = repo.resolve(&r.commit("c")).unwrap();
    let mut store = open_store(&dir);
    let s = index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    assert_eq!((s.files, s.parsed), (1, 1));
    assert_eq!((s.skipped_symlinks, s.skipped_submodules), (2, 0));
    let paths: Vec<String> = defs_at(&repo, &store, &c, &Options::default())
        .unwrap()
        .into_iter()
        .map(|d| d.path)
        .collect();
    assert!(paths.iter().all(|p| p == "a.py"), "{paths:?}");
}

#[test]
fn a_non_utf8_path_is_skipped_and_counted() {
    use std::ffi::OsStr;
    let test = "a_non_utf8_path_is_skipped_and_counted";
    let (r, repo, dir) = setup();
    r.write("a.py", TWO_FNS);
    let blob = r.git(&["hash-object", "-w", "a.py"]);
    let mut entry = format!("100644,{blob},").into_bytes();
    entry.extend_from_slice(b"caf\xe9.py");
    let Some(entry) = files::os_str_of(&entry) else {
        testing::cannot_here(test, "a path must be UTF-8");
        return;
    };
    let args: [&OsStr; 4] = [
        "update-index".as_ref(),
        "--add".as_ref(),
        "--cacheinfo".as_ref(),
        entry,
    ];
    if let Err(e) = r.try_git(&args) {
        testing::cannot_here(test, &format!("git refuses a path that is not UTF-8 ({e})"));
        return;
    }
    r.git(&["add", "a.py"]);
    let c = repo.resolve(&r.commit_index("c")).unwrap();
    let mut store = open_store(&dir);
    let s = index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    assert_eq!((s.files, s.parsed, s.skipped_non_utf8), (1, 1, 1));
    let paths: Vec<String> = defs_at(&repo, &store, &c, &Options::default())
        .unwrap()
        .into_iter()
        .map(|d| d.path)
        .collect();
    assert_eq!(paths, ["a.py", "a.py", "a.py"]);
}

#[test]
fn a_bare_repository_can_be_indexed() {
    let (r, _repo, dir) = setup();
    r.write("a.py", TWO_FNS);
    r.commit("c");
    let holder = tempfile::tempdir().unwrap();
    let bare = holder.path().join("bare.git");
    r.git(&["clone", "--quiet", "--bare", ".", bare.to_str().unwrap()]);
    let repo = Repo::discover(&bare).unwrap();
    let c = repo.resolve("HEAD").unwrap();
    let mut store = open_store(&dir);
    let s = index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    assert_eq!((s.files, s.parsed), (1, 1));
    assert_eq!(
        defs_at(&repo, &store, &c, &Options::default())
            .unwrap()
            .len(),
        3
    );
}
