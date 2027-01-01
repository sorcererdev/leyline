//! A language's data files change with no new normalisation version: the store is
//! still a cache. A store built under the old files answers every command as a fresh
//! store does, byte for byte; and a store built under the same files keeps what it has.
//!
//! The old files are a language built in the test and registered nowhere: the
//! registered language's grammar and data, with one capture of the tags query renamed,
//! so that the same source gives definitions of another kind. The store built from it
//! is what a binary with those data files would have left behind: every blob's
//! definitions as that language extracts them, and the history indexed from them.

mod common;

use std::path::Path;

use common::run_in;
use sorcerer_leyline_dupes::{ALIKE_RUN, Level, Params, definitions_with, report};
use sorcerer_leyline_history::params::DUPES_MIN_SIZE;
use sorcerer_leyline_history::{Options, Repo, index_history};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Grammars, Language, NoGrammar, Ready, analyze};
use sorcerer_leyline_store::{Oid, SqliteStore, Store};
use sorcerer_leyline_testkit::TestRepo;

/// The registered language the histories here are written in.
const NAME: &str = "python";
const CONFIG: &str = include_str!("../../../languages/python/language.toml");
const TAGS: &str = include_str!("../../../languages/python/tags.scm");

const TOTAL: &str = "def total(items):\n    result = 0\n    for item in items:\n        \
                     result += item.price * item.count\n    return result\n";

/// The language as it was before its tags query was edited, ready to parse: a function
/// was a `routine`.
fn old_ready() -> &'static Ready {
    let tags = TAGS.replace("@definition.function", "@definition.routine");
    assert_ne!(tags, TAGS);
    let grammar = testing::ready(NAME);
    let old = sorcerer_leyline_lang::for_test(NAME, grammar, CONFIG, &tags);
    Box::leak(Box::new(old))
}

