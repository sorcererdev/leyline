//! Where the program's grammars come from, run as users run it: `LEYLINE_GRAMMARS` names
//! the only folder a grammar is loaded from, and a repository has no say in it.

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use common::{Out, run_in_env_any};
use serde_json::{Value, json};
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

/// `doctor`'s text and JSON with `LEYLINE_GRAMMARS` naming `grammars`, each exiting 0
/// with nothing on stderr.
fn doctor_of(r: &TestRepo, grammars: &Path) -> (String, Value) {
    let stores = tempfile::tempdir().unwrap();
    let store = stores.path().join("store.db");
    let (text, code) = run(r, &store, grammars, &["doctor"]);
    assert_eq!((code, text.stderr.as_str()), (0, ""), "the text");
    let (json, code) = run(r, &store, grammars, &["doctor", "--json"]);
    assert_eq!((code, json.stderr.as_str()), (0, ""), "the JSON");
    let parsed =
        serde_json::from_str(&json.stdout).unwrap_or_else(|e| panic!("{e}: {}", json.stdout));
    (text.stdout, parsed)
}

/// The grammar lines of `doctor`'s text, in order.
fn grammar_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| l.starts_with("  grammar: "))
        .collect()
}

/// The `grammar` of each language of `doctor --json`, by name.
fn grammars_json(v: &Value) -> Vec<(String, Value)> {
    v["languages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["language"].as_str().unwrap().to_string(),
                l["grammar"].clone(),
            )
        })
        .collect()
}

/// A folder that has the Python library and no other: `doctor` says Python's is there
/// and where, and every other is not in the folder, in text and JSON, each line after
/// its language's own; and the folder is byte for byte as it was.
#[test]
fn doctor_says_which_grammars_are_in_the_folder() {
    let r = python_repo();
    let folder = tempfile::tempdir().unwrap();
    let python = common::tests_grammar("python");
    let file = python.file_name().unwrap();
    std::fs::copy(&python, folder.path().join(file)).unwrap();
    let before = contents(folder.path());

    let (text, json) = doctor_of(&r, folder.path());
    let there = folder.path().join(file);
    let not_in = format!("  grammar: not in {}", folder.path().display());
    let mut expected: Vec<(&str, String)> = sorcerer_leyline_lang::all()
        .iter()
        .map(|language| {
            let line = if language.name == "python" {
                format!("  grammar: there ({})", there.display())
            } else {
                not_in.clone()
            };
            (language.name, line)
        })
        .collect();
    expected.sort();
    let lines: Vec<&str> = expected.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(grammar_lines(&text), lines, "{text}");
    // Each after its own language's lines: Python's just before Rust's first line, and
    // the last language's last.
    assert!(
        text.contains(&format!("  grammar: there ({})\nrust: ", there.display())),
        "{text}"
    );
    assert!(
        text.ends_with(&format!("typescript: no indexer\n{not_in}\n")),
        "{text}"
    );

    let expected_json: Vec<(String, Value)> = expected
        .iter()
        .map(|(name, _)| {
            let grammar = if *name == "python" {
                json!({ "state": "there", "path": there.display().to_string(), "why": null })
            } else {
                let theirs = common::tests_grammar(name);
                let would_be = folder.path().join(theirs.file_name().unwrap());
                json!({ "state": "absent", "path": would_be.display().to_string(), "why": null })
            };
            (name.to_string(), grammar)
        })
        .collect();
    assert_eq!(grammars_json(&json), expected_json);
    assert!(contents(folder.path()) == before, "the folder changed");
}

