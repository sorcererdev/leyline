//! `montjoie diff` with the dependency half (design 8.7): scripted histories whose
//! commits each name their index in `.fake-index`, and the fake indexer found through
//! the child's environment.
#![cfg(unix)]

mod common;

use std::ffi::OsString;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use common::{History, NO_INDEXER, Out, run_in_env};
use montjoie_deps::testing::{At, FakeIndex};
use serde_json::{Value, json};

/// A reference of an index: the leaf `text` numbered `n` in the file `path` refers to
/// the definition or module at the address.
type Ref<'a> = (&'a str, &'a str, usize, &'a str);

fn python() -> &'static montjoie_lang::Language {
    montjoie_lang::by_name("python").expect("python is registered")
}

/// The index of the Python files of a tree, with these references.
fn index(files: &[(&str, &str)], refs: &[Ref]) -> Vec<u8> {
    let sources: Vec<(&str, &str)> = files
        .iter()
        .copied()
        .filter(|(p, _)| p.ends_with(".py"))
        .collect();
    refs.iter()
        .fold(
            FakeIndex::new(python(), &sources),
            |index, &(path, text, n, to)| index.refer(At(path, text, n), to),
        )
        .scip()
}

/// Writes `files`, removes `gone`, gives the fake indexer the tree's index under `key`
/// and commits.
fn commit(h: &mut History, key: &str, files: &[(&str, &str)], gone: &[&str], refs: &[Ref]) {
    for path in gone {
        h.remove(path);
    }
    for (path, text) in files {
        h.write(path, text);
    }
    h.fake(key, index(files, refs));
    h.commit(key);
}

/// `diff ARGS --json` parsed, with `from` and `to` removed.
fn parsed(out: &Out) -> Value {
    let mut v: Value =
        serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout));
    let o = v.as_object_mut().unwrap();
    o.remove("from").expect("from");
    o.remove("to").expect("to");
    v
}

/// A program at `dir/name` that says `fake 1.0` when asked its version and otherwise
/// runs `body`.
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let text = format!(
        "#!/bin/sh\n\
         for a in \"$@\"; do\n\
         \x20 if [ \"$a\" = --version ]; then echo 'fake 1.0'; exit 0; fi\n\
         done\n\
         {body}\n"
    );
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// The variables that make `program` the indexer found.
fn indexer_env(program: &Path) -> Vec<(&'static str, OsString)> {
    vec![
        ("MONTJOIE_SCIP_PYTHON", program.as_os_str().to_owned()),
        ("MONTJOIE_NODE", OsString::from("/bin/sh")),
    ]
}

const F: &str = "def f():\n    return 1\n";
const F_EDITED: &str = "def f():\n    return 2\n";
/// `g` calls `f`, and `h` calls `g` and `extra`, which the index does not resolve.
const GH: &str =
    "from a import f\n\n\ndef g():\n    return f()\n\n\ndef h():\n    return g() + extra()\n";
const GH_REFS: [Ref; 2] = [("b.py", "f", 2, "a.py:f"), ("b.py", "g", 2, "b.py:g")];

/// Two files; the second commit edits `f`, which `g` calls, which `h` calls.
fn edit_with_callers() -> History {
    let mut h = History::new();
    commit(&mut h, "a", &[("a.py", F), ("b.py", GH)], &[], &GH_REFS);
    commit(
        &mut h,
        "b",
        &[("a.py", F_EDITED), ("b.py", GH)],
        &[],
        &GH_REFS,
    );
    h
}

const G: &str = "from a import f\n\n\ndef g():\n    return f()\n";

/// The second commit renames `f` to `f2` and its caller follows.
fn rename() -> History {
    let mut h = History::new();
    commit(
        &mut h,
        "a",
        &[("a.py", F), ("b.py", G)],
        &[],
        &[("b.py", "f", 2, "a.py:f")],
    );
    let f2 = F.replace("def f(", "def f2(");
    let g2 = G
        .replace("import f\n", "import f2\n")
        .replace("f()", "f2()");
    commit(
        &mut h,
        "b",
        &[("a.py", &f2), ("b.py", &g2)],
        &[],
        &[("b.py", "f2", 2, "a.py:f2")],
    );
    h
}

