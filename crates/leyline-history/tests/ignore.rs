use sorcerer_leyline_history::{Error, IgnoreSet, Options, Repo, defs_at, index_tree};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_store::{SqliteStore, Store};
use sorcerer_leyline_testkit::TestRepo;

fn open_store(dir: &tempfile::TempDir) -> SqliteStore {
    let langs: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    SqliteStore::open(&dir.path().join("store.db"), &langs).unwrap()
}

fn setup() -> (TestRepo, Repo, tempfile::TempDir) {
    let r = TestRepo::new();
    let repo = Repo::discover(r.path()).unwrap();
    (r, repo, tempfile::tempdir().unwrap())
}

#[test]
fn gitignore_patterns_match_paths() {
    let set = IgnoreSet::parse("vendor/\n*.gen.py\n!keep.gen.py\n/top.py\n").unwrap();
    let expected = [
        ("vendor/a.py", true),
        ("src/vendor/b.py", true),
        ("vendor.py", false),
        ("a.gen.py", true),
        ("src/x.gen.py", true),
        ("src/keep.gen.py", false),
        ("top.py", true),
        ("src/top.py", false),
    ];
    for (path, ignored) in expected {
        assert_eq!(set.is_ignored(path), ignored, "{path}");
    }
}

#[test]
fn comments_and_blank_lines_do_not_change_the_fingerprint() {
    let plain = IgnoreSet::parse("gen/\n*.gen.py\n").unwrap();
    let commented =
        IgnoreSet::parse("# generated code\n\ngen/   \n\n  # more\n*.gen.py\n\n").unwrap();
    assert_eq!(plain.fingerprint(), commented.fingerprint());
    assert_ne!(
        plain.fingerprint(),
        IgnoreSet::parse("gen/\n").unwrap().fingerprint()
    );
    assert_eq!(
        IgnoreSet::empty().fingerprint(),
        IgnoreSet::parse("# nothing\n\n").unwrap().fingerprint()
    );
}

#[test]
fn ignored_files_are_skipped_and_counted() {
    let (r, repo, dir) = setup();
    r.write("a.py", "def f():\n    pass\n");
    r.write("gen/x.py", "def x():\n    pass\n");
    r.write("gen/sub/y.py", "def y():\n    pass\n");
    let c = repo.resolve(&r.commit("c")).unwrap();
    let options = Options {
        ignore: IgnoreSet::parse("gen/\n").unwrap(),
        ..Options::default()
    };
    let mut store = open_store(&dir);
    let s = index_tree(&repo, &mut store, grammars(), &c, &options).unwrap();
    assert_eq!((s.files, s.parsed, s.skipped_ignored), (1, 1, 2));
    let paths: Vec<String> = defs_at(&repo, &store, &c, &options)
        .unwrap()
        .into_iter()
        .map(|d| d.path)
        .collect();
    assert_eq!(paths, ["a.py", "a.py"]);
}

/// Files whose path order differs from the order of their blob ids: by blob id,
/// `c/d.py` (61c4…) comes first and `a.py` (e7ca…) last.
fn three_files(r: &TestRepo) {
    r.write("b.py", "b = 1\n");
    r.write("a.py", "a = 2\n");
    r.write("c/d.py", "d = 1\n");
}

#[test]
fn an_over_budget_file_fails_naming_it() {
    let (r, repo, dir) = setup();
    three_files(&r);
    let c = repo.resolve(&r.commit("c")).unwrap();
    let options = Options {
        file_budget_seconds: 1e-9,
        ..Options::default()
    };
    let mut store = open_store(&dir);
    let err = index_tree(&repo, &mut store, grammars(), &c, &options).unwrap_err();
    assert!(
        matches!(&err, Error::OverBudget { path, .. } if path == "a.py"),
        "{err:?}"
    );
}

#[test]
fn work_finished_before_a_failure_is_kept() {
    let (r, repo, dir) = setup();
    three_files(&r);
    // Takes well over the budget below, and well under the default budget.
    let mut hostile = String::from("x = ");
    hostile.push_str(&"(".repeat(HOSTILE_PARENS));
    r.write("h.py", hostile);
    let c = repo.resolve(&r.commit("c")).unwrap();
    let mut store = open_store(&dir);
    let tight = Options {
        file_budget_seconds: 0.03,
        ..Options::default()
    };
    let err = index_tree(&repo, &mut store, grammars(), &c, &tight).unwrap_err();
    assert!(matches!(&err, Error::OverBudget { .. }), "{err:?}");
    let is_stored = |p: &str| {
        let blob = r.git(&["rev-parse", &format!("HEAD:{p}")]);
        let raw: Vec<u8> = (0..blob.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&blob[i..i + 2], 16).unwrap())
            .collect();
        store.blob_defs(&raw, "python").unwrap().is_some()
    };
    // The hostile file never is. How many of the small ones finished within the tight
    // budget is the machine's business (all three, on any that is not starved): no
    // number is asserted, only that whatever finished is kept and not parsed again.
    assert!(!is_stored("h.py"));
    let stored = ["a.py", "b.py", "c/d.py"]
        .iter()
        .filter(|p| is_stored(p))
        .count() as u32;
    let s = index_tree(&repo, &mut store, grammars(), &c, &Options::default()).unwrap();
    assert_eq!((s.files, s.parsed, s.cached), (4, 4 - stored, stored));
}

/// About 1.5 s to analyse in a debug build, 0.2 s in a release build.
const HOSTILE_PARENS: usize = 16_000;