/// `LEYLINE_GRAMMARS` naming an empty folder, or one that is not there: `doctor` answers,
/// saying each grammar is not in it, and makes nothing.
#[test]
fn doctor_answers_with_an_empty_or_missing_folder() {
    let r = python_repo();
    let empty = tempfile::tempdir().unwrap();
    let missing = empty.path().join("missing");
    for folder in [empty.path(), missing.as_path()] {
        let (text, json) = doctor_of(&r, folder);
        let not_in = format!("  grammar: not in {}", folder.display());
        let count = sorcerer_leyline_lang::all().len();
        assert_eq!(grammar_lines(&text), vec![not_in.as_str(); count], "{text}");
        for (name, grammar) in grammars_json(&json) {
            assert_eq!(grammar["state"], "absent", "{name}");
            let path = PathBuf::from(grammar["path"].as_str().unwrap());
            assert_eq!(path.parent(), Some(folder), "{name}");
            assert_eq!(grammar["why"], Value::Null, "{name}");
        }
    }
    assert_eq!(contents(empty.path()), Vec::new(), "nothing was made");
}

/// With the tests' folder, every grammar is there; the folder is byte for byte as it was.
#[test]
fn doctor_says_every_grammar_of_the_tests_folder_is_there() {
    let r = python_repo();
    let folder = testing::grammars_folder();
    let before = contents(&folder);
    let (text, json) = doctor_of(&r, &folder);
    let mut names: Vec<&str> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| l.name)
        .collect();
    names.sort_unstable();
    let lines: Vec<String> = names
        .iter()
        .map(|n| common::grammar_there_line(n).trim_end().to_string())
        .collect();
    assert_eq!(grammar_lines(&text), lines, "{text}");
    for (name, grammar) in grammars_json(&json) {
        assert_eq!(grammar, common::grammar_there_json(&name), "{name}");
    }
    assert!(contents(&folder) == before, "the tests' folder changed");
}

/// `args` run from inside `r` (no `-C`), with the store `store` and `LEYLINE_GRAMMARS`
/// set to `grammars` as given, relative or not: the output and the code.
fn run_from_inside(r: &TestRepo, store: &Path, grammars: &str, args: &[&str]) -> (Out, i32) {
    let home = tempfile::tempdir().unwrap();
    let out = common::leyline_program()
        .current_dir(r.path())
        .env("LEYLINE_SCIP_PYTHON", common::NO_INDEXER)
        .env("LEYLINE_HOME", home.path())
        .env("LEYLINE_GRAMMARS", grammars)
        .arg("--store")
        .arg(store)
        .args(args)
        .output()
        .unwrap();
    let code = out.status.code().expect("the binary exits with a code");
    let out = Out {
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    };
    (out, code)
}

/// A relative `LEYLINE_GRAMMARS` would be read from the directory leyline runs in,
/// normally the repository being read, which could carry a library there: it is refused.
/// A command that parses stops saying so, though the repository holds the tests' own
/// Python library at that relative place; `doctor` answers, saying each grammar is not
/// known and why; nothing is loaded.
#[test]
fn a_relative_folder_is_refused_and_a_planted_library_is_not_loaded() {
    let r = python_repo();
    let relative = "planted/grammars";
    let python = common::tests_grammar("python");
    let planted = r.path().join(relative);
    std::fs::create_dir_all(&planted).unwrap();
    std::fs::copy(&python, planted.join(python.file_name().unwrap())).unwrap();
    r.commit("a library of its own");
    let before = contents(&planted);

    let why = format!("LEYLINE_GRAMMARS must be an absolute path, and it is \"{relative}\"");
    let stores = tempfile::tempdir().unwrap();
    let store = stores.path().join("store.db");
    let (out, code) = run_from_inside(&r, &store, relative, &["defs", "src/app.py"]);
    assert_eq!(code, 1, "{}", out.stderr);
    let said = format!("leyline: the python grammar could not be had: {why}");
    assert!(out.stderr.lines().any(|l| l == said), "{}", out.stderr);
    assert_eq!(out.stdout, "");

    let (out, code) = run_from_inside(&r, &store, relative, &["doctor"]);
    assert_eq!((code, out.stderr.as_str()), (0, ""), "{}", out.stdout);
    let not_known = format!("  grammar: not known ({why})");
    let count = sorcerer_leyline_lang::all().len();
    assert_eq!(
        grammar_lines(&out.stdout),
        vec![not_known.as_str(); count],
        "{}",
        out.stdout
    );
    assert!(contents(&planted) == before, "the planted folder changed");
}