/// The second commit moves the module `a` to `c` and its importer follows.
fn module_move() -> History {
    let mut h = History::new();
    commit(
        &mut h,
        "a",
        &[("a.py", F), ("b.py", G)],
        &[],
        &[("b.py", "f", 2, "a.py:f")],
    );
    let g2 = G.replace("from a import", "from c import");
    commit(
        &mut h,
        "b",
        &[("c.py", F), ("b.py", &g2)],
        &["a.py"],
        &[("b.py", "f", 2, "c.py:f")],
    );
    h
}

/// The `dependency_half` entry of Python for the fake indexer, with `b`'s totals.
fn python_ok(names: u64, unresolved: u64) -> Value {
    json!({
        "language": "python", "status": "ok", "reason": null,
        "indexer": "scip-python", "version": "fake 1.0", "mode": "isolated",
        "names": names, "unresolved": unresolved
    })
}

/// The `dependency_half` entry of a language that does not have the half.
fn python_not(status: &str, reason: &str) -> Value {
    json!({
        "language": "python", "status": status, "reason": reason,
        "indexer": null, "version": null, "mode": null, "names": null, "unresolved": null
    })
}

const NOT_FOUND: &str = "scip-python was not found; set MONTJOIE_SCIP_PYTHON or put it on PATH";

#[test]
fn diff_lists_a_caller_with_its_cause() {
    let h = edit_with_callers();
    let v = parsed(&h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0));
    assert_eq!(
        v,
        json!({
            "added": [],
            "removed": [],
            "changed": [{
                "address": "a.py:f", "from": null, "kind": "body_changed",
                "renaming": [], "guess": null
            }],
            "reordered": [],
            "moved": [],
            "references_updated": [],
            "formatting_only_files": 0,
            "dependency_half": { "languages": [python_ok(5, 1)] },
            "through_dependency": {
                "total": 2,
                "causes": [{
                    "cause": "a.py:f", "affected": 2, "direct": 1,
                    "definitions": [
                        { "address": "b.py:g", "from": null, "direct": true, "guess": null },
                        { "address": "b.py:h", "from": null, "direct": false, "guess": null }
                    ]
                }],
                "unattributed": []
            }
        })
    );
    let human = h.run_fake(&["diff", "HEAD~1"], 0).stdout;
    assert_eq!(
        human,
        "Changed (1)\n\
         \x20 a.py:f  body changed\n\
         Changed through a dependency (2)\n\
         \x20 because a.py:f changed: 2 definitions, 1 of them direct\n\
         References updated only: 0\n\
         Formatting, comments and docs only: 0 files\n\
         Dependencies: python by scip-python fake 1.0, isolated; 1 of 5 names not resolved.\n"
    );
}

/// `f` is edited and `e` removed: `g` and `h` are under `f`, `k`, which called `e`, has
/// no cause.
fn edit_and_removal() -> History {
    let e = "def e():\n    return 3\n";
    let k = "from a import e\n\n\ndef k():\n    return e()\n";
    let mut h = History::new();
    commit(
        &mut h,
        "a",
        &[("a.py", &format!("{F}\n\n{e}")), ("b.py", GH), ("c.py", k)],
        &[],
        &[GH_REFS[0], GH_REFS[1], ("c.py", "e", 2, "a.py:e")],
    );
    commit(
        &mut h,
        "b",
        &[("a.py", F_EDITED), ("b.py", GH), ("c.py", k)],
        &[],
        &GH_REFS,
    );
    h
}

#[test]
fn all_lists_the_definitions_under_each_cause() {
    let h = edit_and_removal();
    let head = "Removed (1)\n\
                \x20 a.py:e\n\
                Changed (1)\n\
                \x20 a.py:f  body changed\n\
                Changed through a dependency (3)\n\
                \x20 because a.py:f changed: 2 definitions, 1 of them direct\n";
    let tail = "References updated only: 0\n\
                Formatting, comments and docs only: 0 files\n\
                Dependencies: python by scip-python fake 1.0, isolated; 2 of 8 names not resolved.\n";
    assert_eq!(
        h.run_fake(&["diff", "HEAD~1"], 0).stdout,
        format!("{head}  no changed definition found: 1\n{tail}")
    );
    assert_eq!(
        h.run_fake(&["diff", "HEAD~1", "--all"], 0).stdout,
        format!(
            "{head}    b.py:g\n    b.py:h\n  no changed definition found: 1\n    c.py:k\n{tail}"
        )
    );
}

