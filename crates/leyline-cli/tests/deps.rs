//! `leyline diff` with the dependency half (design 8.7): scripted histories whose
//! commits each name their index in `.fake-index.pyi`, and the fake indexer found through
//! the child's environment. The indexers, the installer and the helper are stand-ins (see
//! the testkit's `StandIn`).

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use common::{History, NO_INDEXER, Out, after_progress, run_in_env};
use serde_json::{Value, json};
use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_platform::{paths, testing};
use sorcerer_leyline_testkit::{StandIn, copy_stand_in, helper_program};

/// A reference of an index: the leaf `text` numbered `n` in the file `path` refers to
/// the definition or module at the address.
type Ref<'a> = (&'a str, &'a str, usize, &'a str);

fn python() -> &'static sorcerer_leyline_lang::Language {
    sorcerer_leyline_lang::by_name("python").expect("python is registered")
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

/// A stand-in at `dir/name` that says `fake 1.0` when asked its version; the caller adds
/// what it does when run and writes it.
fn indexer(dir: &Path, name: &str) -> StandIn {
    let mut stand_in = StandIn::new(dir, name);
    stand_in.version("fake 1.0");
    stand_in
}

/// The variables that make `program` the indexer found, with `h`'s helper.
fn indexer_env(h: &History, program: &Path) -> Vec<(&'static str, OsString)> {
    vec![
        ("LEYLINE_SCIP_PYTHON", program.as_os_str().to_owned()),
        ("LEYLINE_NODE", h.node().as_os_str().to_owned()),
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
    python_ok_distrusted(names, unresolved, 0)
}

/// [`python_ok`] with a count of names the index said were definitions of another name.
fn python_ok_distrusted(names: u64, unresolved: u64, distrusted: u64) -> Value {
    json!({
        "language": "python", "status": "ok", "reason": null,
        "indexer": "scip-python", "version": "fake 1.0", "mode": "isolated",
        "names": names, "unresolved": unresolved, "distrusted": distrusted, "recovered": 0,
        "files_not_covered": []
    })
}

/// A language's entry `entry` as `diff` gives it, which says what is not covered at the
/// revision compared from too: here nothing.
fn in_diff(mut entry: Value) -> Value {
    entry["files_not_covered_from"] = json!([]);
    entry
}

/// The `dependency_half` entry of a language that does not have the half.
fn python_not(status: &str, reason: &str) -> Value {
    json!({
        "language": "python", "status": status, "reason": reason,
        "indexer": null, "version": null, "mode": null, "names": null, "unresolved": null,
        "distrusted": null, "recovered": null
    })
}

const NOT_FOUND: &str = "LEYLINE_SCIP_PYTHON names a file that cannot be run";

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
            "dependency_half": { "languages": [in_diff(python_ok(3, 1))] },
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
         Dependencies: python by scip-python fake 1.0, isolated; 1 of 3 names not resolved.\n"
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
                Dependencies: python by scip-python fake 1.0, isolated; 2 of 4 names not resolved.\n";
    // `k`'s call of `e` was a reference and is now unresolved: a name of it resolves
    // differently, which the group's line and its entry say.
    let group = "  no changed definition found: 1 (1 of them have a name resolved differently \
                 at the two ends)\n";
    assert_eq!(
        h.run_fake(&["diff", "HEAD~1"], 0).stdout,
        format!("{head}{group}{tail}")
    );
    assert_eq!(
        h.run_fake(&["diff", "HEAD~1", "--all"], 0).stdout,
        format!(
            "{head}    b.py:g\n    b.py:h\n{group}    c.py:k  (a name resolved differently)\n\
             {tail}"
        )
    );
    let v = parsed(&h.run_fake(&["diff", "HEAD~1", "--json"], 0));
    assert_eq!(
        v["through_dependency"]["unattributed"],
        json!([{
            "address": "c.py:k", "from": null, "direct": false, "guess": null,
            "resolves_differently": true
        }])
    );
    // The key is on unattributed entries only.
    let under = &v["through_dependency"]["causes"][0]["definitions"][0];
    assert_eq!(under.get("resolves_differently"), None, "{under}");
}

/// `k`'s `e` is a reference at both ends, to `a.py:e` and then to `d.py:e`, neither of
/// which changed: its `meaning` differs with no cause, and no name resolves differently.
#[test]
fn an_unattributed_definition_whose_names_resolve_alike() {
    let e1 = "def e():\n    return 1\n";
    let e2 = "def e():\n    return 2\n";
    let k = "from a import e\n\n\ndef k():\n    return e()\n";
    let files = [("a.py", e1), ("d.py", e2), ("c.py", k)];
    let mut h = History::new();
    commit(&mut h, "a", &files, &[], &[("c.py", "e", 2, "a.py:e")]);
    commit(&mut h, "b", &files, &[], &[("c.py", "e", 2, "d.py:e")]);
    let v = parsed(&h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0));
    assert_eq!(
        v["through_dependency"],
        json!({
            "total": 1,
            "causes": [],
            "unattributed": [{
                "address": "c.py:k", "from": null, "direct": false, "guess": null,
                "resolves_differently": false
            }]
        })
    );
    let human = h.run_fake(&["diff", "HEAD~1", "--all"], 0).stdout;
    assert!(
        human.contains("  no changed definition found: 1\n    c.py:k\n"),
        "{human}"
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
        let with = parsed(&run_in_env(&store("with"), &h.r, &args, 0, &h.fake_env()));
        assert_eq!(
            no_deps["dependency_half"]["languages"][0]["status"], "skipped",
            "{name}"
        );
        assert_eq!(
            with["dependency_half"]["languages"][0]["status"], "ok",
            "{name}"
        );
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
    assert!(h.store().exists());
    assert!(!deps_file(&h).exists());
}

/// What a command that cannot have the half writes on stderr after its progress lines.
fn cannot(revision: &str, reason: &str, advice: &str) -> String {
    format!(
        "leyline: the dependency half cannot be had for python at {revision}: {reason}.\n\
         {advice}\n"
    )
}

/// Checks that `out` is a failure of the half: nothing on stdout, and on stderr, after
/// the progress lines, exactly `expected`.
fn fails_with(out: &Out, expected: &str) {
    assert_eq!(out.stdout, "", "stdout of a failure");
    assert_eq!(after_progress(out), expected, "stderr: {}", out.stderr);
}

const WITHOUT: &str = "pass --no-deps to compare without it";

#[test]
fn diff_without_the_indexer_fails_and_says_setup() {
    let h = edit_with_callers();
    let expected = cannot(
        "HEAD~1",
        "scip-python is not installed",
        &format!("Run `leyline setup`, or {WITHOUT}."),
    );
    for args in [
        &["diff", "HEAD~1", "HEAD"][..],
        &["diff", "HEAD~1", "HEAD", "--json"][..],
    ] {
        let out = common::run_not_installed(&h.store(), &h.r, args, 1, &[]);
        fails_with(&out, &expected);
    }
}

#[test]
fn diff_with_an_unusable_variable_says_so() {
    let h = edit_with_callers();
    let expected = cannot(
        "HEAD~1",
        NOT_FOUND,
        &format!("Correct or unset LEYLINE_SCIP_PYTHON, or {WITHOUT}."),
    );
    for args in [&["diff", "HEAD~1"][..], &["diff", "HEAD~1", "--json"][..]] {
        fails_with(&run_in_env(&h.store(), &h.r, args, 1, &[]), &expected);
    }
    // Set, it is not passed over for a copy found another way.
    let out = common::run_not_installed(
        &h.store(),
        &h.r,
        &["diff", "HEAD~1"],
        1,
        &[("LEYLINE_SCIP_PYTHON", OsString::from(NO_INDEXER))],
    );
    fails_with(&out, &expected);
}

#[test]
fn diff_without_node_says_to_install_it() {
    let h = edit_with_callers();
    let fake = h.fake_program();
    let out = common::run_not_installed(
        &h.store(),
        &h.r,
        &["diff", "HEAD~1", "--json"],
        1,
        &[("LEYLINE_SCIP_PYTHON", fake.into_os_string())],
    );
    fails_with(
        &out,
        &cannot(
            "HEAD~1",
            "node was not found",
            &format!("Install node or set LEYLINE_NODE, or {WITHOUT}."),
        ),
    );
    assert_eq!(h.fake_runs(), 0);
}

#[test]
fn diff_with_a_failing_indexer_fails() {
    let h = edit_with_callers();
    let failing = indexer(h.tools(), "failing")
        .stderr("first line\n")
        .stderr("cannot read the project\n")
        .exit(3)
        .write();
    let env = indexer_env(&h, &failing);
    // The second call is told of the failure the first remembered, without running.
    let reasons = [
        (
            "scip-python failed: cannot read the project",
            "Pass --no-deps to compare without it.",
        ),
        (
            "scip-python failed when it last ran on this tree: cannot read the project",
            "Run `leyline index --deps --retry HEAD~1` to run it again, or pass --no-deps \
             to compare without it.",
        ),
    ];
    for (args, (reason, advice)) in [
        &["diff", "HEAD~1", "HEAD", "--json"][..],
        &["diff", "HEAD~1"][..],
    ]
    .into_iter()
    .zip(reasons)
    {
        let expected = cannot("HEAD~1", reason, advice);
        fails_with(&run_in_env(&h.store(), &h.r, args, 1, &env), &expected);
    }
}

#[test]
fn diff_over_the_indexer_budget_says_which_option() {
    let h = edit_with_callers();
    let sleeping = indexer(h.tools(), "sleeping").sleep_ms(30_000).write();
    let started = std::time::Instant::now();
    let out = run_in_env(
        &h.store(),
        &h.r,
        &["diff", "HEAD~1", "HEAD", "--json", "--indexer-budget", "1"],
        1,
        &indexer_env(&h, &sleeping),
    );
    assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    fails_with(
        &out,
        &cannot(
            "HEAD~1",
            "scip-python took longer than 1 s (--indexer-budget)",
            &format!("Raise --indexer-budget, or {WITHOUT}."),
        ),
    );
}

#[test]
fn diff_with_a_foreign_dependency_file_fails() {
    let h = edit_with_callers();
    foreign_dependency_file(&h);
    let reason = foreign_reason(&h);
    for args in [
        &["diff", "HEAD~1", "HEAD", "--json"][..],
        &["diff", "HEAD~1"][..],
    ] {
        fails_with(
            &h.run_fake(args, 1),
            &cannot("HEAD~1", &reason, "Pass --no-deps to compare without it."),
        );
    }
    // `show --deps` and `index --deps` the same, with their own way to go without.
    fails_with(
        &h.run_fake(&["show", "b.py:g", "--deps", "--json"], 1),
        &cannot("HEAD", &reason, "Leave out --deps."),
    );
    fails_with(
        &h.run_fake(&["index", "HEAD", "--deps", "--json"], 1),
        &cannot("HEAD", &reason, "Leave out --deps."),
    );
    // `show` without `--deps` does not need the half, and says why it has none.
    let show = show_json(&h, &["b.py:g"]);
    assert_eq!(show["address"], "b.py:g");
    assert_eq!(show["meaning"], Value::Null);
    assert_eq!(show["dependency_half"], python_not("unavailable", &reason));
    assert_eq!(h.fake_runs(), 0);
}

#[test]
fn diff_with_a_corrupt_stored_entry_fails() {
    use sorcerer_leyline_store::DepsStore;
    let h = edit_with_callers();
    h.run_fake(&["diff", "HEAD~1", "HEAD", "--json", "--no-deps"], 0);
    sorcerer_leyline_store::SqliteDepsStore::open(&deps_file(&h))
        .unwrap()
        .put_positions(&key_of(&h, "HEAD~1"), b"\xffnot positions")
        .unwrap();
    // `show` without `--deps` gives the reason, which names the file without its
    // directory.
    let show = show_json(&h, &["b.py:g", "--at", "HEAD~1"]);
    assert_eq!(show["dependency_half"]["status"], "unavailable");
    let reason = show["dependency_half"]["reason"]
        .as_str()
        .unwrap()
        .to_string();
    let start = format!(
        "the dependency file cannot be used: the dependency file {} beside the store is \
         invalid: ",
        deps_file(&h).file_name().unwrap().to_str().unwrap()
    );
    assert!(reason.starts_with(&start), "{reason}");
    assert!(!reason.contains('/'), "{reason}");
    let pass = "Pass --no-deps to compare without it.";
    fails_with(
        &h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 1),
        &cannot("HEAD~1", &reason, pass),
    );
    fails_with(
        &h.run_fake(&["diff", "HEAD~1"], 1),
        &cannot("HEAD~1", &reason, pass),
    );
    fails_with(
        &h.run_fake(&["index", "HEAD~1", "--deps"], 1),
        &cannot("HEAD~1", &reason, "Leave out --deps."),
    );
    assert_eq!(h.fake_runs(), 0);
}

