//! `diff HEAD WORKTREE --json`: what the folder's edits reach, found by following HEAD's
//! uses back from the definitions the folder edited, with the definitions the answer
//! cannot speak for.
#![cfg(unix)]

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use common::{History, Out, run_in_env};
use serde_json::{Value, json};
use sorcerer_leyline_deps::testing::{At, FakeIndex};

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
        ("LEYLINE_NODE", OsString::from("/bin/sh")),
        ("HOME", home.clone().into_os_string()),
        ("XDG_CONFIG_HOME", home.join("xdg").into_os_string()),
        ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
        ("GIT_CONFIG_SYSTEM", OsString::from("/dev/null")),
        ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
    ];
    env.extend(more.iter().cloned());
    run_in_env(&h.store(), &h.r, args, code, &env)
}

/// The binary with the fake indexer, expecting `code`.
fn run(h: &History, args: &[&str], code: i32) -> Out {
    run_as(h, &h.tools().join("fake-indexer"), args, code, &[])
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
fn an_added_definition_takes_no_settled_name() {
    let h = package();
    h.write("d.py", format!("{D}\n\ndef f():\n    return 5\n"));
    let t = reach(&h);
    assert!(t["cannot_speak_for"].is_array(), "{t}");
    assert!(!contains(&t["cannot_speak_for"], "b.py:g"), "{t}");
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
    let fake = h.tools().join("fake-indexer");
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

#[test]
fn the_folder_lists_what_the_commit_it_becomes_lists() {
    let mut h = package();
    h.write("a.py", A_EDITED);
    let folder = reach(&h);
    let mut spoken: Vec<String> = listed(&folder);
    spoken.extend(
        folder["cannot_speak_for"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap().to_string()),
    );
    let files = [("a.py", A_EDITED), ("b.py", B), ("c.py", C), ("d.py", D)];
    h.fake("two", index_of(&files, &[]).scip());
    h.commit("two");
    let committed = diff(&h, &["HEAD~1", "HEAD"])["through_dependency"].clone();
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
