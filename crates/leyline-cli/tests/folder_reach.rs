//! `diff HEAD WORKTREE --json`: what the folder's edits reach, found by following HEAD's
//! uses back from the definitions the folder edited, with the definitions the answer
//! cannot speak for.

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use common::{History, Out, run_in_env};
use serde_json::{Value, json};
use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_platform::testing;

fn python() -> &'static sorcerer_leyline_lang::Language {
    sorcerer_leyline_lang::by_name("python").expect("python is registered")
}

/// HEAD's package: `g` calls `f`, `h` calls `g`, `k` calls nothing.
const A: &str = "def f():\n    return 1\n";
const B: &str = "from a import f\n\n\ndef g():\n    return f()\n";
const C: &str = "from b import g\n\n\ndef h():\n    return g()\n";
const D: &str = "def k():\n    return 0\n";

/// `f` with its body edited.
const A_EDITED: &str = "def f():\n    y = 3\n    return 1 + y\n";
/// `g` with its body edited, still calling `f`.
const B_EDITED: &str = "from a import f\n\n\ndef g():\n    x = 2\n    return f() + x\n";
/// `b.py` with a second import line.
const B_IMPORTS: &str = "from a import f\nimport os\n\n\ndef g():\n    return f()\n";

/// The planted package, committed, with a fake indexer serving HEAD's index.
fn package() -> History {
    planted(&[("a.py", A), ("b.py", B), ("c.py", C), ("d.py", D)], &[])
}

/// The index of `files` where the `f` that `b.py` writes second refers to `a.py:f`, the
/// `g` that `c.py` writes second to `b.py:g`, and each of `more` as it says.
fn index_of(files: &[(&str, &str)], more: &[(At, &str)]) -> FakeIndex {
    let mut index = FakeIndex::new(python(), files)
        .refer(At("b.py", "f", 2), "a.py:f")
        .refer(At("c.py", "g", 2), "b.py:g");
    for (at, to) in more {
        index = index.refer(At(at.0, at.1, at.2), to);
    }
    index
}

/// `files`, committed, with a fake indexer serving their index ([`index_of`]).
fn planted(files: &[(&str, &str)], more: &[(At, &str)]) -> History {
    plant(files, index_of(files, more))
}

/// `files`, committed, with a fake indexer serving `index`.
fn plant(files: &[(&str, &str)], index: FakeIndex) -> History {
    let mut h = History::new();
    for (path, text) in files {
        h.write(path, *text);
    }
    h.fake("one", index.scip());
    h.commit("one");
    h
}