#[test]
fn diff_fails_when_one_end_cannot_be_had() {
    let h = edit_with_callers();
    // The first end is cached by an earlier run.
    h.run_fake(&["index", "HEAD~1", "--deps"], 0);
    assert_eq!(h.fake_runs(), 1);
    // The indexer removed, the cached end cannot be read either: its version is part of
    // the key. The first end asked is the one named.
    std::fs::remove_file(h.fake_program()).unwrap();
    fails_with(
        &h.run_fake(&["diff", "HEAD~1", "HEAD"], 1),
        &cannot(
            "HEAD~1",
            NOT_FOUND,
            &format!("Correct or unset LEYLINE_SCIP_PYTHON, or {WITHOUT}."),
        ),
    );
    // An indexer of the same version that fails: the first end is had from the cache,
    // and the second, which must run, cannot be had.
    let failing = indexer(h.tools(), "failing").stderr("no\n").exit(3).write();
    let out = run_in_env(
        &h.store(),
        &h.r,
        &["diff", "HEAD~1", "--json"],
        1,
        &indexer_env(&h, &failing),
    );
    let head = h.r.git(&["rev-parse", "HEAD"]);
    assert!(
        out.stderr
            .contains(&format!("running scip-python on {}…\n", &head[..12])),
        "{}",
        out.stderr
    );
    assert_eq!(out.stderr.matches("running").count(), 1, "{}", out.stderr);
    fails_with(
        &out,
        &cannot(
            "HEAD",
            "scip-python failed: no",
            "Pass --no-deps to compare without it.",
        ),
    );
    // What was cached stays: with the indexer back and the failure forgotten, only the
    // second end runs.
    sorcerer_leyline_testkit::fake_indexer(h.tools(), &[]);
    {
        use sorcerer_leyline_store::DepsStore;
        let head = key_of(&h, "HEAD");
        sorcerer_leyline_store::SqliteDepsStore::open(&deps_file(&h))
            .unwrap()
            .forget_failures(&head.tree, &head.language)
            .unwrap();
    }
    let ok = h.run_fake(&["diff", "HEAD~1", "--json"], 0);
    assert_eq!(
        parsed(&ok)["dependency_half"]["languages"][0]["status"],
        "ok"
    );
    assert_eq!(h.fake_runs(), 2);
}

#[test]
fn diff_no_deps_begins_by_saying_so() {
    let h = edit_with_callers();
    let human =
        common::run_not_installed(&h.store(), &h.r, &["diff", "HEAD~1", "--no-deps"], 0, &[]);
    assert_eq!(
        human.stdout,
        "Without the dependency half (--no-deps): changes through a dependency are not looked \
         for.\n\
         Changed (1)\n\
         \x20 a.py:f  body changed\n\
         References updated only: 0\n\
         Formatting, comments and docs only: 0 files\n\
         Dependencies: python: --no-deps was given.\n"
    );
    let out = common::run_not_installed(
        &h.store(),
        &h.r,
        &["diff", "HEAD~1", "HEAD", "--json", "--no-deps"],
        0,
        &[],
    );
    assert_eq!(
        parsed(&out),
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
            "dependency_half": { "languages": [python_not("skipped", "--no-deps was given")] },
            "through_dependency": null
        })
    );
    assert!(out.stdout.starts_with('{'), "{}", out.stdout);
}

#[test]
fn a_repository_with_no_indexed_language_never_fails() {
    let mut h = History::new();
    h.write("A.hs", "module A where\n\nf :: Int\nf = 1\n");
    h.commit("one");
    h.write("A.hs", "module A where\n\nf :: Int\nf = 2\n");
    h.commit("two");
    let tail = "Formatting, comments and docs only: 0 files\n\
                Dependencies: haskell: no indexer for this language.\n";
    // Not installed, a variable that names nothing, or a stand-in: the same answer.
    let runs = [
        common::run_not_installed(&h.store(), &h.r, &["diff", "HEAD~1"], 0, &[]),
        run_in_env(&h.store(), &h.r, &["diff", "HEAD~1"], 0, &[]),
        h.run_fake(&["diff", "HEAD~1"], 0),
    ];
    for out in &runs {
        assert!(out.stdout.ends_with(tail), "{}", out.stdout);
        assert_eq!(out.stdout, runs[0].stdout);
    }
    let v = parsed(&common::run_not_installed(
        &h.store(),
        &h.r,
        &["diff", "HEAD~1", "HEAD", "--json"],
        0,
        &[],
    ));
    assert_eq!(v["dependency_half"]["languages"][0]["status"], "none");
    assert_eq!(v["through_dependency"], Value::Null);
    for args in [&["index", "--deps"][..], &["show", "A.hs:f", "--deps"][..]] {
        common::run_not_installed(&h.store(), &h.r, args, 0, &[]);
    }
    assert!(!deps_file(&h).exists());
}

#[test]
fn a_language_with_no_indexer_does_not_spare_one_that_has() {
    // Haskell at both ends, Python at the second only: Python's half is asked at HEAD.
    let h = python_added();
    let out = common::run_not_installed(&h.store(), &h.r, &["diff", "HEAD~1"], 1, &[]);
    fails_with(
        &out,
        &cannot(
            "HEAD",
            "scip-python is not installed",
            &format!("Run `leyline setup`, or {WITHOUT}."),
        ),
    );
}

#[test]
fn index_deps_without_the_indexer_fails() {
    let h = edit_with_callers();
    let out = common::run_not_installed(&h.store(), &h.r, &["index", "--deps"], 1, &[]);
    fails_with(
        &out,
        &cannot(
            "HEAD",
            "scip-python is not installed",
            "Run `leyline setup`, or leave out --deps.",
        ),
    );
    assert!(
        out.stderr
            .starts_with("indexed history: 2 commits (2 processed, 0 already done)"),
        "{}",
        out.stderr
    );
    // The history it indexed is there on the next run.
    let v: Value = serde_json::from_str(&h.run(&["index", "--json"]).stdout).unwrap();
    assert_eq!(
        (&v["processed"], &v["already_done"]),
        (&json!(0), &json!(2))
    );
    // The revision is named as written, and the first that fails is the one named.
    let out = common::run_not_installed(
        &h.store(),
        &h.r,
        &["index", "HEAD~1", "HEAD", "--deps", "--json"],
        1,
        &[],
    );
    fails_with(
        &out,
        &cannot(
            "HEAD~1",
            "scip-python is not installed",
            "Run `leyline setup`, or leave out --deps.",
        ),
    );
}

#[test]
fn show_deps_without_the_indexer_fails() {
    let h = box_and_make();
    for args in [
        &["show", "b.py:make", "--deps"][..],
        &["show", "b.py:make", "--deps", "--json"][..],
    ] {
        fails_with(
            &common::run_not_installed(&h.store(), &h.r, args, 1, &[]),
            &cannot(
                "HEAD",
                "scip-python is not installed",
                "Run `leyline setup`, or leave out --deps.",
            ),
        );
    }
    let out = run_in_env(
        &h.store(),
        &h.r,
        &["show", "b.py:make", "--deps", "--at", "HEAD^{commit}"],
        1,
        &[],
    );
    fails_with(
        &out,
        &cannot(
            "HEAD^{commit}",
            NOT_FOUND,
            "Correct or unset LEYLINE_SCIP_PYTHON, or leave out --deps.",
        ),
    );
}

/// Without `--deps` and with no dependency file, an indexer that is not found is still
/// what is said, the command succeeds, and the file is not made.
#[test]
fn show_without_deps_still_succeeds() {
    let h = box_and_make();
    let out = run_in_env(&h.store(), &h.r, &["show", "b.py:make", "--json"], 0, &[]).stdout;
    let v: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["dependency_half"], python_not("unavailable", NOT_FOUND));
    let out = common::run_not_installed(&h.store(), &h.r, &["show", "b.py:make", "--json"], 0, &[]);
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(
        v["dependency_half"],
        python_not("unavailable", "scip-python is not installed")
    );
    let human = common::run_not_installed(&h.store(), &h.r, &["show", "b.py:make"], 0, &[]);
    assert!(
        human
            .stdout
            .contains("flags     none\ndependencies: scip-python is not installed\nnormalised\n"),
        "{}",
        human.stdout
    );
    assert!(!deps_file(&h).exists());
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
            "indexer": null, "version": null, "mode": null, "names": null, "unresolved": null,
            "distrusted": null, "recovered": null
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

/// The dependency file beside the history's store.
fn deps_file(h: &History) -> PathBuf {
    sorcerer_leyline_store::SqliteDepsStore::path_beside(&h.store())
}

/// A history whose first commit has no Python file and whose second adds two.
fn python_added() -> History {
    let mut h = History::new();
    h.write("README.md", "nothing to index\n");
    h.write("A.hs", "module A where\n\nf :: Int\nf = 1\n");
    h.commit("no python");
    commit(&mut h, "b", &[("a.py", F), ("b.py", GH)], &[], &GH_REFS);
    h
}

#[test]
fn a_language_at_one_end_only_runs_once_and_is_ok() {
    let h = python_added();
    let out = h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0);
    assert_eq!(h.fake_runs(), 1);
    let head = h.r.git(&["rev-parse", "HEAD"]);
    assert!(
        out.stderr
            .contains(&format!("running scip-python on {}…\n", &head[..12])),
        "{}",
        out.stderr
    );
    assert_eq!(out.stderr.matches("running").count(), 1, "{}", out.stderr);
    let v = parsed(&out);
    assert_eq!(
        v["added"],
        json!(["a.py", "a.py:f", "b.py", "b.py:g", "b.py:h"])
    );
    assert_eq!(
        v["dependency_half"],
        json!({ "languages": [
            {
                "language": "haskell", "status": "none", "reason": "no indexer for this language",
                "indexer": null, "version": null, "mode": null, "names": null, "unresolved": null,
                "distrusted": null, "recovered": null
            },
            // The README is Markdown, a language with no indexer.
            {
                "language": "markdown", "status": "none", "reason": "no indexer for this language",
                "indexer": null, "version": null, "mode": null, "names": null, "unresolved": null,
                "distrusted": null, "recovered": null
            },
            in_diff(python_ok(3, 1))
        ] })
    );
    assert_eq!(
        v["through_dependency"],
        json!({ "total": 0, "causes": [], "unattributed": [] })
    );
    // And the other way round: removing them.
    let v = parsed(&h.run_fake(&["diff", "HEAD", "HEAD~1", "--json"], 0));
    assert_eq!(h.fake_runs(), 1);
    assert_eq!(
        v["dependency_half"]["languages"][2],
        in_diff(python_ok(0, 0))
    );
    assert_eq!(v["through_dependency"]["total"], 0);
}

/// The reason a language gives when the dependency file cannot be used, for a file
/// that is a lineage store: it names the file without its directory.
fn foreign_reason(h: &History) -> String {
    format!(
        "the dependency file cannot be used: {} is a database but not a Leyline store; \
         refusing to touch it",
        deps_file(h).file_name().unwrap().to_str().unwrap()
    )
}

/// Puts a lineage store, which is a database of another kind, where the dependency
/// file goes.
fn foreign_dependency_file(h: &History) {
    drop(sorcerer_leyline_store::SqliteStore::open(&deps_file(h), &[]).unwrap());
}

/// The key the fake indexer's index of the tree of `rev` is stored under.
fn key_of(h: &History, rev: &str) -> sorcerer_leyline_store::DepsKey {
    let tree = h.r.git(&["rev-parse", &format!("{rev}^{{tree}}")]);
    sorcerer_leyline_store::DepsKey {
        tree: sorcerer_leyline_store::Oid::from_hex(&tree).unwrap(),
        language: "python".to_string(),
        indexer: "scip-python".to_string(),
        version: "fake 1.0".to_string(),
        mode: "isolated".to_string(),
        config: sorcerer_leyline_deps::key_config(
            python().deps_toml().unwrap(),
            sorcerer_leyline_deps::POSITIONS_VERSION,
        ),
    }
}

/// `show ARGS --json` with the fake indexer, parsed.
fn show_json(h: &History, args: &[&str]) -> Value {
    let mut all = vec!["show"];
    all.extend(args);
    all.push("--json");
    let out = h.run_fake(&all, 0);
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
}

/// `index ARGS --json` with the fake indexer, parsed.
fn index_json(h: &History, args: &[&str]) -> Value {
    let mut all = vec!["index"];
    all.extend(args);
    all.push("--json");
    let out = h.run_fake(&all, 0);
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
}

