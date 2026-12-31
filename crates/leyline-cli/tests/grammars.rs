//! Where the program's grammars come from, run as users run it: `LEYLINE_GRAMMARS` names
//! the only folder a grammar is loaded from, and a repository has no say in it.

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use common::{Out, run_in_env_any};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_testkit::TestRepo;

/// A repository of one Python file over two commits.
fn python_repo() -> TestRepo {
    let r = TestRepo::new();
    r.write("src/app.py", "def total(items):\n    return 0\n");
    r.commit("one");
    r.write(
        "src/app.py",
        "def total(items):\n    return 0\n\ndef mean(items):\n    return 1\n",
    );
    r.commit("two");
    r
}

/// `args` on `r` with the store `store` and `LEYLINE_GRAMMARS` naming `grammars`: the
/// output and the code.
fn run(r: &TestRepo, store: &Path, grammars: &Path, args: &[&str]) -> (Out, i32) {
    let env = [("LEYLINE_GRAMMARS", OsString::from(grammars))];
    run_in_env_any(store, r, args, &env)
}

/// Every file and folder under `dir` with its bytes (a folder's are empty), sorted.
fn contents(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(at) = todo.pop() {
        for entry in std::fs::read_dir(&at).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                todo.push(path.clone());
                found.push((path, Vec::new()));
            } else {
                let bytes = std::fs::read(&path).unwrap();
                found.push((path, bytes));
            }
        }
    }
    found.sort();
    found
}

/// Review Focus 2: with an empty folder, each command that parses stops as for a store
/// that cannot be opened, names the folder and the language, prints nothing on stdout and
/// leaves no store behind; a command that parses nothing answers.
#[test]
fn a_grammar_not_in_the_folder_stops_what_parses_and_nothing_else() {
    let r = python_repo();
    let empty = tempfile::tempdir().unwrap();

    let foreign = tempfile::tempdir().unwrap();
    let not_a_store = foreign.path().join("store.db");
    std::fs::write(&not_a_store, "this is not a store\n").unwrap();
    let (_, cannot_open) = run(&r, &not_a_store, &testing::grammars_folder(), &["defs"]);
    assert_ne!(cannot_open, 0);

    let said = format!(
        "leyline: the python grammar could not be had: {} has no python grammar",
        empty.path().display()
    );
    let stores = tempfile::tempdir().unwrap();
    let store = stores.path().join("store.db");
    for args in [&["defs"][..], &["index"], &["diff", "HEAD~1", "HEAD"]] {
        let (out, code) = run(&r, &store, empty.path(), args);
        assert_eq!(code, cannot_open, "{args:?}: {}", out.stderr);
        assert!(
            out.stderr.lines().any(|l| l == said),
            "{args:?}: {}",
            out.stderr
        );
        assert_eq!(out.stdout, "", "{args:?}");
    }
    assert_eq!(
        contents(empty.path()),
        Vec::new(),
        "nothing was put in the folder"
    );
    // The store the three runs opened holds nothing they read: with the grammars, it
    // indexes and answers exactly as a store that was never opened.
    let fresh = tempfile::tempdir().unwrap();
    let grammars = testing::grammars_folder();
    let (after, code) = run(&r, &store, &grammars, &["defs"]);
    assert_eq!(code, 0, "{}", after.stderr);
    let (new, _) = run(&r, &fresh.path().join("store.db"), &grammars, &["defs"]);
    assert_eq!(after.stdout, new.stdout);
    assert_eq!(after.stderr, new.stderr);

    let stores = tempfile::tempdir().unwrap();
    let store = stores.path().join("store.db");
    for args in [&["doctor"][..], &["--help"]] {
        let (out, code) = run(&r, &store, empty.path(), args);
        assert_eq!(code, 0, "{args:?}: {}", out.stderr);
        assert!(!out.stdout.is_empty(), "{args:?}");
    }
    assert_eq!(contents(empty.path()), Vec::new());
}

/// Review Focus 1: a repository that carries a language file of its own for Python, with
/// another pin, is answered as one without it, and the grammar folder is as it was.
#[test]
fn a_repositorys_own_language_folder_changes_nothing() {
    let folder = testing::grammars_folder();
    let before = contents(&folder);
    let plain = python_repo();
    let own = python_repo();
    own.write(
        ".sorcerer/languages/python/language.toml",
        "name = \"python\"\nfiles = [\"*.py\"]\n\
         grammar = { git = \"https://example.invalid/tree-sitter-python\", \
         rev = \"0123456789abcdef0123456789abcdef01234567\" }\n",
    );
    own.commit("its own python");

    let answer = |r: &TestRepo| {
        let stores = tempfile::tempdir().unwrap();
        let (out, code) = run(
            r,
            &stores.path().join("store.db"),
            &folder,
            &["defs", "src/app.py"],
        );
        assert_eq!(code, 0, "{}", out.stderr);
        out.stdout
    };
    let expected = answer(&plain);
    assert!(expected.contains("mean"), "{expected}");
    assert_eq!(answer(&own), expected);
    assert!(contents(&folder) == before, "the grammar folder changed");
}