/// The seven lists the syntactic diff makes, each written as JSON.
fn syntactic(v: &Value) -> Vec<String> {
    [
        "added",
        "removed",
        "changed",
        "reordered",
        "moved",
        "references_updated",
        "formatting_only_files",
    ]
    .iter()
    .map(|k| serde_json::to_string(&v[*k]).unwrap())
    .collect()
}

#[test]
fn the_syntactic_lists_do_not_depend_on_the_half() {
    for (name, h) in [
        ("an edit with callers", edit_with_callers()),
        ("a rename", rename()),
        ("a module move", module_move()),
    ] {
        let args = ["diff", "HEAD~1", "HEAD", "--json"];
        let store = |n: &str| h.tools().join(format!("{n}.db"));
        let no_deps = parsed(&run_in_env(
            &store("no-deps"),
            &h.r,
            &["diff", "HEAD~1", "HEAD", "--json", "--no-deps"],
            0,
            &[],
        ));
        let missing = parsed(&run_in_env(
            &store("missing"),
            &h.r,
            &args,
            0,
            &[
                ("MONTJOIE_SCIP_PYTHON", OsString::from(NO_INDEXER)),
                ("PATH", OsString::from("/usr/bin:/bin")),
            ],
        ));
        let with = parsed(&run_in_env(&store("with"), &h.r, &args, 0, &h.fake_env()));
        assert_eq!(
            no_deps["dependency_half"]["languages"][0]["status"], "skipped",
            "{name}"
        );
        assert_eq!(
            missing["dependency_half"]["languages"][0]["status"], "unavailable",
            "{name}"
        );
        assert_eq!(
            with["dependency_half"]["languages"][0]["status"], "ok",
            "{name}"
        );
        assert_eq!(syntactic(&no_deps), syntactic(&missing), "{name}");
        assert_eq!(syntactic(&no_deps), syntactic(&with), "{name}");
        if name != "an edit with callers" {
            assert_eq!(with["through_dependency"]["total"], 0, "{name}");
        }
    }
}

#[test]
fn no_deps_says_skipped() {
    let h = edit_with_callers();
    let out = h.run_fake(&["diff", "HEAD~1", "HEAD", "--json", "--no-deps"], 0);
    let v = parsed(&out);
    assert_eq!(
        v["dependency_half"],
        json!({ "languages": [python_not("skipped", "--no-deps was given")] })
    );
    assert_eq!(v["through_dependency"], Value::Null);
    assert_eq!(h.fake_runs(), 0);
    let human = h.run_fake(&["diff", "HEAD~1", "--no-deps"], 0).stdout;
    assert!(!human.contains("Changed through a dependency"), "{human}");
    assert!(
        human.ends_with("Dependencies: python: --no-deps was given.\n"),
        "{human}"
    );
    assert_eq!(h.fake_runs(), 0);
}

#[test]
fn a_missing_indexer_says_how_to_get_it() {
    let h = edit_with_callers();
    let v = h.diff("HEAD~1", "HEAD");
    assert_eq!(
        v["dependency_half"],
        json!({ "languages": [python_not("unavailable", NOT_FOUND)] })
    );
    assert_eq!(v["through_dependency"], Value::Null);
    let human = h.run(&["diff", "HEAD~1"]).stdout;
    assert!(!human.contains("Changed through a dependency"), "{human}");
    assert!(
        human.ends_with(&format!("Dependencies: python: {NOT_FOUND}.\n")),
        "{human}"
    );
}

#[test]
fn a_failing_indexer_gives_the_syntactic_answer_and_the_reason() {
    let h = edit_with_callers();
    let failing = script(
        h.tools(),
        "failing",
        "echo 'first line' >&2\necho 'cannot read the project' >&2\nexit 3",
    );
    let env = indexer_env(&failing);
    let v = parsed(&run_in_env(
        &h.store(),
        &h.r,
        &["diff", "HEAD~1", "HEAD", "--json"],
        0,
        &env,
    ));
    assert_eq!(v["changed"][0]["address"], "a.py:f");
    assert_eq!(
        v["dependency_half"],
        json!({ "languages": [python_not(
            "unavailable",
            "scip-python failed: cannot read the project"
        )] })
    );
    assert_eq!(v["through_dependency"], Value::Null);
    let human = run_in_env(&h.store(), &h.r, &["diff", "HEAD~1"], 0, &env).stdout;
    assert!(human.starts_with("Changed (1)\n"), "{human}");
    assert!(
        human.ends_with("Dependencies: python: scip-python failed: cannot read the project.\n"),
        "{human}"
    );
}