#[test]
fn index_deps_runs_for_the_named_revisions_only() {
    let h = edit_with_callers();
    let head = h.r.git(&["rev-parse", "HEAD"]);
    // Named twice, run once.
    let v = index_json(&h, &["HEAD", "HEAD", "--deps"]);
    assert_eq!(h.fake_runs(), 1);
    assert_eq!(v["commits"], 2);
    assert_eq!(
        v["dependency_half"],
        json!([{ "commit": head, "languages": [python_ok(3, 1)] }])
    );
    // Stored: the diff runs the indexer on the other end only.
    h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0);
    assert_eq!(h.fake_runs(), 2);
    let out = h.run_fake(&["index", "HEAD~1", "HEAD", "--deps"], 0);
    assert_eq!(
        out.stdout,
        "HEAD~1: Dependencies: python by scip-python fake 1.0, isolated; 1 of 3 names not resolved.\n\
         HEAD: Dependencies: python by scip-python fake 1.0, isolated; 1 of 3 names not resolved.\n"
    );
    assert_eq!(h.fake_runs(), 2);
    // Without `--deps`, nothing is asked and the JSON is as it was.
    let plain = index_json(&h, &[]);
    assert_eq!(plain.get("dependency_half"), None);
}

const BOX: &str = "class Box:\n    def __init__(self, n):\n        self.n = n\n";
const MAKE: &str = "from a import Box\n\n\ndef make(n):\n    print(n)\n    return Box(n)\n\n\ndef main():\n    return make(1)\n";

/// One commit: `make` makes a `Box` and prints, and `main` calls `make`.
fn box_and_make() -> History {
    let mut h = History::new();
    let files = [("a.py", BOX), ("b.py", MAKE)];
    let index = FakeIndex::new(python(), &files)
        .refer(At("b.py", "Box", 2), "a.py:Box")
        .refer(At("b.py", "make", 2), "b.py:make")
        .outside(At("b.py", "print", 1), "builtins/print().")
        .local(At("b.py", "n", 1), 1)
        .local(At("b.py", "n", 2), 1)
        .scip();
    for (path, text) in files {
        h.write(path, text);
    }
    h.fake("one", index);
    h.commit("one");
    h
}

const NOT_STORED_LINE: &str = "dependencies: not stored for this commit; run leyline show --deps, or leyline index --deps REV\n";

#[test]
fn show_without_deps_says_how() {
    let h = box_and_make();
    let v = show_json(&h, &["b.py:make"]);
    for key in [
        "meaning",
        "uses",
        "uses_outside",
        "used_by",
        "names",
        "unresolved",
        "distrusted",
        "recovered",
    ] {
        assert_eq!(v[key], Value::Null, "{key}");
    }
    assert_eq!(
        v["dependency_half"],
        python_not("unavailable", "not stored for this commit")
    );
    let human = h.run_fake(&["show", "b.py:make"], 0).stdout;
    assert!(
        human.contains(&format!("flags     none\n{NOT_STORED_LINE}normalised\n")),
        "{human}"
    );
    // The last line says whose the half is, or why there is none, as `diff`'s does.
    assert!(
        human.ends_with("Dependencies: python: not stored for this commit.\n"),
        "{human}"
    );
    assert_eq!(h.fake_runs(), 0);
    // Not asked to run, `show` makes no dependency file.
    assert!(!deps_file(&h).exists());
    // Another reason is said as it is.
    let missing = run_in_env(&h.store(), &h.r, &["show", "b.py:make"], 0, &[]).stdout;
    assert!(
        missing.contains(&format!(
            "flags     none\ndependencies: {NOT_FOUND}\nnormalised\n"
        )),
        "{missing}"
    );
    assert!(
        missing.ends_with(&format!("Dependencies: python: {NOT_FOUND}.\n")),
        "{missing}"
    );
}

/// What `show b.py:make --json` adds when the half is there.
fn make_refs(meaning: &Value) -> Value {
    json!({
        "meaning": meaning,
        "uses": ["a.py:Box", "a.py:Box.__init__"],
        "uses_outside": ["elsewhere builtins/print()."],
        "used_by": ["b.py:main"],
        "names": 5,
        "unresolved": 1,
        "distrusted": 0,
        "recovered": 0,
        "dependency_half": python_ok(11, 6),
        "covered": true
    })
}

/// The keys `show` adds after `lineage`, in that order.
const REF_KEYS: [&str; 10] = [
    "covered",
    "meaning",
    "uses",
    "uses_outside",
    "used_by",
    "names",
    "unresolved",
    "distrusted",
    "recovered",
    "dependency_half",
];

/// The keys of `show`'s JSON `stdout` from `meaning` on, checked to come after
/// `lineage` and in the order of [`REF_KEYS`].
fn refs_of(stdout: &str) -> Value {
    let at = |key: &str| {
        stdout
            .find(&format!("\n  \"{key}\": "))
            .unwrap_or_else(|| panic!("no {key} in {stdout}"))
    };
    let mut last = at("lineage");
    for key in REF_KEYS {
        assert!(at(key) > last, "{key} out of order in {stdout}");
        last = at(key);
    }
    let v: Value = serde_json::from_str(stdout).unwrap();
    Value::Object(
        REF_KEYS
            .iter()
            .map(|k| (k.to_string(), v[*k].clone()))
            .collect(),
    )
}

#[test]
fn show_deps_lists_uses_and_users() {
    let h = box_and_make();
    let out = h.run_fake(&["show", "b.py:make", "--deps", "--json"], 0);
    assert_eq!(h.fake_runs(), 1);
    assert!(
        out.stderr.contains("running scip-python on "),
        "{}",
        out.stderr
    );
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    let meaning = v["meaning"].as_str().expect("a meaning").to_string();
    assert_eq!(meaning.len(), 64);
    assert!(meaning.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_ne!(meaning, v["shape"].as_str().unwrap());
    assert_eq!(refs_of(&out.stdout), make_refs(&json!(meaning)));
    let human = h.run_fake(&["show", "b.py:make"], 0).stdout;
    assert!(
        human.contains(&format!(
            "flags     none\n\
             meaning   {meaning}\n\
             uses      a.py:Box\n\
             \x20         a.py:Box.__init__\n\
             \x20         elsewhere builtins/print().\n\
             used by   b.py:main\n\
             names     5, 1 not resolved\n\
             normalised\n"
        )),
        "{human}"
    );
    let half = &v["dependency_half"];
    assert!(
        human.ends_with(&format!(
            "Dependencies: python by scip-python fake 1.0, isolated; {} of {} names not \
             resolved.\n",
            half["unresolved"], half["names"]
        )),
        "{human}"
    );
    // Nothing on either side is `-`.
    let main = h.run_fake(&["show", "b.py:main"], 0).stdout;
    assert!(
        main.contains("uses      b.py:make\nused by   -\n"),
        "{main}"
    );
    assert_eq!(h.fake_runs(), 1);
}

#[test]
fn show_after_a_diff_has_them_without_deps() {
    let h = box_and_make();
    h.write("c.py", "x = 1\n");
    h.r.commit("two");
    h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0);
    assert_eq!(h.fake_runs(), 2);
    let v = show_json(&h, &["b.py:make", "--at", "HEAD~1"]);
    assert_eq!(v["dependency_half"]["status"], "ok");
    assert_eq!(v["uses"], json!(["a.py:Box", "a.py:Box.__init__"]));
    assert_eq!(v["used_by"], json!(["b.py:main"]));
    assert_eq!(h.fake_runs(), 2);
}

/// `doctor --json` in the environment `env` (after the shared runner's own), parsed.
fn doctor_json(h: &History, store: &Path, env: &[(&str, OsString)]) -> Value {
    let out = run_in_env(store, &h.r, &["doctor", "--json"], 0, env);
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
}

fn git_dir(h: &History) -> String {
    paths::canonical(h.r.path())
        .unwrap()
        .join(".git")
        .display()
        .to_string()
}

/// The lines of `doctor`'s human output from the first language's on, but the grammar
/// lines: each language's lines end with its grammar's, there in the tests' folder, which
/// is checked here, so that the lines of the indexers are compared alone.
fn doctor_languages(out: &str) -> String {
    let languages = &out[out.find("\nhaskell: ").expect("the languages") + 1..];
    let mut kept = String::new();
    let mut grammars = Vec::new();
    for line in languages.split_inclusive('\n') {
        if line.starts_with("  grammar: ") {
            grammars.push(line.to_string());
        } else {
            if !line.starts_with(' ') {
                assert_eq!(grammars.len(), names_before(&kept), "{languages}");
            }
            kept.push_str(line);
        }
    }
    let mut names: Vec<&str> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| l.name)
        .collect();
    names.sort_unstable();
    let expected: Vec<String> = names
        .iter()
        .map(|n| common::grammar_there_line(n))
        .collect();
    assert_eq!(grammars, expected, "{languages}");
    kept
}

/// How many languages' first lines are in `lines`.
fn names_before(lines: &str) -> usize {
    lines.lines().filter(|l| !l.starts_with(' ')).count()
}

/// A user's folder with no copy in it, a directory to put stand-ins in, and a helper
/// program for `LEYLINE_NODE` in a folder of its own.
struct Places {
    _dir: tempfile::TempDir,
    home: PathBuf,
    bin: PathBuf,
    node: PathBuf,
}

impl Places {
    fn new() -> Places {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let bin = dir.path().join("bin");
        let helpers = dir.path().join("helpers");
        for folder in [&home, &bin, &helpers] {
            std::fs::create_dir_all(folder).unwrap();
        }
        Places {
            _dir: dir,
            home,
            bin,
            node: helper_program(&helpers),
        }
    }

    /// A stand-in where `setup` would have installed its copy, giving `version`.
    fn install_copy(&self, version: &str, tools: &Path) -> PathBuf {
        let (_, program) = common::setup_copy(&self.home);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        common::stand_in_indexer(version, tools, &program).write()
    }

    /// A stand-in `scip-python` in `bin`, giving `version`.
    fn on_path(&self, version: &str, tools: &Path) -> PathBuf {
        common::stand_in_indexer(version, tools, &self.bin.join("scip-python")).write()
    }

    fn folder(&self) -> PathBuf {
        common::setup_copy(&self.home).0
    }

    /// What is in the user's folder, by name.
    fn home_listing(&self) -> Vec<OsString> {
        let mut names: Vec<OsString> = std::fs::read_dir(&self.home)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        names.sort();
        names
    }

    fn home_env(&self) -> (&'static str, OsString) {
        ("LEYLINE_HOME", self.home.clone().into_os_string())
    }

    /// The variable that makes the helper the one found.
    fn node_env(&self) -> (&'static str, OsString) {
        ("LEYLINE_NODE", self.node.clone().into_os_string())
    }
}

#[test]
fn doctor_says_which_way_the_indexer_was_found() {
    let h = edit_with_callers();
    let p = Places::new();
    let copy = p.install_copy("0.6.8", h.tools());
    let folder = p.folder();
    let store = h.store();

    // By the variable, before the copy: the fake says another version.
    let fake = h.fake_program();
    let mut env = h.fake_env();
    env.push(p.home_env());
    let out = run_in_env(&store, &h.r, &["doctor"], 0, &env).stdout;
    assert_eq!(
        doctor_languages(&out),
        format!(
            "haskell: no indexer\n\
             javascript: no indexer\n\
             json: no indexer\n\
             markdown: no indexer\n\
             python: scip-python found at {} (by LEYLINE_SCIP_PYTHON), version fake 1.0 \
             (setup installs 0.6.8)\n\
             \x20 setup's copy: installed in {}\n\
             \x20 node: found at {}\n\
             rust: no indexer\n\
             toml: no indexer\n\
             tsx: no indexer\n\
             typescript: no indexer\n",
            fake.display(),
            folder.display(),
            h.node().display()
        )
    );

    // The copy `setup` installed, before `PATH`.
    let on_path = p.on_path("0.6.8", h.tools());
    let env = [
        p.home_env(),
        p.node_env(),
        ("PATH", p.bin.clone().into_os_string()),
    ];
    let out = common::run_not_installed(&store, &h.r, &["doctor"], 0, &env).stdout;
    assert_eq!(
        doctor_languages(&out),
        format!(
            "haskell: no indexer\n\
             javascript: no indexer\n\
             json: no indexer\n\
             markdown: no indexer\n\
             python: scip-python found at {} (installed by setup), version 0.6.8\n\
             \x20 setup's copy: installed in {}\n\
             \x20 node: found at {}\n\
             rust: no indexer\n\
             toml: no indexer\n\
             tsx: no indexer\n\
             typescript: no indexer\n",
            copy.display(),
            folder.display(),
            p.node.display()
        )
    );

    // On `PATH`, with no copy.
    std::fs::remove_dir_all(&folder).unwrap();
    let out = common::run_not_installed(&store, &h.r, &["doctor"], 0, &env).stdout;
    assert_eq!(
        doctor_languages(&out),
        format!(
            "haskell: no indexer\n\
             javascript: no indexer\n\
             json: no indexer\n\
             markdown: no indexer\n\
             python: scip-python found at {} (on PATH), version 0.6.8\n\
             \x20 setup's copy: not installed, would be in {}\n\
             \x20 node: found at {}\n\
             rust: no indexer\n\
             toml: no indexer\n\
             tsx: no indexer\n\
             typescript: no indexer\n",
            on_path.display(),
            folder.display(),
            p.node.display()
        )
    );
    assert_eq!(h.fake_runs(), 0);
}