/// The directory the child sees as its home, with no git configuration in it, so that
/// the machine's global excludes file is never read.
fn home() -> PathBuf {
    let home = std::env::temp_dir().join(format!(
        "leyline-cli-folder-reach-home-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&home).unwrap();
    home
}

/// The binary on the package's store with `program` the indexer found and these
/// variables, and no git configuration of the machine's, expecting `code`.
fn run_as(h: &History, program: &Path, args: &[&str], code: i32, more: &[(&str, OsString)]) -> Out {
    let home = home();
    let mut env = vec![
        ("LEYLINE_SCIP_PYTHON", program.as_os_str().to_owned()),
        ("LEYLINE_NODE", h.node().as_os_str().to_owned()),
    ];
    env.extend(testing::user_home_vars(&home));
    env.extend([
        ("XDG_CONFIG_HOME", home.join("xdg").into_os_string()),
        ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
        ("GIT_CONFIG_SYSTEM", OsString::from("/dev/null")),
        ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
    ]);
    env.extend(more.iter().cloned());
    run_in_env(&h.store(), &h.r, args, code, &env)
}

/// The binary with the fake indexer, expecting `code`.
fn run(h: &History, args: &[&str], code: i32) -> Out {
    run_as(h, &h.fake_program(), args, code, &[])
}

fn parse(out: &Out) -> Value {
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
}

/// The JSON answer of `diff` with `args`.
fn diff(h: &History, args: &[&str]) -> Value {
    let mut args = [&["diff"][..], args].concat();
    args.push("--json");
    parse(&run(h, &args, 0))
}

/// `diff HEAD WORKTREE --json`.
fn folder_diff(h: &History) -> Value {
    diff(h, &["HEAD", "WORKTREE"])
}

/// What the folder's edits reach: the `through_dependency` of [`folder_diff`].
fn reach(h: &History) -> Value {
    let v = folder_diff(h);
    v["through_dependency"].clone()
}

/// Whether the list `list` holds `address`.
fn contains(list: &Value, address: &str) -> bool {
    list.as_array().is_some_and(|l| l.contains(&json!(address)))
}

/// The addresses of a list of entries.
fn addresses(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap_or_else(|| panic!("not a list: {list}"))
        .iter()
        .map(|e| e["address"].as_str().unwrap().to_string())
        .collect()
}

/// Every address under a cause or in `unattributed` of `through`.
fn listed(through: &Value) -> Vec<String> {
    let mut out: Vec<String> = through["causes"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|c| addresses(&c["definitions"]))
        .collect();
    out.extend(addresses(&through["unattributed"]));
    out
}

/// `value` with these keys taken out.
fn without(value: &Value, keys: &[&str]) -> Value {
    let mut v = value.clone();
    let o = v.as_object_mut().unwrap();
    for key in keys {
        o.remove(*key);
    }
    v
}

#[test]
fn an_edited_definition_lists_its_users_at_any_remove() {
    let h = package();
    h.write("a.py", A_EDITED);
    let t = reach(&h);
    assert_eq!(
        t,
        json!({
            "total": 2,
            "causes": [{
                "cause": "a.py:f",
                "affected": 2,
                "direct": 1,
                "definitions": [
                    {"address": "b.py:g", "from": null, "direct": true, "guess": null},
                    {"address": "c.py:h", "from": null, "direct": false, "guess": null},
                ],
            }],
            "unattributed": [],
            "basis": "uses_at_head",
            "cannot_speak_for": [],
        })
    );
}

#[test]
fn a_clean_folder_gives_an_empty_answer() {
    let h = package();
    let v = folder_diff(&h);
    let t = &v["through_dependency"];
    assert_eq!(t["total"], json!(0));
    assert_eq!(t["causes"], json!([]));
    assert_eq!(t["unattributed"], json!([]));
    assert_eq!(t["cannot_speak_for"], json!([]));
    assert_eq!(v["inputs_changed"], json!([]));
    let bare = diff(&h, &["HEAD", "WORKTREE", "--no-deps"]);
    assert!(bare.get("inputs_changed").is_none(), "{bare}");
    let keys = ["dependency_half", "through_dependency", "inputs_changed"];
    assert_eq!(without(&v, &keys), without(&bare, &keys));
}

#[test]
fn the_walk_stops_at_another_edited_definition() {
    let h = package();
    h.write("a.py", A_EDITED);
    h.write("b.py", B_EDITED);
    let t = reach(&h);
    assert_eq!(t["total"], json!(1));
    let causes = t["causes"].as_array().unwrap();
    assert_eq!(causes.len(), 1, "{t}");
    assert_eq!(causes[0]["cause"], json!("b.py:g"));
    assert_eq!(addresses(&causes[0]["definitions"]), ["c.py:h"]);
}

#[test]
fn an_edited_import_line_is_walked_from_apart() {
    let h = package();
    h.write("b.py", B_IMPORTS);
    let t = reach(&h);
    assert_eq!(t["causes"], json!([]), "{t}");
    assert_eq!(t["cannot_speak_for"], json!(["b.py:g"]));
    assert_eq!(
        t["unattributed"],
        json!([{"address": "c.py:h", "from": null, "direct": false, "guess": null}])
    );
    assert!(t["unattributed"][0].get("resolves_differently").is_none());
}

#[test]
fn one_the_answer_cannot_speak_for_is_not_listed_as_reached() {
    let h = package();
    h.write("a.py", A_EDITED);
    h.write("b.py", B_IMPORTS);
    let t = reach(&h);
    // `f` reaches nothing past `g`, which the answer cannot speak for.
    assert_eq!(t["causes"], json!([]), "{t}");
    assert_eq!(t["cannot_speak_for"], json!(["b.py:g"]));
    assert_eq!(addresses(&t["unattributed"]), ["c.py:h"]);
    assert_eq!(t["total"], json!(1));
}

#[test]
fn a_removed_definition_is_no_cause() {
    let h = package();
    h.write("a.py", "\n");
    let t = reach(&h);
    assert_eq!(t["causes"], json!([]), "{t}");
    assert!(contains(&t["cannot_speak_for"], "b.py:g"), "{t}");
    assert_eq!(addresses(&t["unattributed"]), ["c.py:h"]);
}

#[test]
fn a_rename_its_users_follow_lists_nothing() {
    let h = package();
    h.write("a.py", A.replace("def f()", "def f2()"));
    h.write(
        "b.py",
        B.replace("import f\n", "import f2\n")
            .replace("f()", "f2()"),
    );
    let t = reach(&h);
    assert_eq!(t["total"], json!(0), "{t}");
    assert_eq!(t["cannot_speak_for"], json!([]), "{t}");
}

#[test]
fn a_rename_a_user_did_not_follow() {
    let h = package();
    h.write("a.py", A.replace("def f()", "def f2()"));
    let t = reach(&h);
    assert!(contains(&t["cannot_speak_for"], "b.py:g"), "{t}");
    assert_eq!(addresses(&t["unattributed"]), ["c.py:h"]);
}

#[test]
fn a_reached_definition_that_was_renamed_has_from() {
    let h = package();
    h.write("a.py", A_EDITED);
    h.write("c.py", C.replace("def h()", "def h2()"));
    let t = reach(&h);
    let causes = t["causes"].as_array().unwrap();
    assert_eq!(causes.len(), 1, "{t}");
    assert_eq!(causes[0]["cause"], json!("a.py:f"));
    let h2 = causes[0]["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["address"] == json!("c.py:h2"))
        .unwrap_or_else(|| panic!("no c.py:h2 in {t}"));
    assert_eq!(h2["from"], json!("c.py:h"));
}

#[test]
fn an_added_definition_may_take_an_unresolved_name() {
    let e = "def user():\n    return helper()\n";
    let h = planted(
        &[
            ("a.py", A),
            ("b.py", B),
            ("c.py", C),
            ("d.py", D),
            ("e.py", e),
        ],
        &[],
    );
    h.write("a.py", format!("{A}\n\ndef helper():\n    return 2\n"));
    let t = reach(&h);
    assert!(contains(&t["cannot_speak_for"], "e.py:user"), "{t}");
}

#[test]
fn an_added_definition_takes_a_name_settled_on_another_definition() {
    // `g`'s `f` is settled on `a.py:f`; an `f` added to `d.py` may take it.
    let h = package();
    h.write("d.py", format!("{D}\n\ndef f():\n    return 5\n"));
    assert_eq!(
        reach(&h),
        json!({
            "total": 1,
            "causes": [],
            "unattributed": [
                {"address": "c.py:h", "from": null, "direct": false, "guess": null},
            ],
            "basis": "uses_at_head",
            "cannot_speak_for": ["b.py:g"],
        })
    );
}

#[test]
fn a_definition_of_the_same_name_is_no_writer_of_it() {
    // `e.py` defines a `helper` nothing uses: its own name binds, and is no use.
    let e = "def helper():\n    return 0\n";
    let h = planted(
        &[
            ("a.py", A),
            ("b.py", B),
            ("c.py", C),
            ("d.py", D),
            ("e.py", e),
        ],
        &[],
    );
    h.write("d.py", format!("{D}\n\ndef helper():\n    return 5\n"));
    assert_eq!(
        reach(&h),
        json!({
            "total": 0,
            "causes": [],
            "unattributed": [],
            "basis": "uses_at_head",
            "cannot_speak_for": [],
        })
    );
}

/// `e.py`: `outer` writes a local `x`, in a nested function that is no definition.
const LOCAL_X: &str =
    "def outer():\n    x = 1\n\n    def inner():\n        return x\n\n    return inner()\n";

#[test]
fn a_local_name_in_another_file_is_not_taken() {
    // `outer` writes the local `x`; the index scopes a local to its file, so an `x`
    // added to `d.py` does not take it.
    let e = LOCAL_X;
    let files = [
        ("a.py", A),
        ("b.py", B),
        ("c.py", C),
        ("d.py", D),
        ("e.py", e),
    ];
    let index = index_of(&files, &[])
        .local(At("e.py", "x", 1), 1)
        .local(At("e.py", "x", 2), 1);
    let h = plant(&files, index);
    h.write("d.py", format!("{D}\n\ndef x():\n    return 5\n"));
    assert_eq!(
        reach(&h),
        json!({
            "total": 0,
            "causes": [],
            "unattributed": [],
            "basis": "uses_at_head",
            "cannot_speak_for": [],
        })
    );
}

#[test]
fn a_local_name_in_the_added_definitions_file_is_taken() {
    // An `x` added to `e.py`, the file whose index numbered the local `x` that `outer`
    // writes: `outer` is taken.
    let files = [
        ("a.py", A),
        ("b.py", B),
        ("c.py", C),
        ("d.py", D),
        ("e.py", LOCAL_X),
    ];
    let index = index_of(&files, &[])
        .local(At("e.py", "x", 1), 1)
        .local(At("e.py", "x", 2), 1);
    let h = plant(&files, index);
    h.write("e.py", format!("{LOCAL_X}\n\ndef x():\n    return 5\n"));
    assert_eq!(
        reach(&h),
        json!({
            "total": 0,
            "causes": [],
            "unattributed": [],
            "basis": "uses_at_head",
            "cannot_speak_for": ["e.py:outer"],
        })
    );
}

#[test]
fn an_added_definition_may_take_a_name_outside_the_repository() {
    let e = "def user():\n    return len([])\n";
    let files = [
        ("a.py", A),
        ("b.py", B),
        ("c.py", C),
        ("d.py", D),
        ("e.py", e),
    ];
    let index = index_of(&files, &[]).outside(At("e.py", "len", 1), "builtins/len().");
    let h = plant(&files, index);
    h.write("a.py", format!("{A}\n\ndef len(x):\n    return 0\n"));
    let t = reach(&h);
    assert_eq!(t["cannot_speak_for"], json!(["e.py:user"]), "{t}");
}

#[test]
fn an_added_definition_may_take_a_name_turned_away() {
    // The index gives both `g` to `a.py:f`; the one of `y.py` is turned away.
    let files = [
        ("a.py", "def f():\n    pass\n"),
        ("x.py", "from a import f as g\n\ndef inx():\n    g()\n"),
        ("y.py", "from x import g\n\ndef iny():\n    g()\n"),
    ];
    let index = FakeIndex::new(python(), &files)
        .refer(At("x.py", "g", 2), "a.py:f")
        .refer(At("y.py", "g", 2), "a.py:f");
    let h = plant(&files, index);
    let at_head = parse(&run(&h, &["users", "a.py:f", "--at", "HEAD", "--json"], 0));
    assert_eq!(
        at_head["remainder"]["items"][0]["why"],
        json!("turned away")
    );
    h.write("a.py", "def f():\n    pass\n\n\ndef g():\n    pass\n");
    let t = reach(&h);
    // `inx`, whose `g` is settled on `a.py:f`, is taken as well.
    assert_eq!(
        t["cannot_speak_for"],
        json!(["x.py:inx", "y.py:iny"]),
        "{t}"
    );
}

#[test]
fn a_definition_moved_to_another_file_is_not_spoken_for() {
    // HEAD's `e.py`: `q` calls `c.py:h`.
    let e = "from c import h\n\n\ndef q():\n    return h()\n";
    let h = planted(
        &[
            ("a.py", A),
            ("b.py", B),
            ("c.py", C),
            ("d.py", D),
            ("e.py", e),
        ],
        &[(At("e.py", "h", 2), "c.py:h")],
    );
    // `g` moved from `b.py` to `d.py`, and `c.py` follows it.
    h.write("b.py", "from a import f\n");
    h.write(
        "d.py",
        format!("from a import f\n\n\n{D}\n\ndef g():\n    return f()\n"),
    );
    h.write("c.py", C.replace("from b import g", "from d import g"));
    let t = reach(&h);
    assert!(contains(&t["cannot_speak_for"], "d.py:g"), "{t}");
    assert_eq!(t["causes"], json!([]), "{t}");
    // `h`, which used `g` at HEAD, cannot be spoken for; what uses it is reached apart.
    assert!(contains(&t["cannot_speak_for"], "c.py:h"), "{t}");
    assert_eq!(addresses(&t["unattributed"]), ["e.py:q"], "{t}");
}

#[test]
fn a_definition_under_two_causes_is_counted_once() {
    // HEAD's `e.py`: `m` calls `f` and `k`.
    let e = "from a import f\nfrom d import k\n\n\ndef m():\n    return f() + k()\n";
    let h = planted(
        &[
            ("a.py", A),
            ("b.py", B),
            ("c.py", C),
            ("d.py", D),
            ("e.py", e),
        ],
        &[
            (At("e.py", "f", 2), "a.py:f"),
            (At("e.py", "k", 2), "d.py:k"),
        ],
    );
    h.write("a.py", A_EDITED);
    h.write("d.py", "def k():\n    return 7\n");
    let t = reach(&h);
    let causes = t["causes"].as_array().unwrap();
    assert_eq!(causes.len(), 2, "{t}");
    assert_eq!(causes[0]["cause"], json!("a.py:f"));
    assert_eq!(
        addresses(&causes[0]["definitions"]),
        ["b.py:g", "c.py:h", "e.py:m"]
    );
    assert_eq!(causes[1]["cause"], json!("d.py:k"));
    assert_eq!(addresses(&causes[1]["definitions"]), ["e.py:m"]);
    assert_eq!(t["total"], json!(3), "{t}");
}

#[test]
fn causes_are_ordered_by_affected_then_by_name() {
    // `d.py` defines `k`, then `j`; in `e.py`, `m` calls `k`, `n` calls `m`, `o` calls `j`.
    let d = "def k():\n    return 0\n\n\ndef j():\n    return 0\n";
    let e = "from d import k, j\n\n\ndef m():\n    return k()\n\n\n\
             def n():\n    return m()\n\n\ndef o():\n    return j()\n";
    let h = planted(
        &[
            ("a.py", A),
            ("b.py", B),
            ("c.py", C),
            ("d.py", d),
            ("e.py", e),
        ],
        &[
            (At("e.py", "k", 2), "d.py:k"),
            (At("e.py", "m", 2), "e.py:m"),
            (At("e.py", "j", 2), "d.py:j"),
        ],
    );
    h.write("a.py", A_EDITED);
    h.write(
        "d.py",
        "def k():\n    return 1\n\n\ndef j():\n    return 2\n",
    );
    let t = reach(&h);
    let order: Vec<(&str, u64)> = t["causes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["cause"].as_str().unwrap(),
                c["affected"].as_u64().unwrap(),
            )
        })
        .collect();
    // Most affected first, then by address, as a commit's answer gives them.
    assert_eq!(order, [("a.py:f", 2), ("d.py:k", 2), ("d.py:j", 1)], "{t}");
}

#[test]
fn a_held_file_is_not_spoken_for() {
    let h = package();
    h.write("b.py", "from a import f\n\n\ndef g():\n    return (f()\n");
    let v = folder_diff(&h);
    assert_eq!(v["held"], json!(["b.py"]));
    let t = &v["through_dependency"];
    assert!(contains(&t["cannot_speak_for"], "b.py"), "{t}");
    assert!(contains(&t["cannot_speak_for"], "b.py:g"), "{t}");
    assert_eq!(addresses(&t["unattributed"]), ["c.py:h"]);
}

#[test]
fn a_definition_written_twice_keeps_its_ordinals() {
    let a = "if True:\n    def f():\n        return 1\nelse:\n    def f():\n        return 2\n";
    let h = planted(&[("a.py", a), ("b.py", B), ("c.py", C), ("d.py", D)], &[]);
    h.write("a.py", a.replace("return 2", "z = 4\n        return 2 + z"));
    let t = reach(&h);
    let causes = t["causes"].as_array().unwrap();
    assert_eq!(causes.len(), 1, "{t}");
    assert_eq!(causes[0]["cause"], json!("a.py:f#2"));
    assert!(
        addresses(&causes[0]["definitions"]).contains(&"b.py:g".to_string()),
        "{t}"
    );
}

#[test]
fn a_changed_input_is_listed() {
    // A stub beside the source: the indexer is shown it, and no language claims it.
    let files = [("a.py", A), ("b.py", B), ("c.py", C), ("d.py", D)];
    let mut h = History::new();
    for (path, text) in files {
        h.write(path, text);
    }
    h.write("a.pyi", "def f() -> int: ...\n");
    h.fake("one", index_of(&files, &[]).scip());
    h.commit("one");
    assert_eq!(folder_diff(&h)["inputs_changed"], json!([]));
    h.write("a.pyi", "def f() -> str: ...\n");
    assert_eq!(folder_diff(&h)["inputs_changed"], json!(["a.pyi"]));
}

#[test]
fn a_language_with_no_indexer_beside_one_with() {
    let files = [("a.py", A), ("b.py", B), ("c.py", C), ("d.py", D)];
    let mut h = History::new();
    for (path, text) in files {
        h.write(path, text);
    }
    h.write("x.hs", "main = putStrLn \"hello\"\n");
    h.fake("one", index_of(&files, &[]).scip());
    h.commit("one");
    h.write("a.py", A_EDITED);
    let v = folder_diff(&h);
    let entries = v["dependency_half"]["languages"].as_array().unwrap();
    let entry = |language: &str| {
        entries
            .iter()
            .find(|e| e["language"] == json!(language))
            .unwrap_or_else(|| panic!("no {language} in {v}"))
            .clone()
    };
    // As a commit's diff gives it.
    assert_eq!(
        entry("haskell"),
        json!({
            "language": "haskell", "status": "none", "reason": "no indexer for this language",
            "indexer": null, "version": null, "mode": null, "names": null,
            "unresolved": null, "distrusted": null, "recovered": null,
        })
    );
    assert_eq!(entry("python")["status"], json!("head"));
    let causes = v["through_dependency"]["causes"].as_array().unwrap();
    assert_eq!(causes[0]["cause"], json!("a.py:f"), "{v}");
}

#[test]
fn heads_half_that_cannot_be_had_gives_todays_answer() {
    let h = package();
    h.write("a.py", A_EDITED);
    let failing = h.failing("it would fail");
    let args = ["diff", "HEAD", "WORKTREE", "--json"];
    let v = parse(&run_as(&h, &failing, &args, 0, &[]));
    assert!(v["through_dependency"].is_null(), "{v}");
    let entries = v["dependency_half"]["languages"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{v}");
    assert_eq!(entries[0]["status"], json!("unavailable"));
    assert!(entries[0]["reason"].as_str().is_some_and(|r| !r.is_empty()));
    let bare = parse(&run_as(
        &h,
        &failing,
        &["diff", "HEAD", "WORKTREE", "--no-deps", "--json"],
        0,
        &[],
    ));
    let keys = ["dependency_half", "inputs_changed"];
    assert_eq!(without(&v, &keys), without(&bare, &keys));
}

#[test]
fn the_same_bytes_twice_and_with_one_thread() {
    let h = package();
    h.write("a.py", A_EDITED);
    let args = ["diff", "HEAD", "WORKTREE", "--json"];
    let fake = h.fake_program();
    let once = run(&h, &args, 0).stdout;
    let again = run(&h, &args, 0).stdout;
    let single = run_as(
        &h,
        &fake,
        &args,
        0,
        &[("RAYON_NUM_THREADS", OsString::from("1"))],
    )
    .stdout;
    assert_eq!(once, again);
    assert_eq!(once, single);
}

/// Reads the folder's answer of `h`, then commits the folder with `index` its tree's
/// index, and checks that every definition `diff HEAD~1 HEAD` lists, under a cause or in
/// `unattributed`, is under a cause, in `unattributed` or in `cannot_speak_for` of the
/// folder's answer; the commit must list one at least.
fn the_folder_covers_the_commit(h: &mut History, index: FakeIndex) {
    let folder = reach(h);
    let mut spoken: Vec<String> = listed(&folder);
    spoken.extend(
        folder["cannot_speak_for"]
            .as_array()
            .unwrap_or_else(|| panic!("{folder}"))
            .iter()
            .map(|a| a.as_str().unwrap().to_string()),
    );
    h.fake("two", index.scip());
    h.commit("two");
    let committed = diff(h, &["HEAD~1", "HEAD"])["through_dependency"].clone();
    let found = listed(&committed);
    assert!(!found.is_empty(), "{committed}");
    for address in &found {
        assert!(
            spoken.contains(address),
            "{address}: {folder} against {committed}"
        );
    }
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists() {
    let mut h = package();
    h.write("a.py", A_EDITED);
    let files = [("a.py", A_EDITED), ("b.py", B), ("c.py", C), ("d.py", D)];
    the_folder_covers_the_commit(&mut h, index_of(&files, &[]));
}

/// A second `f`, in `a2.py`.
const A2: &str = "def f():\n    return 2\n";

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_an_import_line_edit() {
    let mut h = planted(
        &[
            ("a.py", A),
            ("a2.py", A2),
            ("b.py", B),
            ("c.py", C),
            ("d.py", D),
        ],
        &[],
    );
    let b = B.replace("from a import f", "from a2 import f");
    h.write("b.py", &b);
    let files = [
        ("a.py", A),
        ("a2.py", A2),
        ("b.py", &b),
        ("c.py", C),
        ("d.py", D),
    ];
    let index = FakeIndex::new(python(), &files)
        .refer(At("b.py", "f", 2), "a2.py:f")
        .refer(At("c.py", "g", 2), "b.py:g");
    the_folder_covers_the_commit(&mut h, index);
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_a_removal() {
    let mut h = package();
    h.write("a.py", "\n");
    let files = [("a.py", "\n"), ("b.py", B), ("c.py", C), ("d.py", D)];
    // `g`'s `f` is referred to nothing.
    let index = FakeIndex::new(python(), &files).refer(At("c.py", "g", 2), "b.py:g");
    the_folder_covers_the_commit(&mut h, index);
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_a_rename_a_user_did_not_follow() {
    let mut h = package();
    let a = A.replace("def f()", "def f2()");
    h.write("a.py", &a);
    let files = [("a.py", a.as_str()), ("b.py", B), ("c.py", C), ("d.py", D)];
    let index = FakeIndex::new(python(), &files).refer(At("c.py", "g", 2), "b.py:g");
    the_folder_covers_the_commit(&mut h, index);
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_an_added_definition_takes_an_unresolved_name()
 {
    let e = "def user():\n    return helper()\n";
    let mut h = planted(
        &[
            ("a.py", A),
            ("b.py", B),
            ("c.py", C),
            ("d.py", D),
            ("e.py", e),
        ],
        &[],
    );
    let a = format!("{A}\n\ndef helper():\n    return 2\n");
    h.write("a.py", &a);
    let files = [
        ("a.py", a.as_str()),
        ("b.py", B),
        ("c.py", C),
        ("d.py", D),
        ("e.py", e),
    ];
    let index = index_of(&files, &[(At("e.py", "helper", 1), "a.py:helper")]);
    the_folder_covers_the_commit(&mut h, index);
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_a_cause_is_renamed_and_changed() {
    let mut h = package();
    let a = A_EDITED.replace("def f()", "def f2()");
    let b = B
        .replace("import f\n", "import f2\n")
        .replace("f()", "f2()");
    h.write("a.py", &a);
    h.write("b.py", &b);
    let files = [("a.py", a.as_str()), ("b.py", &b), ("c.py", C), ("d.py", D)];
    let index = FakeIndex::new(python(), &files)
        .refer(At("b.py", "f2", 2), "a.py:f2")
        .refer(At("c.py", "g", 2), "b.py:g");
    the_folder_covers_the_commit(&mut h, index);
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_an_override_is_added() {
    let u = "class Base:\n    def save(self):\n        return 1\n\n\n\
             class Child(Base):\n    def other(self):\n        return 2\n";
    let v = "from u import Child\n\n\ndef caller():\n    return Child().save()\n";
    let w = "from v import caller\n\n\ndef top():\n    return caller()\n";
    let x = "from u import Child\n\n\nclass G(Child):\n    def run(self):\n        return self.save()\n";
    let refer = |index: FakeIndex, save: &str| {
        index
            .refer(At("u.py", "Base", 2), "u.py:Base")
            .refer(At("v.py", "Child", 2), "u.py:Child")
            .refer(At("v.py", "save", 1), save)
            .refer(At("w.py", "caller", 2), "v.py:caller")
            .refer(At("x.py", "Child", 2), "u.py:Child")
            .refer(At("x.py", "save", 1), save)
    };
    let files = [("u.py", u), ("v.py", v), ("w.py", w), ("x.py", x)];
    let mut h = plant(
        &files,
        refer(FakeIndex::new(python(), &files), "u.py:Base.save"),
    );
    let u = format!("{u}\n    def save(self):\n        return 3\n");
    h.write("u.py", &u);
    let files = [("u.py", u.as_str()), ("v.py", v), ("w.py", w), ("x.py", x)];
    let index = refer(FakeIndex::new(python(), &files), "u.py:Child.save");
    the_folder_covers_the_commit(&mut h, index);
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_a_definition_shadows_an_imported_name() {
    let mut h = package();
    let b = format!("{B}\n\ndef f():\n    return 9\n");
    h.write("b.py", &b);
    let files = [("a.py", A), ("b.py", &b), ("c.py", C), ("d.py", D)];
    let index = FakeIndex::new(python(), &files)
        .refer(At("b.py", "f", 2), "b.py:f")
        .refer(At("c.py", "g", 2), "b.py:g");
    the_folder_covers_the_commit(&mut h, index);
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_a_star_imported_name_is_shadowed() {
    let b = "from a import *\n\n\ndef g():\n    return f()\n";
    let files = [("a.py", A), ("b.py", b), ("c.py", C), ("d.py", D)];
    let index = FakeIndex::new(python(), &files)
        .refer(At("b.py", "f", 1), "a.py:f")
        .refer(At("c.py", "g", 2), "b.py:g");
    let mut h = plant(&files, index);
    let b = format!("{b}\n\ndef f():\n    return 9\n");
    h.write("b.py", &b);
    let files = [("a.py", A), ("b.py", &b), ("c.py", C), ("d.py", D)];
    let index = FakeIndex::new(python(), &files)
        .refer(At("b.py", "f", 1), "b.py:f")
        .refer(At("c.py", "g", 2), "b.py:g");
    the_folder_covers_the_commit(&mut h, index);
}

/// `n.py`: `J(K)`, whose `run` calls `self.go()`.
const N: &str = "from m import K\n\n\nclass J(K):\n    def run(self):\n        return self.go()\n";
/// `o.py`: `top` calls `J().run()`.
const O: &str = "from n import J\n\n\ndef top():\n    return J().run()\n";

/// The index of `files`, with `n.py` and `o.py` as [`N`] and [`O`], where `n.py`'s `go`
/// refers to `go`.
fn subclass_index(files: &[(&str, &str)], go: &str) -> FakeIndex {
    FakeIndex::new(python(), files)
        .refer(At("n.py", "K", 2), "m.py:K")
        .refer(At("n.py", "go", 1), go)
        .refer(At("o.py", "J", 2), "n.py:J")
        .refer(At("o.py", "run", 1), "n.py:J.run")
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_a_class_changes_its_bases() {
    let m = "class A:\n    def go(self):\n        return 1\n\n\n\
             class B:\n    def go(self):\n        return 2\n\n\n\
             class K(A):\n    def own(self):\n        return self.go()\n";
    let index = |m: &str, base: &str| {
        let files = [("m.py", m), ("n.py", N), ("o.py", O)];
        let go = format!("m.py:{base}.go");
        subclass_index(&files, &go)
            .refer(At("m.py", base, 2), &format!("m.py:{base}"))
            .refer(At("m.py", "go", 3), &go)
    };
    let mut h = plant(&[("m.py", m), ("n.py", N), ("o.py", O)], index(m, "A"));
    let m = m.replace("class K(A)", "class K(B)");
    h.write("m.py", &m);
    the_folder_covers_the_commit(&mut h, index(&m, "B"));
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_a_class_with_no_members_changes_its_bases()
 {
    // `K` holds no member of its own, yet passes the inherited `go` on to `J`.
    let m = "class A:\n    def go(self):\n        return 1\n\n\n\
             class B:\n    def go(self):\n        return 2\n\n\n\
             class K(A):\n    pass\n";
    let index = |m: &str, base: &str| {
        let files = [("m.py", m), ("n.py", N), ("o.py", O)];
        subclass_index(&files, &format!("m.py:{base}.go"))
            .refer(At("m.py", base, 2), &format!("m.py:{base}"))
    };
    let mut h = plant(&[("m.py", m), ("n.py", N), ("o.py", O)], index(m, "A"));
    let m = m.replace("class K(A)", "class K(B)");
    h.write("m.py", &m);
    the_folder_covers_the_commit(&mut h, index(&m, "B"));
}

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists_after_the_bases_of_a_class_it_cannot_speak_for_may_have_changed()
 {
    let p = "class A:\n    def go(self):\n        return 1\n";
    let q = "class A:\n    def go(self):\n        return 2\n";
    let m = "from p import A\n\n\nclass K(A):\n    def own(self):\n        return 0\n";
    let index = |m: &str, module: &str| {
        let files = [
            ("m.py", m),
            ("n.py", N),
            ("o.py", O),
            ("p.py", p),
            ("q.py", q),
        ];
        subclass_index(&files, &format!("{module}.py:A.go"))
            .refer(At("m.py", "A", 2), &format!("{module}.py:A"))
    };
    let mut h = plant(
        &[
            ("m.py", m),
            ("n.py", N),
            ("o.py", O),
            ("p.py", p),
            ("q.py", q),
        ],
        index(m, "p"),
    );
    let m = m.replace("from p import A", "from q import A");
    h.write("m.py", &m);
    let t = reach(&h);
    assert!(contains(&t["cannot_speak_for"], "m.py:K"), "{t}");
    the_folder_covers_the_commit(&mut h, index(&m, "q"));
}

#[test]
fn the_members_of_a_class_reached_from_a_changed_class_are_not_spoken_for() {
    let m = "class K:\n    def own(self):\n        return 0\n";
    let n = "from m import K\n\n\nclass J(K):\n    def run(self):\n        return 1\n\n    \
             class Inner:\n        def deep(self):\n            return 2\n";
    let o = "from n import J\n\n\ndef top():\n    return J().run()\n\n\n\
             def low():\n    return J.Inner().deep()\n";
    let files = [("m.py", m), ("n.py", n), ("o.py", o)];
    let index = FakeIndex::new(python(), &files)
        .refer(At("n.py", "K", 2), "m.py:K")
        .refer(At("o.py", "J", 2), "n.py:J")
        .refer(At("o.py", "run", 1), "n.py:J.run")
        .refer(At("o.py", "J", 3), "n.py:J")
        .refer(At("o.py", "Inner", 1), "n.py:J.Inner")
        .refer(At("o.py", "deep", 1), "n.py:J.Inner.deep");
    let h = plant(&files, index);
    h.write("m.py", m.replace("class K:", "class K(object):"));
    let entry = |address: &str, direct: bool| json!({"address": address, "from": null, "direct": direct, "guess": null});
    assert_eq!(
        reach(&h),
        json!({
            "total": 3,
            "causes": [{
                "cause": "m.py:K",
                "affected": 3,
                "direct": 1,
                "definitions": [
                    entry("n.py:J", true),
                    entry("o.py:low", false),
                    entry("o.py:top", false),
                ],
            }],
            "unattributed": [],
            "basis": "uses_at_head",
            "cannot_speak_for": [
                "m.py:K.own",
                "n.py:J.Inner",
                "n.py:J.Inner.deep",
                "n.py:J.run",
            ],
        })
    );
}

#[test]
fn the_members_of_a_class_reached_only_through_a_member_are_left() {
    // `J`, reached from the changed `K`, gives up its members, `J.Inner` among them.
    // `P`'s shell uses `J.Inner` only: one round, so `P` is reached apart from it and
    // `P.m` does not join.
    let m = "class K:\n    def own(self):\n        return 0\n";
    let n = "from m import K\n\n\nclass J(K):\n    class Inner:\n        \
             def deep(self):\n            return 2\n";
    let p = "from n import J\n\n\nclass P(J.Inner):\n    def m(self):\n        return 1\n";
    let files = [("m.py", m), ("n.py", n), ("p.py", p)];
    // On purpose, the index refers only `Inner` in `P(J.Inner)`, not `J`, which a real
    // index would also refer to `n.py:J`; then `P` would be reached from `K` and `P.m`
    // would join. The use is one the language itself would not produce, arranged so to
    // pin the one-round rule.
    let index = FakeIndex::new(python(), &files)
        .refer(At("n.py", "K", 2), "m.py:K")
        .refer(At("p.py", "Inner", 1), "n.py:J.Inner");
    let h = plant(&files, index);
    h.write("m.py", m.replace("class K:", "class K(object):"));
    let entry = |address: &str, direct: bool| json!({"address": address, "from": null, "direct": direct, "guess": null});
    assert_eq!(
        reach(&h),
        json!({
            "total": 2,
            "causes": [{
                "cause": "m.py:K",
                "affected": 1,
                "direct": 1,
                "definitions": [entry("n.py:J", true)],
            }],
            "unattributed": [entry("p.py:P", false)],
            "basis": "uses_at_head",
            "cannot_speak_for": ["m.py:K.own", "n.py:J.Inner", "n.py:J.Inner.deep"],
        })
    );
}

#[test]
fn a_changed_function_adds_no_members() {
    let n = "from a import f\n\n\nclass L:\n    x = f()\n\n    def m(self):\n        return 1\n";
    let files = [("a.py", A), ("n.py", n)];
    let index = FakeIndex::new(python(), &files).refer(At("n.py", "f", 2), "a.py:f");
    let h = plant(&files, index);
    h.write("a.py", A_EDITED);
    assert_eq!(
        reach(&h),
        json!({
            "total": 1,
            "causes": [{
                "cause": "a.py:f",
                "affected": 1,
                "direct": 1,
                "definitions": [
                    {"address": "n.py:L", "from": null, "direct": true, "guess": null},
                ],
            }],
            "unattributed": [],
            "basis": "uses_at_head",
            "cannot_speak_for": [],
        })
    );
}

/// A known limit, to be turned around when it is closed: a name that a file gets
/// through another file's import line is not followed. HEAD's table does not record
/// which file a name was imported through, so when that import line is edited, what uses
/// the name in other files is in neither list of the folder's answer, while the commit
/// the folder becomes lists it.
#[test]
fn a_name_got_through_another_files_import_line_is_a_known_limit() {
    let init = "from .fast import solve\n";
    let fast = "def solve():\n    return 1\n";
    let slow = "def solve():\n    return 2\n";
    let user = "from pkg import solve\n\n\ndef run():\n    return solve()\n";
    let top = "from user import run\n\n\ndef main():\n    return run()\n";
    let index = |init: &str, to: &str| {
        let files = [
            ("pkg/__init__.py", init),
            ("pkg/fast.py", fast),
            ("pkg/slow.py", slow),
            ("top.py", top),
            ("user.py", user),
        ];
        FakeIndex::new(python(), &files)
            .refer(At("user.py", "solve", 2), to)
            .refer(At("top.py", "run", 2), "user.py:run")
    };
    let mut h = plant(
        &[
            ("pkg/__init__.py", init),
            ("pkg/fast.py", fast),
            ("pkg/slow.py", slow),
            ("top.py", top),
            ("user.py", user),
        ],
        index(init, "pkg/fast.py:solve"),
    );
    let init = init.replace(".fast", ".slow");
    h.write("pkg/__init__.py", &init);
    let folder = reach(&h);
    let mut spoken = listed(&folder);
    spoken.extend(
        folder["cannot_speak_for"]
            .as_array()
            .unwrap_or_else(|| panic!("{folder}"))
            .iter()
            .map(|a| a.as_str().unwrap().to_string()),
    );
    h.fake("two", index(&init, "pkg/slow.py:solve").scip());
    h.commit("two");
    let committed = diff(&h, &["HEAD~1", "HEAD"])["through_dependency"].clone();
    let found = listed(&committed);
    for address in ["user.py:run", "top.py:main"] {
        assert!(found.contains(&address.to_string()), "{committed}");
        assert!(!spoken.contains(&address.to_string()), "{folder}");
    }
}

#[test]
fn a_commits_answer_has_no_key_of_the_folders() {
    let mut h = package();
    // `f` taken out: `g`, which used it, has no cause.
    let files = [("a.py", "\n"), ("b.py", B), ("c.py", C), ("d.py", D)];
    for (path, text) in files {
        h.write(path, text);
    }
    h.fake("two", index_of(&files, &[]).scip());
    h.commit("two");
    let v = diff(&h, &["HEAD~1", "HEAD"]);
    assert!(v.get("inputs_changed").is_none(), "{v}");
    let t = v["through_dependency"].as_object().unwrap();
    let mut keys: Vec<&str> = t.keys().map(String::as_str).collect();
    keys.sort();
    assert_eq!(keys, ["causes", "total", "unattributed"], "{v}");
    assert!(!t["unattributed"].as_array().unwrap().is_empty(), "{v}");
    for entry in t["unattributed"].as_array().unwrap() {
        assert!(entry.get("resolves_differently").is_some(), "{v}");
    }
}

#[test]
fn another_first_revision_answers_as_before() {
    let mut h = package();
    h.write("d.py", "def k():\n    return 9\n");
    h.commit("two");
    h.write("a.py", A_EDITED);
    let v = diff(&h, &["HEAD~1", "WORKTREE"]);
    assert!(v["through_dependency"].is_null(), "{v}");
    let entries = v["dependency_half"]["languages"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{v}");
    assert_eq!(entries[0]["status"], json!("skipped"));
    assert_eq!(
        entries[0]["reason"],
        json!("looked for in the working folder only from HEAD")
    );
}

/// The first line of the text when the uses of HEAD were followed.
const FOLLOWED: &str = "Changes through a dependency are followed along the uses of HEAD: the working folder is not indexed.";
/// The first line of the text when no language's table at HEAD was had, as before.
const NOT_LOOKED_FOR: &str =
    "Changes through a dependency are not looked for in the working folder.";
/// The first line of the text from another revision than HEAD to the folder.
const ONLY_FROM_HEAD: &str =
    "Changes through a dependency are looked for in the working folder only from HEAD.";
/// The line of a language whose table at HEAD was had.
const HEAD_LINE: &str =
    "Dependencies: python: the working folder is not indexed: the uses of HEAD are followed.";

/// HEAD's `e.py`: `p` calls `d.py:k`, `q` calls `p`.
const E: &str = "from d import k\n\n\ndef p():\n    return k()\n\n\ndef q():\n    return p()\n";

/// The package with `e.py`, committed; in the folder `f`'s body is edited and `k` is
/// renamed to `k2` in `d.py` only, so `p` writes a name the folder took away.
fn edited_with_e() -> History {
    let h = planted(
        &[
            ("a.py", A),
            ("b.py", B),
            ("c.py", C),
            ("d.py", D),
            ("e.py", E),
        ],
        &[
            (At("e.py", "k", 2), "d.py:k"),
            (At("e.py", "p", 2), "e.py:p"),
        ],
    );
    h.write("a.py", A_EDITED);
    h.write("d.py", D.replace("def k()", "def k2()"));
    h
}

/// The text of `diff` with `args`.
fn text(h: &History, args: &[&str]) -> String {
    let args = [&["diff"][..], args].concat();
    run(h, &args, 0).stdout
}

/// Whether `text` holds `lines` as whole lines, one after the other.
fn has_lines(text: &str, lines: &[&str]) -> bool {
    format!("\n{text}").contains(&format!("\n{}\n", lines.join("\n")))
}

/// `text` without its first line and its lines that begin `Dependencies: `.
fn lists_of(text: &str) -> Vec<&str> {
    text.lines()
        .skip(1)
        .filter(|l| !l.starts_with("Dependencies: "))
        .collect()
}

#[test]
fn the_text_of_an_edit() {
    let h = edited_with_e();
    let out = text(&h, &["HEAD", "WORKTREE"]);
    assert_eq!(out.lines().next(), Some(FOLLOWED), "{out}");
    let section = [
        "Changed through a dependency (3)",
        "  because a.py:f changed: 2 definitions, 1 of them direct",
        "  through a definition this answer cannot speak for: 1",
        "Definitions this answer cannot speak for: 1",
    ];
    assert!(has_lines(&out, &section), "{out}");
    assert!(has_lines(&out, &[HEAD_LINE]), "{out}");
    assert_eq!(out.lines().last(), Some(HEAD_LINE), "{out}");
    // In the place of a commit's: after the changed definitions, before the moved.
    let at = |line: &str| out.find(line).unwrap_or_else(|| panic!("{line}: {out}"));
    assert!(at("Changed (") < at(section[0]), "{out}");
    assert!(at(section[3]) < at("Moved or renamed"), "{out}");
}

#[test]
fn the_text_under_all_lists_every_address() {
    let h = edited_with_e();
    let out = text(&h, &["HEAD", "WORKTREE", "--all"]);
    assert_eq!(out.lines().next(), Some(FOLLOWED), "{out}");
    let section = [
        "Changed through a dependency (3)",
        "  because a.py:f changed: 2 definitions, 1 of them direct",
        "    b.py:g",
        "    c.py:h",
        "  through a definition this answer cannot speak for: 1",
        "    e.py:q",
        "Definitions this answer cannot speak for: 1",
        "  e.py:p",
    ];
    assert!(has_lines(&out, &section), "{out}");
}

#[test]
fn the_text_of_a_clean_folder() {
    let h = package();
    let out = text(&h, &["HEAD", "WORKTREE"]);
    assert_eq!(out.lines().next(), Some(FOLLOWED), "{out}");
    assert!(!out.contains("Changed through a dependency"), "{out}");
    assert!(!out.contains("cannot speak for"), "{out}");
    assert!(!out.contains("shown to the indexer"), "{out}");
    assert!(has_lines(&out, &[HEAD_LINE]), "{out}");
    let bare = text(&h, &["HEAD", "WORKTREE", "--no-deps"]);
    assert_eq!(bare.lines().next(), Some(NOT_LOOKED_FOR), "{bare}");
    assert_eq!(lists_of(&out), lists_of(&bare));
}

#[test]
fn the_text_when_heads_half_cannot_be_had() {
    let h = package();
    h.write("a.py", A_EDITED);
    let failing = h.failing("it would fail");
    let args = ["diff", "HEAD", "WORKTREE", "--json"];
    // The first run records the failure, which the later runs give as recorded.
    run_as(&h, &failing, &args, 0, &[]);
    let out = run_as(&h, &failing, &["diff", "HEAD", "WORKTREE"], 0, &[]).stdout;
    assert_eq!(out.lines().next(), Some(NOT_LOOKED_FOR), "{out}");
    assert!(!out.contains("Changed through a dependency"), "{out}");
    let v = parse(&run_as(&h, &failing, &args, 0, &[]));
    let reason = v["dependency_half"]["languages"][0]["reason"]
        .as_str()
        .unwrap()
        .to_string();
    assert!(!reason.is_empty(), "{v}");
    let line = format!("Dependencies: python: {reason}.");
    assert!(has_lines(&out, &[&line]), "{out}");
    let args = ["diff", "HEAD", "WORKTREE", "--no-deps"];
    let bare = run_as(&h, &failing, &args, 0, &[]).stdout;
    assert_eq!(bare.lines().next(), Some(NOT_LOOKED_FOR), "{bare}");
    assert_eq!(lists_of(&out), lists_of(&bare));
}

#[test]
fn the_text_when_heads_half_cannot_be_had_gives_its_advice_on_stderr() {
    let h = package();
    h.write("a.py", A_EDITED);
    let failing = h.failing("it would fail");
    // The first run records the failure, which the later runs give as recorded.
    run_as(
        &h,
        &failing,
        &["diff", "HEAD", "WORKTREE", "--json"],
        0,
        &[],
    );
    let out = run_as(&h, &failing, &["diff", "HEAD", "WORKTREE"], 0, &[]);
    // `users --at WORKTREE` fails with the reason and the advice, on stderr.
    let users = run_as(&h, &failing, &["users", "g", "--at", "WORKTREE"], 1, &[]);
    let said: Vec<&str> = users.stderr.lines().rev().take(2).collect();
    let advice = "Run `leyline index --deps --retry HEAD` to run it again.";
    assert_eq!(said[0], advice, "{}", users.stderr);
    assert!(
        said[1].starts_with("leyline: the dependency half cannot be had for python at HEAD: "),
        "{}",
        users.stderr
    );
    assert!(
        has_lines(&out.stderr, &[said[1], said[0]]),
        "{}",
        out.stderr
    );
    assert!(!out.stdout.contains(advice), "{}", out.stdout);
    let bare = run_as(
        &h,
        &failing,
        &["diff", "HEAD", "WORKTREE", "--no-deps"],
        0,
        &[],
    );
    assert_eq!(lists_of(&out.stdout), lists_of(&bare.stdout));
}

#[test]
fn the_text_from_another_revision() {
    let mut h = package();
    h.write("d.py", "def k():\n    return 9\n");
    h.commit("two");
    h.write("a.py", A_EDITED);
    let out = text(&h, &["HEAD~1", "WORKTREE"]);
    assert_eq!(out.lines().next(), Some(ONLY_FROM_HEAD), "{out}");
    assert!(!out.contains("Changed through a dependency"), "{out}");
    let line = "Dependencies: python: looked for in the working folder only from HEAD.";
    assert!(has_lines(&out, &[line]), "{out}");
    let bare = text(&h, &["HEAD~1", "WORKTREE", "--no-deps"]);
    assert_eq!(bare.lines().next(), Some(NOT_LOOKED_FOR), "{bare}");
}

#[test]
fn the_text_of_a_changed_input() {
    let files = [("a.py", A), ("b.py", B), ("c.py", C), ("d.py", D)];
    let mut h = History::new();
    for (path, text) in files {
        h.write(path, text);
    }
    h.write("a.pyi", "def f() -> int: ...\n");
    h.write("b.pyi", "def g() -> int: ...\n");
    h.fake("one", index_of(&files, &[]).scip());
    h.commit("one");
    assert!(
        !text(&h, &["HEAD", "WORKTREE"]).contains("shown to the indexer"),
        "a clean folder"
    );
    h.write("a.pyi", "def f() -> str: ...\n");
    let out = text(&h, &["HEAD", "WORKTREE"]);
    let line = "1 file shown to the indexer differs from HEAD: a.pyi";
    let formatting = out
        .lines()
        .position(|l| l.starts_with("Formatting, comments and docs only"))
        .unwrap_or_else(|| panic!("{out}"));
    assert_eq!(out.lines().nth(formatting + 1), Some(line), "{out}");
    h.write("b.pyi", "def g() -> str: ...\n");
    let out = text(&h, &["HEAD", "WORKTREE"]);
    let line = "2 files shown to the indexer differ from HEAD: a.pyi, b.pyi";
    assert!(has_lines(&out, &[line]), "{out}");
}

/// The package with `bad` beside it, files the indexer is not shown, committed.
fn with_files_not_covered(bad: &[&str]) -> History {
    let files = [("a.py", A), ("b.py", B), ("c.py", C), ("d.py", D)];
    let mut h = History::new();
    for (path, text) in files {
        h.write(path, text);
    }
    for path in bad {
        h.write(path, "def k():\n    return 0\n");
    }
    h.write(".fake-fails.pyi", format!("{}\n", bad.join("\n")));
    h.fake("one", index_of(&files, &[]).scip());
    h.commit("one");
    h
}

#[test]
fn the_text_names_files_not_covered_at_head() {
    let line = |end: &str| {
        format!(
            "Dependencies: python: the working folder is not indexed: the uses of HEAD are \
             followed; {end} at HEAD."
        )
    };
    let h = with_files_not_covered(&["bad.py"]);
    let picky = h.picky();
    let out = run_as(&h, &picky, &["diff", "HEAD", "WORKTREE"], 0, &[]).stdout;
    assert_eq!(out.lines().next(), Some(FOLLOWED), "{out}");
    assert!(has_lines(&out, &[&line("1 file not covered")]), "{out}");
    let h = with_files_not_covered(&["bad.py", "worse.py"]);
    let picky = h.picky();
    let out = run_as(&h, &picky, &["diff", "HEAD", "WORKTREE"], 0, &[]).stdout;
    assert!(has_lines(&out, &[&line("2 files not covered")]), "{out}");
}

#[test]
fn the_text_with_only_definitions_it_cannot_speak_for() {
    let h = package();
    // A second import line in `d.py`, whose `k` nothing uses.
    h.write("d.py", format!("import os\n{D}"));
    let v = folder_diff(&h);
    assert_eq!(v["through_dependency"]["total"], json!(0), "{v}");
    assert_eq!(
        v["through_dependency"]["cannot_speak_for"],
        json!(["d.py:k"])
    );
    let out = text(&h, &["HEAD", "WORKTREE"]);
    assert_eq!(out.lines().next(), Some(FOLLOWED), "{out}");
    assert!(
        has_lines(&out, &["Definitions this answer cannot speak for: 1"]),
        "{out}"
    );
    assert!(
        !out.lines()
            .any(|l| l.starts_with("Changed through a dependency")),
        "{out}"
    );
    let all = text(&h, &["HEAD", "WORKTREE", "--all"]);
    let lines = ["Definitions this answer cannot speak for: 1", "  d.py:k"];
    assert!(has_lines(&all, &lines), "{all}");
}