#[test]
fn an_indexer_over_budget() {
    let h = edit_with_callers();
    let sleeping = script(h.tools(), "sleeping", "exec /bin/sleep 30");
    let started = std::time::Instant::now();
    let v = parsed(&run_in_env(
        &h.store(),
        &h.r,
        &["diff", "HEAD~1", "HEAD", "--json", "--indexer-budget", "1"],
        0,
        &indexer_env(&sleeping),
    ));
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    assert_eq!(
        v["dependency_half"],
        json!({ "languages": [python_not(
            "unavailable",
            "scip-python took longer than 1 s (--indexer-budget)"
        )] })
    );
    assert_eq!(v["through_dependency"], Value::Null);
}

#[test]
fn the_second_diff_does_not_run_the_indexer() {
    let h = edit_with_callers();
    let first = h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0);
    assert_eq!(h.fake_runs(), 2);
    let short = |rev: &str| h.r.git(&["rev-parse", rev])[..12].to_string();
    for rev in ["HEAD~1", "HEAD"] {
        let line = format!("running scip-python on {}…\n", short(rev));
        assert!(first.stderr.contains(&line), "{line} in {}", first.stderr);
    }
    let second = h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0);
    assert_eq!(h.fake_runs(), 2);
    assert!(!second.stderr.contains("running"), "{}", second.stderr);
    assert_eq!(first.stdout, second.stdout);
}

#[test]
fn the_same_tree_at_both_ends() {
    let h = edit_with_callers();
    let v = parsed(&h.run_fake(&["diff", "HEAD", "HEAD", "--json"], 0));
    assert_eq!(v["dependency_half"]["languages"][0]["status"], "ok");
    assert_eq!(
        v["through_dependency"],
        json!({ "total": 0, "causes": [], "unattributed": [] })
    );
    assert_eq!(h.fake_runs(), 1);
    // A commit with the tree of HEAD: still one run.
    h.r.git(&["commit", "--allow-empty", "-m", "same tree"]);
    let v = parsed(&h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0));
    assert_eq!(v["through_dependency"]["total"], 0);
    assert_eq!(h.fake_runs(), 1);
}

#[test]
fn no_file_of_an_indexed_language() {
    let mut h = History::new();
    h.write("A.hs", "module A where\n\nf :: Int\nf = 1\n");
    h.commit("one");
    h.write("A.hs", "module A where\n\nf :: Int\nf = 2\n");
    h.commit("two");
    let v = parsed(&h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0));
    assert_eq!(
        v["dependency_half"],
        json!({ "languages": [{
            "language": "haskell", "status": "none", "reason": "no indexer for this language",
            "indexer": null, "version": null, "mode": null, "names": null, "unresolved": null
        }] })
    );
    assert_eq!(v["through_dependency"], Value::Null);
    assert_eq!(h.fake_runs(), 0);
    let human = h.run_fake(&["diff", "HEAD~1"], 0).stdout;
    assert!(
        human.ends_with(
            "Formatting, comments and docs only: 0 files\n\
             Dependencies: haskell: no indexer for this language.\n"
        ),
        "{human}"
    );
}

#[test]
fn diff_json_is_the_same_from_two_stores_and_thread_counts() {
    let h = edit_and_removal();
    let one = tempfile::tempdir().unwrap();
    let two = tempfile::tempdir().unwrap();
    let args = ["diff", "HEAD~1", "HEAD", "--json"];
    let mut single = h.fake_env();
    single.push(("RAYON_NUM_THREADS", OsString::from("1")));
    let a = run_in_env(&one.path().join("x/s.db"), &h.r, &args, 0, &single).stdout;
    let b = run_in_env(&two.path().join("s.db"), &h.r, &args, 0, &h.fake_env()).stdout;
    assert_eq!(h.fake_runs(), 4);
    assert_eq!(a, b);
    assert_eq!(
        parsed(&Out {
            stdout: a,
            stderr: String::new()
        })["through_dependency"]["total"],
        3
    );
}

#[test]
fn a_bad_budget_is_refused() {
    let h = edit_with_callers();
    for budget in ["0", "-1", "ten", "1.5"] {
        let out = run_in_env(
            &h.store(),
            &h.r,
            &["diff", "HEAD~1", "--indexer-budget", budget],
            2,
            &h.fake_env(),
        );
        assert!(out.stdout.is_empty(), "{budget}: {}", out.stdout);
    }
    assert_eq!(h.fake_runs(), 0);
}