#[test]
fn doctor_notes_a_version_that_is_not_the_pinned_one() {
    let h = edit_with_callers();
    let p = Places::new();
    let found = p.on_path("0.6.7", h.tools());
    let env = [
        p.home_env(),
        p.node_env(),
        ("PATH", p.bin.clone().into_os_string()),
    ];
    let out = common::run_not_installed(&h.store(), &h.r, &["doctor"], 0, &env).stdout;
    assert!(
        out.contains(&format!(
            "python: scip-python found at {} (on PATH), version 0.6.7 (setup installs 0.6.8)\n",
            found.display()
        )),
        "{out}"
    );
    let out = common::run_not_installed(&h.store(), &h.r, &["doctor", "--json"], 0, &env);
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(
        (&v["languages"][4]["version"], &v["languages"][4]["pinned"]),
        (&json!("0.6.7"), &json!("0.6.8"))
    );
    // The pinned one has no note.
    p.on_path("0.6.8", h.tools());
    let out = common::run_not_installed(&h.store(), &h.r, &["doctor"], 0, &env).stdout;
    assert!(out.contains("version 0.6.8\n"), "{out}");
    assert!(!out.contains("setup installs"), "{out}");
}

#[test]
fn doctor_reports_the_setup_copy_and_the_helpers() {
    let h = edit_with_callers();
    let p = Places::new();
    let folder = p.folder();
    assert_doctor_with_nothing_installed(&h, &p, &folder);
    let copy = assert_doctor_with_the_copy_and_no_helper(&h, &p, &folder);
    assert_doctor_with_a_helper_variable_naming_nothing(&h, &p);
    assert_doctor_with_an_unexecutable_copy(&h, &p, &copy);
    assert_doctor_with_no_folder_to_look_in(&h, &p);
}

// Nothing at all: the indexer, the copy, the helper.
fn assert_doctor_with_nothing_installed(h: &History, p: &Places, folder: &Path) {
    let out = common::run_not_installed(&h.store(), &h.r, &["doctor"], 0, &[p.home_env()]);
    assert_eq!(
        doctor_languages(&out.stdout),
        format!(
            "haskell: no indexer\n\
             javascript: no indexer\n\
             json: no indexer\n\
             markdown: no indexer\n\
             python: scip-python unavailable: scip-python is not installed\n\
             \x20 setup's copy: not installed, would be in {}\n\
             \x20 node: not found\n\
             rust: no indexer\n\
             toml: no indexer\n\
             tsx: no indexer\n\
             typescript: no indexer\n",
            folder.display()
        )
    );
    let v: Value = serde_json::from_str(
        &common::run_not_installed(&h.store(), &h.r, &["doctor", "--json"], 0, &[p.home_env()])
            .stdout,
    )
    .unwrap();
    assert_eq!(
        v["languages"][4],
        json!({
            "language": "python", "indexer": "scip-python", "found": null, "found_by": null,
            "version": null, "pinned": "0.6.8",
            "reason": "unavailable: scip-python is not installed",
            "setup": { "folder": folder.display().to_string(), "installed": false },
            "helpers": [{ "program": "node", "found": null }],
            "grammar": common::grammar_there_json("python")
        })
    );
}

// The copy installed, and no helper to run it: the copy is still said to be there.
// Returns the copy's program.
fn assert_doctor_with_the_copy_and_no_helper(h: &History, p: &Places, folder: &Path) -> PathBuf {
    let copy = p.install_copy("0.6.8", h.tools());
    let out = common::run_not_installed(&h.store(), &h.r, &["doctor"], 0, &[p.home_env()]);
    assert_eq!(
        doctor_languages(&out.stdout),
        format!(
            "haskell: no indexer\n\
             javascript: no indexer\n\
             json: no indexer\n\
             markdown: no indexer\n\
             python: scip-python unavailable: node was not found\n\
             \x20 setup's copy: installed in {}\n\
             \x20 node: not found\n\
             rust: no indexer\n\
             toml: no indexer\n\
             tsx: no indexer\n\
             typescript: no indexer\n",
            folder.display()
        )
    );
    copy
}

// A helper's variable that names nothing usable.
fn assert_doctor_with_a_helper_variable_naming_nothing(h: &History, p: &Places) {
    let env = [p.home_env(), ("LEYLINE_NODE", OsString::from(NO_INDEXER))];
    let v: Value = serde_json::from_str(
        &common::run_not_installed(&h.store(), &h.r, &["doctor", "--json"], 0, &env).stdout,
    )
    .unwrap();
    assert_eq!(
        v["languages"][4]["reason"],
        json!("unavailable: LEYLINE_NODE names a file that cannot be run")
    );
    assert_eq!(
        v["languages"][4]["helpers"],
        json!([{ "program": "node", "found": null }])
    );
    assert_eq!(v["languages"][4]["setup"]["installed"], json!(true));
}

// A copy whose program was made unexecutable is not installed. Where files have no mode a
// copy cannot lose its right to run, and this part does not run.
fn assert_doctor_with_an_unexecutable_copy(h: &History, p: &Places, copy: &Path) {
    if testing::mode_of(copy).unwrap().is_none() {
        testing::cannot_here(
            "doctor_reports_the_setup_copy_and_the_helpers",
            "files have no mode, so a copy cannot lose its right to run; that part does not run",
        );
        return;
    }
    testing::set_mode(copy, 0o644).unwrap();
    let v: Value = serde_json::from_str(
        &common::run_not_installed(
            &h.store(),
            &h.r,
            &["doctor", "--json"],
            0,
            &[p.home_env(), p.node_env()],
        )
        .stdout,
    )
    .unwrap();
    assert_eq!(v["languages"][4]["setup"]["installed"], json!(false));
    assert_eq!(
        v["languages"][4]["helpers"],
        json!([{ "program": "node", "found": p.node.display().to_string() }])
    );
}

// No folder can be told: there is no copy to report.
fn assert_doctor_with_no_folder_to_look_in(h: &History, p: &Places) {
    let mut cmd = crate::common::leyline_command();
    // Neither the user's home nor any variable a cache folder is read from.
    for (home, _) in testing::user_home_vars(Path::new("")) {
        cmd.env_remove(home);
    }
    for name in testing::user_cache_vars() {
        cmd.env_remove(name);
    }
    cmd.env_remove("LEYLINE_SCIP_PYTHON")
        .env_remove("LEYLINE_HOME")
        .env("LEYLINE_NODE", &p.node)
        .env("PATH", &p.bin)
        .arg("-C")
        .arg(h.r.path())
        .arg("--store")
        .arg(h.store())
        .arg("doctor");
    let out = String::from_utf8(cmd.assert().success().get_output().stdout.clone()).unwrap();
    let expected = format!(
        "haskell: no indexer\n\
         javascript: no indexer\n\
         json: no indexer\n\
         markdown: no indexer\n\
         python: scip-python unavailable: scip-python was not found\n\
         \x20 setup's copy: no folder to look in; set LEYLINE_HOME\n\
         \x20 node: found at {}\n\
         rust: no indexer\n\
         toml: no indexer\n\
         tsx: no indexer\n\
         typescript: no indexer\n",
        p.node.display()
    );
    assert_eq!(doctor_languages(&out), expected);
    cmd.arg("--json");
    let v: Value = serde_json::from_str(
        &String::from_utf8(cmd.assert().success().get_output().stdout.clone()).unwrap(),
    )
    .unwrap();
    assert_eq!(v["languages"][4]["setup"], json!(null));
    assert_eq!(v["languages"][4]["pinned"], json!("0.6.8"));
}

#[test]
fn doctor_json_matches_the_contract() {
    let h = edit_with_callers();
    h.run_fake(&["diff", "HEAD~1"], 0);
    let p = Places::new();
    let raw = assert_doctor_json_with_the_indexer_by_variable(&h, &p);
    assert_doctor_json_keys_in_order(&raw);
    assert_doctor_json_found_by_setup_and_on_path(&h, &p);
}

// The whole document, key by key, with the indexer named by its variable. Returns the
// raw output.
fn assert_doctor_json_with_the_indexer_by_variable(h: &History, p: &Places) -> String {
    let fake = h.fake_program();
    let store = h.store();
    let deps = deps_file(h);
    let mut env = h.fake_env();
    env.push(p.home_env());
    let raw = run_in_env(&store, &h.r, &["doctor", "--json"], 0, &env).stdout;
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(
        v,
        json!({
            "repository": git_dir(h),
            "store": { "path": store.display().to_string(), "state": "schema 6" },
            "dependency_file": { "path": deps.display().to_string(), "state": "schema 3" },
            "languages": [
                { "language": "haskell", "indexer": null, "found": null, "found_by": null,
                  "version": null, "pinned": null, "reason": "no indexer", "setup": null,
                  "helpers": null,
                  "grammar": common::grammar_there_json("haskell") },
                { "language": "javascript", "indexer": null, "found": null, "found_by": null,
                  "version": null, "pinned": null, "reason": "no indexer", "setup": null,
                  "helpers": null,
                  "grammar": common::grammar_there_json("javascript") },
                { "language": "json", "indexer": null, "found": null, "found_by": null,
                  "version": null, "pinned": null, "reason": "no indexer", "setup": null,
                  "helpers": null,
                  "grammar": common::grammar_there_json("json") },
                { "language": "markdown", "indexer": null, "found": null, "found_by": null,
                  "version": null, "pinned": null, "reason": "no indexer", "setup": null,
                  "helpers": null,
                  "grammar": common::grammar_there_json("markdown") },
                { "language": "python", "indexer": "scip-python",
                  "found": fake.display().to_string(), "found_by": "variable",
                  "version": "fake 1.0", "pinned": "0.6.8", "reason": null,
                  "setup": { "folder": p.folder().display().to_string(), "installed": false },
                  "helpers": [{ "program": "node", "found": h.node().display().to_string() }],
                  "grammar": common::grammar_there_json("python") },
                { "language": "rust", "indexer": null, "found": null, "found_by": null,
                  "version": null, "pinned": null, "reason": "no indexer", "setup": null,
                  "helpers": null,
                  "grammar": common::grammar_there_json("rust") },
                { "language": "toml", "indexer": null, "found": null, "found_by": null,
                  "version": null, "pinned": null, "reason": "no indexer", "setup": null,
                  "helpers": null,
                  "grammar": common::grammar_there_json("toml") },
                { "language": "tsx", "indexer": null, "found": null, "found_by": null,
                  "version": null, "pinned": null, "reason": "no indexer", "setup": null,
                  "helpers": null,
                  "grammar": common::grammar_there_json("tsx") },
                { "language": "typescript", "indexer": null, "found": null, "found_by": null,
                  "version": null, "pinned": null, "reason": "no indexer", "setup": null,
                  "helpers": null,
                  "grammar": common::grammar_there_json("typescript") }
            ]
        })
    );
    raw
}

// The keys come in this order.
fn assert_doctor_json_keys_in_order(raw: &str) {
    let python = &raw[raw.find("\"python\"").unwrap()..];
    let mut at = 0;
    for key in [
        "indexer",
        "found",
        "found_by",
        "version",
        "pinned",
        "reason",
        "setup",
        "folder",
        "installed",
        "helpers",
        "program",
        "found",
        "grammar",
        "state",
        "path",
        "why",
    ] {
        at += python[at..]
            .find(&format!("\"{key}\":"))
            .unwrap_or_else(|| panic!("{key} missing or out of order"))
            + key.len();
    }
}

// The other two ways.
fn assert_doctor_json_found_by_setup_and_on_path(h: &History, p: &Places) {
    let store = h.store();
    let copy = p.install_copy("0.6.8", h.tools());
    let v: Value = serde_json::from_str(
        &common::run_not_installed(
            &store,
            &h.r,
            &["doctor", "--json"],
            0,
            &[p.home_env(), p.node_env()],
        )
        .stdout,
    )
    .unwrap();
    assert_eq!(
        (&v["languages"][4]["found"], &v["languages"][4]["found_by"]),
        (&json!(copy.display().to_string()), &json!("setup"))
    );
    std::fs::remove_dir_all(p.folder()).unwrap();
    let on_path = p.on_path("0.6.8", h.tools());
    let env = [
        p.home_env(),
        p.node_env(),
        ("PATH", p.bin.clone().into_os_string()),
    ];
    let v: Value = serde_json::from_str(
        &common::run_not_installed(&store, &h.r, &["doctor", "--json"], 0, &env).stdout,
    )
    .unwrap();
    assert_eq!(
        (&v["languages"][4]["found"], &v["languages"][4]["found_by"]),
        (&json!(on_path.display().to_string()), &json!("path"))
    );
    assert_eq!(h.fake_runs(), 2);
}