/// The tests' grammars, with one language made for the test ready as it was made.
struct WithOld(&'static Ready);

impl Grammars for WithOld {
    fn ready(&self, language: &'static Language) -> Result<&'static Ready, NoGrammar> {
        if std::ptr::eq(language, self.0.language()) {
            Ok(self.0)
        } else {
            testing::grammars().ready(language)
        }
    }
}

/// A history of three commits, and every blob in it as (blob id, contents): `total` is
/// copied to another file in the second commit, and the third edits and renames.
fn history() -> (TestRepo, Vec<String>, Vec<(String, String)>) {
    let r = TestRepo::new();
    let mut commits = Vec::new();
    let mut blobs = Vec::new();
    let mut commit = |files: &[(&str, String)], message: &str| {
        for (path, contents) in files {
            r.write(path, contents);
        }
        commits.push(r.commit(message));
        for (path, contents) in files {
            let blob = r.git(&["rev-parse", &format!("HEAD:{path}")]);
            blobs.push((blob, contents.clone()));
        }
    };
    commit(
        &[
            ("a.py", format!("{TOTAL}\n\ndef small():\n    return 1\n")),
            ("b.py", "def other(x):\n    return x + 1\n".to_string()),
        ],
        "c0",
    );
    commit(&[("c.py", TOTAL.to_string())], "c1");
    commit(
        &[
            ("a.py", format!("{TOTAL}\n\ndef small():\n    return 2\n")),
            ("b.py", "def another(x):\n    return x + 1\n".to_string()),
        ],
        "c2",
    );
    (r, commits, blobs)
}

/// The store a binary with the old data files left at `path`: each blob's definitions
/// as `old` extracts them, recorded under `old`'s fingerprint, and the history indexed
/// with those definitions in the cache. Gives the number of commits processed.
fn store_built_under(
    old_ready: &'static Ready,
    path: &Path,
    r: &TestRepo,
    blobs: &[(String, String)],
) -> u32 {
    let old = old_ready.language();
    let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| {
            let data = if l.name == old.name {
                old.data_fingerprint()
            } else {
                l.data_fingerprint()
            };
            (l.name, l.config.normalization_version, data)
        })
        .collect();
    let mut store = SqliteStore::open(path, &languages).unwrap();
    for (blob, contents) in blobs {
        let defs = analyze(old_ready, contents.as_bytes());
        assert!(defs.defs.iter().any(|d| d.kind == "routine"));
        assert!(defs.defs.iter().all(|d| d.kind != "function"));
        let blob = Oid::from_hex(blob).unwrap();
        store.put_blob_defs(&[(blob.0.clone(), defs)]).unwrap();
        // Opened under the same fingerprint again, the store would keep them.
        assert!(store.blob_defs(&blob.0, old.name).unwrap().is_some());
    }
    let repo = Repo::discover(r.path()).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    let summary = index_history(
        &repo,
        &mut store,
        testing::grammars(),
        &[head],
        &Options::default(),
    )
    .unwrap();
    summary.processed
}

#[test]
fn a_store_built_under_other_language_data_answers_as_a_fresh_one() {
    let old_ready = old_ready();
    let old = old_ready.language();
    let real = sorcerer_leyline_lang::by_name(NAME).unwrap();
    assert_eq!(
        old.config.normalization_version,
        real.config.normalization_version
    );
    assert_ne!(old.data_fingerprint(), real.data_fingerprint());
    let (r, commits, blobs) = history();
    let dir = tempfile::tempdir().unwrap();
    let c0 = commits[0].as_str();
    let commands: [&[&str]; 13] = [
        &["defs"],
        &["defs", "--json"],
        &["show", "c.py:total"],
        &["show", "c.py:total", "--json"],
        &["index"],
        &["index", "--json"],
        &["lineage", "c.py:total"],
        &["lineage", "c.py:total", "--json"],
        &["lineage", "b.py:another", "--all"],
        &["diff", c0, "--no-deps"],
        &["diff", c0, "--json", "--no-deps"],
        &["dupes"],
        &["dupes", "--json"],
    ];
    for (n, args) in commands.iter().enumerate() {
        let fresh = run_in(&dir.path().join(format!("fresh{n}.db")), &r, args, 0);
        let stale = dir.path().join(format!("stale{n}.db"));
        assert_eq!(store_built_under(old_ready, &stale, &r, &blobs), 3);
        let answer = run_in(&stale, &r, args, 0);
        assert_eq!(answer.stdout, fresh.stdout, "{args:?}");
        assert_eq!(answer.stderr, fresh.stderr, "{args:?}");
        // And the store is left as a fresh one would be: the next command agrees too.
        for next in [&["defs"][..], &["lineage", "c.py:total"][..]] {
            let again = run_in(&stale, &r, next, 0);
            let expected = run_in(&dir.path().join(format!("fresh{n}.db")), &r, next, 0);
            assert_eq!(again.stdout, expected.stdout, "{next:?} after {args:?}");
        }
    }
    // What the comparison rests on: the fresh answers show what the old data hid.
    let fresh = dir.path().join("fresh0.db");
    let defs = run_in(&fresh, &r, &["defs"], 0).stdout;
    assert!(
        defs.contains("function") && !defs.contains("routine"),
        "{defs}"
    );
    let lineage = run_in(&fresh, &r, &["lineage", "c.py:total"], 0).stdout;
    assert!(lineage.contains("copied from a.py:total"), "{lineage}");
    let dupes = run_in(&fresh, &r, &["dupes"], 0).stdout;
    assert!(dupes.contains("c.py:total"), "{dupes}");
}

/// The same data files: a second run parses nothing and processes no commit, which the
/// commands say on stderr.
#[test]
fn a_store_built_under_the_same_language_data_is_kept() {
    let (r, _, _) = history();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    let cold = run_in(&store, &r, &["defs"], 0).stderr;
    assert!(cold.contains("(3 parsed, 0 cached)"), "{cold}");
    let cold = run_in(&store, &r, &["index"], 0).stderr;
    assert!(cold.contains("(3 processed, 0 already done)"), "{cold}");
    for _ in 0..2 {
        let warm = run_in(&store, &r, &["defs"], 0).stderr;
        assert!(warm.contains("(0 parsed, 3 cached)"), "{warm}");
        let warm = run_in(&store, &r, &["index"], 0).stderr;
        assert!(warm.contains("(0 processed, 3 already done)"), "{warm}");
    }
}

/// `dupes` for a language with no `likeness.toml` and no `tests.toml`: no literal is a
/// value and no file is test code, so a copy under `tests/` is reported as code, and a
/// copy with one number changed is no copy at the values level.
#[test]
fn dupes_runs_for_a_language_with_no_likeness_or_tests_data() {
    let old_ready = old_ready();
    let old = old_ready.language();
    assert!(old.test_paths().is_empty());
    let (r, _, blobs) = history();
    r.write("tests/test_c.py", TOTAL);
    r.write("d.py", TOTAL.replace("result = 0", "result = 1"));
    r.commit("c3");
    let mut blobs = blobs;
    for path in ["tests/test_c.py", "d.py"] {
        let blob = r.git(&["rev-parse", &format!("HEAD:{path}")]);
        let contents = std::fs::read_to_string(r.path().join(path)).unwrap();
        blobs.push((blob, contents));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old.db");
    assert_eq!(store_built_under(old_ready, &path, &r, &blobs), 4);
    let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| {
            let data = if l.name == old.name {
                old.data_fingerprint()
            } else {
                l.data_fingerprint()
            };
            (l.name, l.config.normalization_version, data)
        })
        .collect();
    let store = SqliteStore::open(&path, &languages).unwrap();
    let repo = Repo::discover(r.path()).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    let defs = definitions_with(
        &repo,
        &store,
        &WithOld(old_ready),
        &head,
        &Options::default(),
        ALIKE_RUN,
        &|name| (name == old.name).then_some(old),
    )
    .unwrap();
    assert!(defs.iter().all(|d| !d.test));
    assert!(defs.iter().any(|d| d.kind == "routine"));
    let found = report(&defs, Level::Alike, &Params::new(u64::from(DUPES_MIN_SIZE)));
    assert!(found.tests.families.is_empty());
    let families: Vec<(Level, Vec<&str>)> = found
        .code
        .families
        .iter()
        .map(|f| {
            let members = f.members.iter().map(|m| defs[m.def].address.as_str());
            (f.level, members.collect())
        })
        .collect();
    assert_eq!(
        families,
        [(
            Level::Identical,
            vec!["a.py:total", "c.py:total", "tests/test_c.py:total"]
        )]
    );
}