/// `setup` from a directory outside any repository with the stand-in installer of
/// `tools`, whose copy indexes as the fake indexer does: expecting success.
fn setup_with_stand_ins(p: &Places, tools: &Path) -> common::Out {
    let installer = common::stand_in_installer(&p.bin, "0.6.8", tools);
    common::run_setup(&p.home, &installer, &p.bin, 0, &[], &[])
}

#[test]
fn after_setup_diff_finds_the_copy() {
    let h = edit_with_callers();
    let p = Places::new();
    setup_with_stand_ins(&p, h.tools());
    assert_eq!(common::installs(&p.bin), 1);
    let env = [p.home_env(), p.node_env()];
    let out = common::run_not_installed(&h.store(), &h.r, &["diff", "HEAD~1", "--json"], 0, &env);
    let v = parsed(&out);
    let mut python = in_diff(python_ok(3, 1));
    python["version"] = json!("0.6.8");
    assert_eq!(v["dependency_half"], json!({ "languages": [python] }));
    assert_eq!(v["through_dependency"]["total"], json!(2));
    // And nothing was installed by it.
    assert_eq!(common::installs(&p.bin), 1);
}

#[test]
fn only_setup_starts_the_installer() {
    let h = edit_with_callers();
    let p = Places::new();
    let installer = common::stand_in_installer(&p.bin, "0.6.8", h.tools());
    // The installer is there by its variable and on `PATH` under its own name.
    copy_stand_in(
        &installer,
        &p.bin.join(format!("npm{}", std::env::consts::EXE_SUFFIX)),
    );
    let env = [
        p.home_env(),
        p.node_env(),
        ("LEYLINE_NPM", installer.clone().into_os_string()),
        ("PATH", p.bin.clone().into_os_string()),
    ];
    for (args, code) in [
        (&["diff", "HEAD~1"][..], 1),
        (&["diff", "HEAD~1", "--json"][..], 1),
        (&["index", "--deps"][..], 1),
        (&["show", "a.py:f", "--deps"][..], 1),
        (&["show", "a.py:f"][..], 0),
        (&["doctor"][..], 0),
        (&["doctor", "--json"][..], 0),
    ] {
        common::run_not_installed(&h.store(), &h.r, args, code, &env);
        assert_eq!(
            common::installs(&p.bin),
            0,
            "{args:?} started the installer"
        );
        assert_eq!(
            p.home_listing(),
            Vec::<OsString>::new(),
            "{args:?} wrote in the user's folder"
        );
    }
    // The same installer, from `setup`, runs.
    common::run_setup(&p.home, &installer, &p.bin, 0, &[], &[]);
    assert_eq!(common::installs(&p.bin), 1);
}

#[test]
fn doctor_creates_no_file() {
    let h = edit_with_callers();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("sub").join("s.db");
    let p = Places::new();
    let mut env = h.fake_env();
    env.push(p.home_env());
    let v = doctor_json(&h, &store, &env);
    assert_eq!(v["store"]["state"], "absent");
    assert_eq!(v["dependency_file"]["state"], "absent");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    // Nor in the git directory, where the store goes by default.
    let out = common::run_default_store(&h.r, &["doctor"], &env);
    assert!(out.contains("store: absent ("), "{out}");
    assert!(!h.r.path().join(".git").join("leyline").exists());
    // Nor in the user's folder.
    assert_eq!(p.home_listing(), Vec::<OsString>::new());
}

#[test]
fn doctor_names_a_foreign_database() {
    let h = edit_with_callers();
    foreign_dependency_file(&h);
    std::fs::write(h.store(), "not a database, though long enough to have a header....................................................\n").unwrap();
    let v = doctor_json(&h, &h.store(), &h.fake_env());
    assert_eq!(v["store"]["state"], "not a Leyline store");
    assert_eq!(v["dependency_file"]["state"], "not a Leyline store");
    let human = h.run_fake(&["doctor"], 0).stdout;
    assert!(
        human.contains(&format!(
            "store: not a Leyline store ({})\ndependency file: not a Leyline store ({})\n",
            h.store().display(),
            deps_file(&h).display()
        )),
        "{human}"
    );
}

#[test]
fn doctor_outside_a_repository_fails() {
    let dir = tempfile::tempdir().unwrap();
    let home = common::empty_home();
    let mut cmd = crate::common::leyline_command();
    cmd.env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(dir.path())
        .arg("doctor");
    let out = cmd.assert().code(1).get_output().clone();
    assert!(out.stdout.is_empty());
    assert!(
        String::from_utf8(out.stderr)
            .unwrap()
            .starts_with("leyline: ")
    );
}

const REQUEST_RESPONSE: &str = "class Request:\n    pass\n\n\nclass Response:\n    pass\n";
const USES_RESPONSE: &str = "from a import Response\n\n\ndef g():\n    return Response()\n";

/// Two commits, the second adding a file; at both, the index says `g`'s `Response` is
/// the class `Request`.
fn by_another_name() -> History {
    let refs = [("b.py", "Response", 2, "a.py:Request")];
    let files = [("a.py", REQUEST_RESPONSE), ("b.py", USES_RESPONSE)];
    let mut h = History::new();
    commit(&mut h, "a", &files, &[], &refs);
    let mut more = files.to_vec();
    more.push(("c.py", "x = 1\n"));
    commit(&mut h, "b", &more, &[], &refs);
    h
}

#[test]
fn a_reference_by_another_name_is_counted() {
    let h = by_another_name();
    let v = parsed(&h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0));
    assert_eq!(
        v["dependency_half"],
        json!({ "languages": [in_diff(python_ok_distrusted(1, 1, 1))] })
    );
    let human = h.run_fake(&["diff", "HEAD~1"], 0).stdout;
    assert!(
        human.ends_with(
            "Dependencies: python by scip-python fake 1.0, isolated; 1 of 1 names not \
             resolved, 1 of them because the index pointed at a definition of another name.\n"
        ),
        "{human}"
    );
    let show = show_json(&h, &["b.py:g", "--deps"]);
    assert_eq!(
        (&show["names"], &show["unresolved"], &show["distrusted"]),
        (&json!(1), &json!(1), &json!(1))
    );
    assert_eq!(show["uses"], json!([]));
    let human = h.run_fake(&["show", "b.py:g"], 0).stdout;
    assert!(
        human.contains("names     1, 1 not resolved (1 by another name)\n"),
        "{human}"
    );
}

const STAR_INIT: &str = "from ._a import *\n";
const ALPHA_BETA: &str = "def alpha():\n    return 1\n\n\ndef beta():\n    return 2\n";
const USES_PKG_BETA: &str = "import pkg\n\n\ndef g():\n    return pkg.beta()\n";

/// Two commits, the second adding a file; at both, `pkg/__init__.py` star-imports `_a`
/// and the index says `g`'s `pkg.beta` is `alpha`.
fn through_a_star_import() -> History {
    let files = [
        ("pkg/__init__.py", STAR_INIT),
        ("pkg/_a.py", ALPHA_BETA),
        ("b.py", USES_PKG_BETA),
    ];
    let mut h = History::new();
    for (key, extra) in [("a", None), ("b", Some(("c.py", "x = 1\n")))] {
        let mut tree = files.to_vec();
        tree.extend(extra);
        for (path, text) in &tree {
            h.write(path, text);
        }
        let index = FakeIndex::new(python(), &tree)
            .refer(At("b.py", "pkg", 2), "pkg/__init__.py")
            .refer(At("b.py", "beta", 1), "pkg/_a.py:alpha")
            .refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
            .scip();
        h.fake(key, index);
        h.commit(key);
    }
    h
}

#[test]
fn a_name_the_engine_resolved_is_counted() {
    let h = through_a_star_import();
    let v = parsed(&h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0));
    let mut entry = v["dependency_half"]["languages"][0].clone();
    let from = entry
        .as_object_mut()
        .unwrap()
        .remove("files_not_covered_from");
    assert_eq!(from, Some(json!([])));
    assert_eq!(entry["status"], "ok");
    assert_eq!(
        (&entry["recovered"], &entry["distrusted"]),
        (&json!(1), &json!(0))
    );
    let human = h.run_fake(&["diff", "HEAD~1"], 0).stdout;
    assert!(
        human.ends_with(&format!(
            "Dependencies: python by scip-python fake 1.0, isolated; {} of {} names not \
             resolved; 1 resolved by the engine where the index was wrong.\n",
            entry["unresolved"], entry["names"]
        )),
        "{human}"
    );
    let show = show_json(&h, &["b.py:g", "--deps"]);
    // `pkg` is the module; `beta` is the definition the engine found in `_a`.
    assert_eq!(show["uses"], json!(["pkg/__init__.py", "pkg/_a.py:beta"]));
    assert_eq!(
        (&show["recovered"], &show["distrusted"]),
        (&json!(1), &json!(0))
    );
    assert_eq!(show["dependency_half"], entry);
    let human = h.run_fake(&["show", "b.py:g"], 0).stdout;
    assert!(
        human.contains(&format!(
            "names     {}, {} not resolved, 1 resolved by the engine\n",
            show["names"], show["unresolved"]
        )),
        "{human}"
    );
}

/// `b` calls `f` of `a` and `k` of the module `bad`, which calls `f`.
const B_CALLS: &str = "from a import f\nimport bad\n\n\ndef g():\n    return f() + bad.k()\n";
const BAD: &str = "from a import f\n\n\ndef k():\n    return f()\n";

/// One commit of `a.py`, `b.py`, `bad.py` and `worse.py`, whose `.fake-fails.pyi`
/// lists `fails`: the picky stand-in fails on each in turn. Its index is what the
/// indexer says of the tree without `bad.py` and `worse.py`: it knows the module `bad`
/// and not its `k`, which the engine finds there. Returns the history and the picky
/// stand-in.
fn not_covered(fails: &[&str]) -> (History, PathBuf) {
    let mut h = History::new();
    let files = [("a.py", F), ("b.py", B_CALLS)];
    for (path, text) in files.iter().chain(&[("bad.py", BAD), ("worse.py", BAD)]) {
        h.write(path, text);
    }
    let list: String = fails.iter().map(|f| format!("{f}\n")).collect();
    h.write(".fake-fails.pyi", list);
    let index = FakeIndex::new(python(), &files)
        .refer(At("b.py", "f", 2), "a.py:f")
        .module(At("b.py", "bad", 2), "bad")
        .scip();
    h.fake("one", index);
    h.commit("one");
    let picky = h.picky();
    (h, picky)
}

/// The note `show` and `index --deps` begin with, at `revision`, for `paths`.
fn note(revision: &str, paths: &str) -> String {
    format!(
        "Not covered by the dependency half at {revision}: {paths}. What their definitions \
         use is not known, and uses of them may be missing.\n"
    )
}

/// The line said on stderr before each further run.
fn again(path: &str) -> String {
    format!("scip-python could not analyse {path}; running it again without that file…\n")
}

/// The line `index --deps` says on stderr after a run that failed or left a file out.
fn errors_line(h: &History, rev: &str) -> String {
    let tree = h.r.git(&["rev-parse", &format!("{rev}^{{tree}}")]);
    format!("The indexer's error output is in errors-{tree}.txt beside the dependency file.\n")
}

const INCOMPLETE: &str = "incomplete: the file is not covered by the dependency half";

#[test]
fn show_says_what_is_not_covered() {
    let (h, picky) = not_covered(&["bad.py"]);
    let out = h.run_with(&picky, &["show", "bad.py:k", "--deps", "--json"], 0);
    assert_eq!(h.fake_runs(), 2);
    assert!(out.stderr.contains(&again("bad.py")), "{}", out.stderr);
    // `index --deps` alone names the error file.
    assert!(!out.stderr.contains("errors-"), "{}", out.stderr);
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(v["covered"], json!(false));
    assert_eq!(v["uses"], json!([]));
    assert_eq!(v["used_by"], json!(["b.py:g"]));
    assert_eq!(
        v["dependency_half"]["files_not_covered"],
        json!([{ "path": "bad.py", "why": sorcerer_leyline_testkit::PICKY_WHY }])
    );
    let human = h.run_with(&picky, &["show", "bad.py:k", "--deps"], 0);
    assert_eq!(h.fake_runs(), 2);
    assert_eq!(
        human.stderr.matches("running").count(),
        0,
        "{}",
        human.stderr
    );
    let human = human.stdout;
    assert!(human.starts_with(&note("HEAD", "bad.py")), "{human}");
    assert_eq!(human.matches("Not covered").count(), 1, "{human}");
    assert!(
        human.contains(&format!(
            "flags     none\n\
             meaning   {}\n\
             uses      {INCOMPLETE}\n\
             used by   {INCOMPLETE}\n\
             \x20         b.py:g\n\
             names     1, 1 not resolved\n",
            v["meaning"].as_str().unwrap()
        )),
        "{human}"
    );
    let half = &v["dependency_half"];
    assert!(
        human.ends_with(&format!(
            "Dependencies: python by scip-python fake 1.0, isolated; {} of {} names not \
             resolved; 1 resolved by the engine where the index was wrong; 1 file not \
             covered.\n",
            half["unresolved"], half["names"]
        )),
        "{human}"
    );
    // A definition elsewhere: its lists as today, under the note.
    let v = show_json(&h, &["b.py:g"]);
    assert_eq!(v["covered"], json!(true));
    assert_eq!(v["uses"], json!(["a.py:f", "bad.py", "bad.py:k"]));
    let human = h.run_fake(&["show", "b.py:g"], 0).stdout;
    assert!(human.starts_with(&note("HEAD", "bad.py")), "{human}");
    assert!(
        human.contains(
            "uses      a.py:f\n\x20         bad.py\n\x20         bad.py:k\nused by   -\n"
        ),
        "{human}"
    );
    // JSON has no note.
    let raw = h.run_fake(&["show", "a.py:f", "--json"], 0).stdout;
    assert!(raw.starts_with('{'), "{raw}");
}

#[test]
fn show_of_a_file_not_covered_with_nothing_found() {
    let (h, picky) = not_covered(&["worse.py"]);
    h.run_with(&picky, &["index", "--deps"], 0);
    let human = h.run_fake(&["show", "worse.py:k"], 0).stdout;
    assert!(human.starts_with(&note("HEAD", "worse.py")), "{human}");
    assert!(
        human.contains(&format!(
            "uses      {INCOMPLETE}\nused by   {INCOMPLETE}\nnames     "
        )),
        "{human}"
    );
    assert_eq!(show_json(&h, &["worse.py:k"])["covered"], json!(false));
}

#[test]
fn index_deps_says_what_is_not_covered() {
    let (h, picky) = not_covered(&["bad.py", "worse.py"]);
    let first = h.run_with(&picky, &["index", "--deps"], 0);
    assert_eq!(h.fake_runs(), 3);
    let expected_err = format!(
        "{}{}{}",
        again("bad.py"),
        again("worse.py"),
        errors_line(&h, "HEAD")
    );
    assert_eq!(after_progress(&first), expected_err, "{}", first.stderr);
    let v = index_json(&h, &["--deps"]);
    let entry = &v["dependency_half"][0]["languages"][0];
    assert_eq!(
        entry["files_not_covered"],
        json!([
            { "path": "bad.py", "why": sorcerer_leyline_testkit::PICKY_WHY },
            { "path": "worse.py", "why": sorcerer_leyline_testkit::PICKY_WHY }
        ])
    );
    assert_eq!(
        first.stdout,
        format!(
            "{}HEAD: Dependencies: python by scip-python fake 1.0, isolated; {} of {} names \
             not resolved; 1 resolved by the engine where the index was wrong; 2 files not \
             covered.\n",
            note("HEAD", "bad.py, worse.py"),
            entry["unresolved"],
            entry["names"]
        )
    );
    // Stored: the second call says the same and runs nothing.
    let second = h.run_with(&picky, &["index", "--deps"], 0);
    assert_eq!(h.fake_runs(), 3);
    assert_eq!(second.stdout, first.stdout);
    assert_eq!(after_progress(&second), "", "{}", second.stderr);
}

#[test]
fn a_remembered_failure_fails_at_once_and_retry_runs_again() {
    let h = edit_with_callers();
    let failing = h.failing("cannot read the project");
    let failed = "scip-python failed: cannot read the project";
    let out = h.run_with(&failing, &["show", "b.py:g", "--deps"], 1);
    fails_with(&out, &cannot("HEAD", failed, "Leave out --deps."));
    assert_eq!(h.fake_runs(), 1);
    let remembered = cannot(
        "HEAD",
        "scip-python failed when it last ran on this tree: cannot read the project",
        "Run `leyline index --deps --retry HEAD` to run it again, or leave out --deps.",
    );
    let out = h.run_with(&failing, &["show", "b.py:g", "--deps"], 1);
    fails_with(&out, &remembered);
    let out = h.run_with(&failing, &["index", "--deps"], 1);
    fails_with(&out, &remembered);
    assert_eq!(h.fake_runs(), 1);
    // `--retry` forgets it and runs once more.
    let out = h.run_with(&failing, &["index", "--deps", "--retry", "HEAD"], 1);
    assert_eq!(h.fake_runs(), 2);
    fails_with(
        &out,
        &format!(
            "{}{}",
            errors_line(&h, "HEAD"),
            cannot("HEAD", failed, "Leave out --deps.")
        ),
    );
    // `--retry` without `--deps` is a usage error.
    let out = h.run_with(&failing, &["index", "--retry"], 2);
    assert!(out.stderr.contains("--deps"), "{}", out.stderr);
    assert_eq!(h.fake_runs(), 2);
    // With an indexer that succeeds, the retried tree is indexed.
    let out = h.run_fake(&["index", "--deps", "--retry", "HEAD"], 0);
    assert_eq!(h.fake_runs(), 3);
    assert!(
        out.stdout.starts_with("HEAD: Dependencies: "),
        "{}",
        out.stdout
    );
}

#[test]
fn show_without_deps_after_a_remembered_failure_says_what_it_says_today() {
    let h = box_and_make();
    let failing = h.failing("cannot read the project");
    h.run_with(&failing, &["show", "b.py:make", "--deps"], 1);
    assert_eq!(h.fake_runs(), 1);
    let human = h.run_with(&failing, &["show", "b.py:make"], 0).stdout;
    assert!(
        human.contains(&format!("flags     none\n{NOT_STORED_LINE}normalised\n")),
        "{human}"
    );
    assert!(
        human.ends_with("Dependencies: python: not stored for this commit.\n"),
        "{human}"
    );
    let out = h.run_with(&failing, &["show", "b.py:make", "--json"], 0);
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(
        v["dependency_half"],
        python_not("unavailable", "not stored for this commit")
    );
    assert_eq!(v.get("covered"), None);
    assert_eq!(h.fake_runs(), 1);
}

/// One revision of [`two_revisions`]: the files it holds beside `a.py` and `b.py`, each
/// with the text of [`BAD`]; those its `.fake-fails.pyi` lists, on which the picky
/// stand-in fails in turn; and the rules of its `.fake-then.pyi` and its
/// `.fake-while.pyi` for [`then_indexer`].
struct Rev<'a> {
    files: &'a [&'a str],
    fails: &'a [&'a str],
    then: &'a [(&'a str, &'a str)],
    present: &'a [(&'a str, &'a str)],
}

/// Two commits of `a.py`, `b.py` and the files of each [`Rev`], the second editing `f`,
/// both indexed as [`not_covered`] indexes its one commit. Returns the history and the
/// picky stand-in.
fn two_revisions(first: &Rev, second: &Rev) -> (History, PathBuf) {
    let mut h = History::new();
    for (key, rev, f, before) in [
        ("one", first, F, None),
        ("two", second, F_EDITED, Some(first)),
    ] {
        for path in before.map_or(&[][..], |b| b.files) {
            if !rev.files.contains(path) {
                h.remove(path);
            }
        }
        let files = [("a.py", f), ("b.py", B_CALLS)];
        for (path, text) in files {
            h.write(path, text);
        }
        for path in rev.files {
            h.write(path, BAD);
        }
        let list: String = rev.fails.iter().map(|f| format!("{f}\n")).collect();
        h.write(".fake-fails.pyi", list);
        let rules: String = rev.then.iter().map(|(g, n)| format!("{g} {n}\n")).collect();
        h.write(".fake-then.pyi", rules);
        let rules: String = rev
            .present
            .iter()
            .map(|(p, n)| format!("{p} {n}\n"))
            .collect();
        h.write(".fake-while.pyi", rules);
        let index = FakeIndex::new(python(), &files)
            .refer(At("b.py", "f", 2), "a.py:f")
            .module(At("b.py", "bad", 2), "bad")
            .scip();
        h.fake(key, index);
        h.commit(key);
    }
    let picky = h.picky();
    (h, picky)
}

/// A stand-in that behaves as the picky one, except that, run in a tree whose
/// `.fake-then.pyi` has a line `GONE NAMED` where the file `GONE` is not there and the
/// file `NAMED` is, it fails naming `NAMED` as the picky one names a file; with `-` for
/// `NAMED`, it fails naming nothing. The first such line decides. Before those, a line
/// `PRESENT NAMED` of its `.fake-while.pyi` where both files are there makes it fail
/// naming `NAMED` likewise. Its runs are counted, once each.
fn then_indexer(h: &History) -> PathBuf {
    indexer(h.tools(), "then-indexer")
        .log(&h.tools().join("runs.log"))
        .fail_while(Path::new(".fake-while.pyi"))
        .fail_then(Path::new(".fake-then.pyi"))
        .fail_if_listed(
            Path::new(".fake-fails.pyi"),
            sorcerer_leyline_testkit::PICKY_WHY,
        )
        .copy_index(h.tools())
        .write()
}

/// The first 12 hex digits of the commit `rev`.
fn short(h: &History, rev: &str) -> String {
    h.r.git(&["rev-parse", rev])[..12].to_string()
}

/// The line said on stderr before a revision is asked again without `paths`.
fn again_without(h: &History, rev: &str, paths: &str, other: &str) -> String {
    format!(
        "running scip-python on {} again without {paths}, which is not covered at {other}…\n",
        short(h, rev)
    )
}

const TO_MATCH: &str = "left out to match the other revision";

/// `{"path", "why"}` entries.
fn files_json(files: &[(&str, &str)]) -> Value {
    Value::Array(
        files
            .iter()
            .map(|(path, why)| json!({ "path": path, "why": why }))
            .collect(),
    )
}

/// What is under `Changed through a dependency` in a diff's JSON: each cause and
/// definition, and each definition with no cause.
fn through_entries(v: &Value) -> Vec<String> {
    let t = &v["through_dependency"];
    let mut entries: Vec<String> = Vec::new();
    for c in t["causes"].as_array().unwrap() {
        for d in c["definitions"].as_array().unwrap() {
            entries.push(format!("{} <- {}", d["address"], c["cause"]));
        }
    }
    for d in t["unattributed"].as_array().unwrap() {
        entries.push(format!("{} <- none", d["address"]));
    }
    entries
}

const BAD_ONLY: &[&str] = &["bad.py"];

#[test]
fn a_file_not_covered_at_both_revisions() {
    let rev = Rev {
        files: BAD_ONLY,
        fails: BAD_ONLY,
        then: &[],
        present: &[],
    };
    let (h, picky) = two_revisions(&rev, &rev);
    let out = h.run_with(&picky, &["diff", "HEAD~1"], 0);
    assert_eq!(h.fake_runs(), 4);
    assert!(
        !out.stderr.contains("which is not covered at"),
        "{}",
        out.stderr
    );
    let notes = format!("{}{}", note("HEAD~1", "bad.py"), note("HEAD", "bad.py"));
    assert!(out.stdout.starts_with(&notes), "{}", out.stdout);
    assert_eq!(
        out.stdout.matches("Not covered").count(),
        2,
        "{}",
        out.stdout
    );
    let v = parsed(&h.run_with(&picky, &["diff", "HEAD~1", "HEAD", "--json"], 0));
    assert_eq!(h.fake_runs(), 4);
    // The same history, the indexer shown every file: its index is the same, which says
    // nothing of what `bad.py` uses.
    let (covered, _) = two_revisions(&rev, &rev);
    let whole = parsed(&covered.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0));
    let only = through_entries(&whole);
    assert!(!only.is_empty(), "{whole}");
    for entry in through_entries(&v) {
        assert!(only.contains(&entry), "{entry} not in {only:?}");
    }
}

#[test]
fn an_uneven_file_is_left_out_at_both() {
    let covers = Rev {
        files: BAD_ONLY,
        fails: &[],
        then: &[],
        present: &[],
    };
    let fails = Rev {
        files: BAD_ONLY,
        fails: BAD_ONLY,
        then: &[],
        present: &[],
    };
    // A fails on `bad.py` at the second revision only, B at both.
    let (a, picky_a) = two_revisions(&covers, &fails);
    let (b, picky_b) = two_revisions(&fails, &fails);
    let text_a = a.run_with(&picky_a, &["diff", "HEAD~1"], 0);
    // Once at the first, twice at the second, and once more at the first without the file.
    assert_eq!(a.fake_runs(), 4);
    assert!(
        text_a
            .stderr
            .contains(&again_without(&a, "HEAD~1", "bad.py", "HEAD")),
        "{}",
        text_a.stderr
    );
    let text_b = b.run_with(&picky_b, &["diff", "HEAD~1"], 0);
    assert_eq!(b.fake_runs(), 4);
    assert!(
        !text_b.stderr.contains("which is not covered at"),
        "{}",
        text_b.stderr
    );
    assert_eq!(text_a.stdout, text_b.stdout);
    let notes = format!("{}{}", note("HEAD~1", "bad.py"), note("HEAD", "bad.py"));
    assert!(text_a.stdout.starts_with(&notes), "{}", text_a.stdout);
    assert!(
        text_a.stdout.contains("; 1 file not covered.\n"),
        "{}",
        text_a.stdout
    );
    let mut json_a = parsed(&a.run_with(&picky_a, &["diff", "HEAD~1", "HEAD", "--json"], 0));
    let json_b = parsed(&b.run_with(&picky_b, &["diff", "HEAD~1", "HEAD", "--json"], 0));
    // A second diff runs nothing.
    assert_eq!(a.fake_runs(), 4);
    assert_eq!(b.fake_runs(), 4);
    let entry = &mut json_a["dependency_half"]["languages"][0];
    let picky_why = sorcerer_leyline_testkit::PICKY_WHY;
    assert_eq!(
        entry["files_not_covered"],
        files_json(&[("bad.py", picky_why)])
    );
    assert_eq!(
        entry["files_not_covered_from"],
        files_json(&[("bad.py", TO_MATCH)])
    );
    entry["files_not_covered_from"] = files_json(&[("bad.py", picky_why)]);
    assert_eq!(json_a, json_b);
}

#[test]
fn a_file_at_one_revision_only_is_not_uneven() {
    let without = Rev {
        files: &[],
        fails: BAD_ONLY,
        then: &[],
        present: &[],
    };
    let fails = Rev {
        files: BAD_ONLY,
        fails: BAD_ONLY,
        then: &[],
        present: &[],
    };
    for (first, second, revision) in [(&without, &fails, "HEAD"), (&fails, &without, "HEAD~1")] {
        let (h, picky) = two_revisions(first, second);
        let out = h.run_with(&picky, &["diff", "HEAD~1"], 0);
        assert_eq!(h.fake_runs(), 3);
        assert!(
            !out.stderr.contains("which is not covered at"),
            "{}",
            out.stderr
        );
        assert!(
            out.stdout.starts_with(&note(revision, "bad.py")),
            "{}",
            out.stdout
        );
        assert_eq!(
            out.stdout.matches("Not covered").count(),
            1,
            "{}",
            out.stdout
        );
    }
}

const FIVE: &[&str] = &["bad.py", "worse.py", "x.py", "y.py", "z.py"];

#[test]
fn an_ask_that_names_a_new_file_evens_again() {
    // Without `bad.py`, the first revision fails on `worse.py`.
    let first = Rev {
        files: &["bad.py", "worse.py"],
        fails: &[],
        then: &[("bad.py", "worse.py")],
        present: &[],
    };
    let second = Rev {
        files: &["bad.py", "worse.py"],
        fails: BAD_ONLY,
        then: &[],
        present: &[],
    };
    let (h, _) = two_revisions(&first, &second);
    let then = then_indexer(&h);
    let out = h.run_with(&then, &["diff", "HEAD~1"], 0);
    // 1 and 2; the first again without `bad.py`, 2; the second again without
    // `worse.py`, 2.
    assert_eq!(h.fake_runs(), 7);
    for line in [
        again_without(&h, "HEAD~1", "bad.py", "HEAD"),
        again_without(&h, "HEAD", "worse.py", "HEAD~1"),
    ] {
        assert!(out.stderr.contains(&line), "{}", out.stderr);
    }
    let notes = format!(
        "{}{}",
        note("HEAD~1", "bad.py, worse.py"),
        note("HEAD", "worse.py, bad.py")
    );
    assert!(out.stdout.starts_with(&notes), "{}", out.stdout);
    let v = parsed(&h.run_with(&then, &["diff", "HEAD~1", "HEAD", "--json"], 0));
    assert_eq!(h.fake_runs(), 7);
    let picky_why = sorcerer_leyline_testkit::PICKY_WHY;
    let entry = &v["dependency_half"]["languages"][0];
    assert_eq!(
        entry["files_not_covered_from"],
        files_json(&[("bad.py", TO_MATCH), ("worse.py", picky_why)])
    );
    assert_eq!(
        entry["files_not_covered"],
        files_json(&[("worse.py", TO_MATCH), ("bad.py", picky_why)])
    );
}

/// The failure of a `diff HEAD~1 HEAD` whose two revisions cannot be brought to leave
/// out the same files, `paths` being those not covered at either.
fn never_even(paths: &str) -> String {
    format!(
        "leyline: the dependency half cannot be had for python at HEAD~1 and HEAD: the two \
         revisions cannot be brought to leave out the same files ({paths}).\n\
         Add them to .leyline/ignore, or pass --no-deps to compare without it.\n"
    )
}

#[test]
fn revisions_that_never_come_even_fail() {
    // Each ask names a file the other revision covers.
    let first = Rev {
        files: FIVE,
        fails: &[],
        then: &[("bad.py", "worse.py"), ("x.py", "y.py")],
        present: &[],
    };
    let second = Rev {
        files: FIVE,
        fails: BAD_ONLY,
        then: &[("worse.py", "x.py"), ("y.py", "z.py")],
        present: &[],
    };
    let (h, _) = two_revisions(&first, &second);
    let then = then_indexer(&h);
    let expected = never_even("bad.py, worse.py, x.py, y.py, z.py");
    // Each revision asked again twice, the first time; the second runs nothing.
    for (args, asked) in [
        (&["diff", "HEAD~1", "HEAD"][..], 4),
        (&["diff", "HEAD~1", "HEAD", "--json"][..], 0),
    ] {
        let out = h.run_with(&then, args, 1);
        assert_eq!(out.stdout, "");
        assert!(out.stderr.ends_with(&expected), "{}", out.stderr);
        assert_eq!(h.fake_runs(), 15);
        let lines = out.stderr.matches("which is not covered at").count();
        assert_eq!(lines, asked, "{}", out.stderr);
    }
    // An ask again that fails: the same failure, and the second time without running.
    let first = Rev {
        files: BAD_ONLY,
        fails: &[],
        then: &[("bad.py", "-")],
        present: &[],
    };
    let second = Rev {
        files: BAD_ONLY,
        fails: BAD_ONLY,
        then: &[],
        present: &[],
    };
    let (h, _) = two_revisions(&first, &second);
    let then = then_indexer(&h);
    // The first line ends with the reason of that ask, the second time remembered.
    for (args, reason) in [
        (
            &["diff", "HEAD~1", "HEAD"][..],
            "scip-python failed: cannot read the project",
        ),
        (
            &["diff", "HEAD~1", "HEAD", "--json"][..],
            "scip-python failed when it last ran on this tree: cannot read the project",
        ),
    ] {
        let out = h.run_with(&then, args, 1);
        assert_eq!(out.stdout, "");
        let expected = format!(
            "leyline: the dependency half cannot be had for python at HEAD~1 and HEAD: the \
             two revisions cannot be brought to leave out the same files (bad.py): {reason}.\n\
             Add them to .leyline/ignore, or pass --no-deps to compare without it.\n"
        );
        assert!(out.stderr.ends_with(&expected), "{}", out.stderr);
        assert_eq!(h.fake_runs(), 4);
    }
}

/// The second end's uneven files are those after the first end's ask: an ask that makes
/// the first end cover a file again does not make the second leave it out for nothing.
#[test]
fn an_ask_that_covers_a_file_again_leaves_it_in_at_the_other() {
    // The first revision fails on `worse.py` while `bad.py` is there; the second on
    // `bad.py`.
    let first = Rev {
        files: &["bad.py", "worse.py"],
        fails: &[],
        then: &[],
        present: &[("bad.py", "worse.py")],
    };
    let second = Rev {
        files: &["bad.py", "worse.py"],
        fails: BAD_ONLY,
        then: &[],
        present: &[],
    };
    let (h, _) = two_revisions(&first, &second);
    let then = then_indexer(&h);
    let out = h.run_with(&then, &["diff", "HEAD~1"], 0);
    // 2 at the first, 2 at the second, and 1 at the first again without `bad.py`, which
    // then covers `worse.py`: the second is not asked again.
    assert_eq!(h.fake_runs(), 5, "{}", out.stderr);
    assert!(
        out.stderr
            .contains(&again_without(&h, "HEAD~1", "bad.py", "HEAD")),
        "{}",
        out.stderr
    );
    assert_eq!(
        out.stderr.matches("which is not covered at").count(),
        1,
        "{}",
        out.stderr
    );
    let notes = format!("{}{}", note("HEAD~1", "bad.py"), note("HEAD", "bad.py"));
    assert!(out.stdout.starts_with(&notes), "{}", out.stdout);
}

/// The index of `a.py` and `b.py`: `f` in `b.py:g` resolves into `a.py`, and, `with_bad`,
/// `bad` and `bad.k` into `bad.py`, as the indexer says when it is shown that file.
fn index_of_b(with_bad: bool) -> Vec<u8> {
    let mut files = vec![("a.py", F), ("b.py", B_CALLS)];
    if with_bad {
        files.push(("bad.py", BAD));
    }
    let index = FakeIndex::new(python(), &files).refer(At("b.py", "f", 2), "a.py:f");
    if with_bad {
        index
            .module(At("b.py", "bad", 2), "bad")
            .refer(At("b.py", "k", 1), "bad.py:k")
            .scip()
    } else {
        index.scip()
    }
}

/// Two commits of `a.py`, `b.py` and `bad.py`, alike but for the stand-ins' files. A
/// tree is indexed with [`index_of_b`] with `bad.py` when it holds that file and
/// `with_bad` says so for its revision, else without; the picky stand-in fails on
/// `bad.py` at the revisions `fails` says. Returns the history and the picky stand-in.
fn by_presence(with_bad: [bool; 2], fails: [bool; 2]) -> (History, PathBuf) {
    let mut h = History::new();
    sorcerer_leyline_testkit::fake_indexer(h.tools(), &[("with", index_of_b(true))]);
    for (n, key) in ["one", "two"].into_iter().enumerate() {
        h.write("a.py", F)
            .write("b.py", B_CALLS)
            .write("bad.py", BAD);
        h.fake("without", index_of_b(false));
        h.write(
            ".fake-index-when.pyi",
            if with_bad[n] { "bad.py with\n" } else { "" },
        );
        h.write(".fake-fails.pyi", if fails[n] { "bad.py\n" } else { "" });
        h.commit(key);
    }
    let picky = h.picky();
    (h, picky)
}

/// Whether the diff's JSON lists `b.py:g` under `Changed through a dependency`.
fn g_changed_through(v: &Value) -> bool {
    through_entries(v)
        .iter()
        .any(|e| e.starts_with("\"b.py:g\""))
}

#[test]
fn evening_makes_the_meaning_of_a_user_of_the_file_alike() {
    // Were `bad.py` covered at the first revision only, the second's index, which says
    // what the indexer says without it, would make `b.py:g` changed through a dependency
    // where no code changed.
    let (h, picky) = by_presence([true, false], [false, false]);
    let v = parsed(&h.run_with(&picky, &["diff", "HEAD~1", "HEAD", "--json"], 0));
    assert!(g_changed_through(&v), "{v}");
    // `bad.py` not covered at the second revision and left out at the first: not changed.
    let (h, picky) = by_presence([true, true], [false, true]);
    let v = parsed(&h.run_with(&picky, &["diff", "HEAD~1", "HEAD", "--json"], 0));
    assert!(!g_changed_through(&v), "{v}");
    // Once at the first, twice at the second, once more at the first without the file.
    assert_eq!(h.fake_runs(), 4);
    let entry = &v["dependency_half"]["languages"][0];
    assert_eq!(
        entry["files_not_covered_from"],
        files_json(&[("bad.py", TO_MATCH)])
    );
    assert_eq!(
        entry["files_not_covered"],
        files_json(&[("bad.py", sorcerer_leyline_testkit::PICKY_WHY)])
    );
}

#[test]
fn no_deps_is_unchanged_by_an_uneven_file() {
    let covers = Rev {
        files: BAD_ONLY,
        fails: &[],
        then: &[],
        present: &[],
    };
    let fails = Rev {
        files: BAD_ONLY,
        fails: BAD_ONLY,
        then: &[],
        present: &[],
    };
    let (h, picky) = two_revisions(&covers, &fails);
    let (whole, _) = two_revisions(&covers, &covers);
    for args in [
        &["diff", "HEAD~1", "--no-deps"][..],
        &["diff", "HEAD~1", "HEAD", "--json", "--no-deps"][..],
    ] {
        let out = h.run_with(&picky, args, 0);
        let today = whole.run_fake(args, 0);
        assert!(!out.stderr.contains("running"), "{}", out.stderr);
        if args.contains(&"--json") {
            assert_eq!(parsed(&out), parsed(&today));
        } else {
            assert_eq!(out.stdout, today.stdout);
            assert!(out.stdout.starts_with("Without the dependency half"));
            assert!(!out.stdout.contains("Not covered"), "{}", out.stdout);
        }
    }
    assert_eq!(h.fake_runs(), 0);
}

/// A signal during a run of a command other than `city --watch`: leyline stops all it
/// started, waits until it is gone, and ends as its system ends a program so stopped (by
/// that signal on Unix, with 130 on Windows), without doing the rest of the command's
/// work.
mod a_signal_during_a_run {
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    use sorcerer_leyline_platform::testing::{
        Signal, cannot_here, ended_by, ignored_at_start, interrupt, interruptible, is_running,
        send_signal,
    };
    use sorcerer_leyline_testkit::{StandIn, helper_program};

    use super::{History, deps_file, edit_with_callers, indexer, indexer_env};

    /// How long the test waits for a program to begin, or to end.
    const PATIENCE: Duration = Duration::from_secs(30);
    const PAUSE: Duration = Duration::from_millis(20);

    /// The files where the program [`starting_a_child`] writes its own id and its child's.
    const STARTED: [&str; 2] = ["pid-own", "pid-child"];

    /// A program at `dir/name` that, asked its version, says `fake 1.0`; otherwise it
    /// writes its own id to `dir/pid-own` and starts a child of its own, which writes its
    /// id to `dir/pid-child` and waits until `dir/go` exists (a minute at most); the
    /// program ends as the child ends. Neither ends when leyline is gone, no more than the
    /// real indexer would.
    fn starting_a_child(dir: &Path, name: &str) -> PathBuf {
        let child = StandIn::new(dir, &format!("{name}-child"))
            .write_pid(&dir.join(STARTED[1]))
            .wait_for(&dir.join("go"), 1200, false)
            .write();
        indexer(dir, name)
            .write_pid(&dir.join(STARTED[0]))
            .run_other(&child)
            .write()
    }

    /// The ids the program wrote, its own and its child's, once it has written them;
    /// leyline, `child`, must still be running then.
    fn ids_once_running(dir: &Path, child: &mut Child) -> Vec<u32> {
        STARTED
            .iter()
            .flat_map(|name| ids_in(dir, name, child))
            .collect()
    }

    /// The ids the program wrote to `dir/<name>`, once it has written them; leyline,
    /// `child`, must still be running then.
    fn ids_in(dir: &Path, name: &str, child: &mut Child) -> Vec<u32> {
        let file = dir.join(name);
        let start = Instant::now();
        loop {
            // Read again until whole: a file read while it is written may hold no id yet.
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            let ids: Option<Vec<u32>> = text.split_whitespace().map(|id| id.parse().ok()).collect();
            if let Some(ids) = ids.filter(|ids| !ids.is_empty() && text.ends_with('\n')) {
                return ids;
            }
            if let Some(status) = child.try_wait().unwrap() {
                panic!("leyline ended ({status}) before the program began");
            }
            assert!(start.elapsed() < PATIENCE, "the program did not begin");
            std::thread::sleep(PAUSE);
        }
    }

    /// Whether the process `pid` is gone within [`PATIENCE`].
    fn gone_soon(pid: u32) -> bool {
        let start = Instant::now();
        while is_running(pid) {
            if start.elapsed() >= PATIENCE {
                return false;
            }
            std::thread::sleep(PAUSE);
        }
        true
    }

    /// Leyline, started, and what a failed test leaves running: when dropped, leyline is
    /// killed, `dir/go` lets the program end, and, while `armed`, each id the program
    /// wrote to the files `dir/<ids>` is sent a terminate signal. A test disarms it once it
    /// has seen those processes gone: an id may since name another process.
    struct Leftovers<'a> {
        leyline: Child,
        dir: &'a Path,
        ids: &'a [&'a str],
        armed: bool,
    }

    impl Drop for Leftovers<'_> {
        fn drop(&mut self) {
            let _ = self.leyline.kill();
            let _ = self.leyline.wait();
            let _ = std::fs::write(self.dir.join("go"), "");
            if !self.armed {
                return;
            }
            for file in self.ids {
                let ids = std::fs::read_to_string(self.dir.join(file)).unwrap_or_default();
                for id in ids.split_whitespace().filter_map(|id| id.parse().ok()) {
                    if is_running(id) {
                        let _ = send_signal(id, Signal::Terminate);
                    }
                }
            }
        }
    }

    /// Leyline's stdout and stderr, once it has ended.
    fn output(leyline: &mut Child) -> (String, String) {
        let mut stdout = String::new();
        let mut stderr = String::new();
        leyline
            .stdout
            .take()
            .unwrap()
            .read_to_string(&mut stdout)
            .unwrap();
        leyline
            .stderr
            .take()
            .unwrap()
            .read_to_string(&mut stderr)
            .unwrap();
        (stdout, stderr)
    }

    /// How leyline ended, waited for up to [`PATIENCE`].
    fn ended(leyline: &mut Child) -> std::process::ExitStatus {
        let start = Instant::now();
        loop {
            if let Some(status) = leyline.try_wait().unwrap() {
                return status;
            }
            assert!(start.elapsed() < PATIENCE, "leyline did not end");
            std::thread::sleep(PAUSE);
        }
    }

    /// Starts `leyline` (`command` set up for it), waits until the program in `dir` runs
    /// with its child, sends `signal`, and checks: leyline ends within [`PATIENCE`] as
    /// its system ends a program so stopped ([`ended_by`]), and neither the program nor
    /// its child runs. An interrupt is sent through `testing::interrupt`, which every
    /// system can send; another signal through `send_signal`. Gives stdout and stderr, or
    /// `None` when the system cannot send the signal.
    fn signalled(
        test: &str,
        mut command: Command,
        dir: &Path,
        signal: Signal,
    ) -> Option<(String, String)> {
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if signal == Signal::Interrupt {
            interruptible(&mut command);
        }
        let mut leftovers = Leftovers {
            leyline: command.spawn().unwrap(),
            dir,
            ids: &STARTED,
            armed: true,
        };
        let ids = ids_once_running(dir, &mut leftovers.leyline);
        assert_eq!(ids.len(), 2, "{ids:?}");
        assert!(ids.iter().all(|id| is_running(*id)), "{ids:?}");
        let sent = if signal == Signal::Interrupt {
            interrupt(&leftovers.leyline)
        } else {
            send_signal(leftovers.leyline.id(), signal)
        };
        if let Err(e) = sent {
            assert_eq!(e.kind(), std::io::ErrorKind::Unsupported, "{e}");
            cannot_here(
                test,
                "a signal other than an interrupt cannot be sent to one process",
            );
            return None;
        }
        let status = ended(&mut leftovers.leyline);
        let (stdout, stderr) = output(&mut leftovers.leyline);
        for id in &ids {
            assert!(
                gone_soon(*id),
                "{id} still runs after leyline ended ({status}): {stderr}"
            );
        }
        leftovers.armed = false;
        assert!(ended_by(status, signal), "{signal:?}: {status}: {stderr}");
        Some((stdout, stderr))
    }

    /// `leyline -C <repo> --store <store> diff HEAD~1 HEAD --json` with `program` the
    /// indexer.
    fn diff(h: &History, program: &Path, home: &Path) -> Command {
        let mut command = crate::common::leyline_program();
        command
            .env("LEYLINE_HOME", home)
            .envs(indexer_env(h, program));
        command
            .arg("-C")
            .arg(h.r.path())
            .arg("--store")
            .arg(h.store())
            .args(["diff", "HEAD~1", "HEAD", "--json"]);
        command
    }

    /// A signal while the indexer runs for `diff`: all it started is stopped, and nothing
    /// is written to the dependency file. Stderr holds only the lines that say what was being
    /// done, the run's among them.
    fn during_diff(test: &str, signal: Signal) {
        let h = edit_with_callers();
        let program = starting_a_child(h.tools(), "starting-a-child");
        let home = tempfile::tempdir().unwrap();
        let Some((stdout, stderr)) =
            signalled(test, diff(&h, &program, home.path()), h.tools(), signal)
        else {
            return;
        };
        assert_eq!(stdout, "", "{stderr}");
        assert!(stderr.contains("\nrunning scip-python on "), "{stderr}");
        let out = super::Out { stdout, stderr };
        assert_eq!(super::after_progress(&out), "", "{}", out.stderr);
        // The file may be made before the run; nothing of the run is kept in it.
        if deps_file(&h).exists() {
            use sorcerer_leyline_store::DepsStore;
            let store = sorcerer_leyline_store::SqliteDepsStore::open(&deps_file(&h)).unwrap();
            for rev in ["HEAD~1", "HEAD"] {
                let key = super::key_of(&h, rev);
                assert_eq!(store.positions(&key).unwrap(), None, "{rev}");
                assert_eq!(store.failure(&key).unwrap(), None, "{rev}");
            }
        }
    }

    #[test]
    fn an_interrupt_during_a_run_stops_the_indexer_and_its_child() {
        during_diff(
            "an_interrupt_during_a_run_stops_the_indexer_and_its_child",
            Signal::Interrupt,
        );
    }

    #[test]
    fn a_terminate_during_a_run_stops_the_indexer_and_its_child() {
        during_diff(
            "a_terminate_during_a_run_stops_the_indexer_and_its_child",
            Signal::Terminate,
        );
    }

    #[test]
    fn a_hangup_during_a_run_stops_the_indexer_and_its_child() {
        during_diff(
            "a_hangup_during_a_run_stops_the_indexer_and_its_child",
            Signal::Hangup,
        );
    }

    /// Started with the hangup ignored, as under `nohup`, a command leaves it so: a hangup
    /// during the run neither ends the command nor stops the indexer, and once the indexer
    /// is let go the command gives its ordinary answer with the exit code 0.
    #[test]
    fn a_hangup_ignored_at_start_stays_ignored_during_a_run() {
        let test = "a_hangup_ignored_at_start_stays_ignored_during_a_run";
        let h = edit_with_callers();
        let program = sorcerer_leyline_testkit::waiting_indexer(h.tools(), &[]);
        let home = tempfile::tempdir().unwrap();
        let mut command = diff(&h, &program, home.path());
        if let Err(e) = ignored_at_start(&mut command, Signal::Hangup) {
            assert_eq!(e.kind(), std::io::ErrorKind::Unsupported, "{e}");
            cannot_here(test, "a program cannot start with a signal ignored");
            return;
        }
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut leftovers = Leftovers {
            leyline: command.spawn().unwrap(),
            dir: h.tools(),
            ids: &["pid"],
            armed: true,
        };
        let ids = ids_in(h.tools(), "pid", &mut leftovers.leyline);
        let indexer = ids[0];
        send_signal(leftovers.leyline.id(), Signal::Hangup).unwrap();
        // A caught hangup would end the command, and the indexer, within milliseconds.
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            assert_eq!(
                leftovers.leyline.try_wait().unwrap(),
                None,
                "leyline ended on the hangup"
            );
            std::thread::sleep(PAUSE);
        }
        assert!(is_running(indexer), "the indexer was stopped on the hangup");
        std::fs::write(h.tools().join("go"), "").unwrap();
        let status = ended(&mut leftovers.leyline);
        let (stdout, stderr) = output(&mut leftovers.leyline);
        assert!(gone_soon(indexer), "{stderr}");
        leftovers.armed = false;
        assert_eq!(status.code(), Some(0), "{status}: {stderr}");
        let today = edit_with_callers().run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0);
        let out = super::Out { stdout, stderr };
        assert_eq!(super::parsed(&out), super::parsed(&today), "{}", out.stderr);
    }

    /// `setup` interrupted while its installer, a stand-in that starts a child and waits,
    /// runs: all it started is stopped, and no copy is under the final name. Stdout holds
    /// the two lines said before the installer ran, and nothing after.
    #[test]
    fn an_interrupt_during_setup_stops_the_installer_and_its_child() {
        let test = "an_interrupt_during_setup_stops_the_installer_and_its_child";
        let dir = tempfile::tempdir().unwrap();
        let (tools, home, path) = (
            dir.path().join("tools"),
            dir.path().join("home"),
            dir.path().join("path"),
        );
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::create_dir_all(&path).unwrap();
        let installer = starting_a_child(&tools, "installer");
        let node = helper_program(&tools);
        let mut command = crate::common::leyline_program();
        command
            .env_remove("LEYLINE_SCIP_PYTHON")
            .env("LEYLINE_HOME", &home)
            .env("PATH", &path)
            .env("LEYLINE_NODE", &node)
            .env("LEYLINE_NPM", &installer)
            .current_dir(dir.path())
            .arg("setup");
        let Some((stdout, stderr)) = signalled(test, command, &tools, Signal::Interrupt) else {
            return;
        };
        assert_eq!(stderr, "");
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lines.len(), 2, "{stdout}");
        assert!(lines[0].starts_with("installing "), "{stdout}");
        assert!(lines[1].starts_with("running "), "{stdout}");
        assert!(!super::common::setup_copy(&home).0.exists(), "{stderr}");
    }
}
