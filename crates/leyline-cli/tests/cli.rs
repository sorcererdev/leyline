mod common;

use assert_cmd::Command;
use serde_json::Value;
use sorcerer_leyline_platform::{paths, testing};
use sorcerer_leyline_testkit::{StandIn, TestRepo, empty_git_config};
use std::path::Path;

const SHOP: &str = r#"import os

LIMIT = 10

def top(a):
    def inner():
        pass
    return inner

class Shop:
    rate = 2

    @staticmethod
    def open(x):
        return x

    class Till:
        def ring(self):
            pass

if os.name == "nt":
    def windows_only():
        pass

def top(a, b):
    pass
"#;

fn shop_repo() -> (TestRepo, String) {
    let r = TestRepo::new();
    r.write("src/shop.py", SHOP);
    r.write("src/util.py", "def open(p):\n    return p\n");
    let id = r.commit("shop");
    (r, id)
}

/// A path where no indexer is, as in the shared runner of `tests/common`: what
/// `LEYLINE_SCIP_PYTHON` names for the runs below, so that none of them runs an
/// indexer installed on the machine.
const NO_INDEXER: &str = "/nonexistent/leyline-tests/scip-python";

/// `leyline -C <repo> --store <fresh> <args>`, with no indexer to be found: none named
/// by its variable, and `LEYLINE_HOME` a folder of the run's own that holds nothing.
/// The returned dir holds the store.
fn run(r: &TestRepo, args: &[&str]) -> (Command, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut cmd = Command::cargo_bin("leyline").unwrap();
    cmd.env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env("LEYLINE_HOME", dir.path().join("home"))
        .arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(dir.path().join("s.db"))
        .args(args);
    (cmd, dir)
}

fn stdout_of(r: &TestRepo, args: &[&str]) -> String {
    let (mut cmd, _dir) = run(r, args);
    String::from_utf8(cmd.assert().success().get_output().stdout.clone()).unwrap()
}

fn json_of(r: &TestRepo, args: &[&str]) -> Value {
    serde_json::from_str(&stdout_of(r, args)).unwrap()
}

/// Each key appears (as `"key":`) after the previous one: serde_json's `Value` sorts keys,
/// so the order is checked on the raw text.
fn assert_in_order(raw: &str, keys: &[&str]) {
    let mut at = 0;
    for key in keys {
        let found = raw[at..]
            .find(&format!("\"{key}\":"))
            .unwrap_or_else(|| panic!("key {key} missing or out of order"));
        at += found + key.len();
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

#[test]
fn defs_lists_addresses_in_order() {
    let (r, _) = shop_repo();
    let (mut cmd, _d) = run(&r, &["defs"]);
    let out = cmd.assert().success();
    let o = out.get_output();
    assert_eq!(
        text(&o.stderr),
        "indexed 2 files (2 parsed, 0 cached); skipped 0 large, 0 with non-UTF-8 paths, \
         0 symlinks, 0 submodules, 0 ignored\n"
    );
    let stdout = text(&o.stdout);
    let first: Vec<_> = stdout
        .lines()
        .map(|l| l.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(
        first,
        [
            "src/shop.py",
            "src/shop.py:LIMIT",
            "src/shop.py:top",
            "src/shop.py:Shop",
            "src/shop.py:Shop.open",
            "src/shop.py:Shop.Till",
            "src/shop.py:Shop.Till.ring",
            "src/shop.py:windows_only",
            "src/shop.py:top#2",
            "src/util.py",
            "src/util.py:open",
        ]
    );
}

#[test]
fn defs_filters_by_path() {
    let (r, _) = shop_repo();
    assert_eq!(stdout_of(&r, &["defs", "src/util.py"]).lines().count(), 2);
}

#[test]
fn defs_json_matches_the_contract() {
    let (r, id) = shop_repo();
    let raw = stdout_of(&r, &["defs", "--json"]);
    assert!(raw.ends_with("}\n"));
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(v["commit"], id.as_str());
    let d = &v["definitions"][4];
    assert_eq!(d["address"], "src/shop.py:Shop.open");
    assert_eq!(d["kind"], "function");
    assert_eq!(d["language"], "python");
    assert_eq!(d["start_line"], 13);
    assert_eq!(d["end_line"], 15);
    assert_eq!(d["shape"].as_str().unwrap().len(), 64);
    assert_eq!(d["partial"], false);
    assert_in_order(&raw, &["commit", "definitions", "skipped"]);
    assert_in_order(
        &raw,
        &[
            "address",
            "path",
            "name",
            "kind",
            "language",
            "start_line",
            "end_line",
            "start_byte",
            "end_byte",
            "shape",
            "skeleton",
            "partial",
            "tree",
            "size",
            "skipped",
            "large",
            "non_utf8_paths",
            "symlinks",
            "submodules",
            "ignored",
        ],
    );
}

#[test]
fn symlinks_and_submodules_are_counted() {
    let (r, _) = shop_repo();
    r.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000,1111111111111111111111111111111111111111,vendor/sub",
    ]);
    let blob = r.git(&["hash-object", "-w", "src/util.py"]);
    r.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("120000,{blob},src/link.py"),
    ]);
    r.commit_index("odd entries");
    let (mut cmd, _d) = run(&r, &["defs", "--json"]);
    let out = cmd.assert().success();
    let o = out.get_output();
    assert!(
        text(&o.stderr).ends_with(
            "skipped 0 large, 0 with non-UTF-8 paths, 1 symlinks, 1 submodules, 0 ignored\n"
        ),
        "{}",
        text(&o.stderr)
    );
    let v: Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["skipped"]["symlinks"], 1);
    assert_eq!(v["skipped"]["submodules"], 1);
}

#[test]
fn defs_at_an_older_revision() {
    let (r, _) = shop_repo();
    r.write(
        "src/util.py",
        "def open(p):\n    return p\n\ndef added():\n    pass\n",
    );
    r.commit("more");
    assert!(stdout_of(&r, &["defs"]).contains("src/util.py:added"));
    assert!(!stdout_of(&r, &["defs", "--at", "HEAD~1"]).contains("added"));
}

#[test]
fn output_is_byte_identical_across_runs_and_thread_counts() {
    let (r, _) = shop_repo();
    let mut outputs = Vec::new();
    for threads in ["1", "8"] {
        let (mut cmd, _d) = run(&r, &["defs", "--json"]);
        cmd.env("RAYON_NUM_THREADS", threads);
        outputs.push(cmd.assert().success().get_output().stdout.clone());
    }
    assert_eq!(outputs[0], outputs[1]);
}

#[test]
fn the_store_defaults_to_the_git_common_dir() {
    let (r, _) = shop_repo();
    let home = common::empty_home();
    Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(r.path())
        .arg("defs")
        .assert()
        .success();
    assert!(r.path().join(".git/leyline/store.db").exists());
}

#[test]
fn store_flag_moves_the_store() {
    let (r, _) = shop_repo();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    let home = common::empty_home();
    Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(&store)
        .arg("defs")
        .assert()
        .success();
    assert!(store.exists());
    assert!(!r.path().join(".git/leyline").exists());
}

#[test]
fn show_by_address() {
    let (r, _) = shop_repo();
    let out = stdout_of(&r, &["show", "src/shop.py:Shop.open"]);
    assert!(out.contains("kind      function"));
    assert!(out.contains("lines     13-15"));
    assert!(out.lines().any(|l| l.contains("$self")));
}

#[test]
fn show_by_unique_name() {
    let (r, _) = shop_repo();
    let out = stdout_of(&r, &["show", "ring"]);
    assert!(out.contains("src/shop.py:Shop.Till.ring"));
}

#[test]
fn show_by_hash_prefix() {
    let (r, _) = shop_repo();
    let v = json_of(&r, &["defs", "--json"]);
    let shape = v["definitions"][4]["shape"].as_str().unwrap();
    let out = stdout_of(&r, &["show", &shape[..10]]);
    assert!(out.contains("src/shop.py:Shop.open"));
}

#[test]
fn show_ambiguous_name_exits_2() {
    let (r, _) = shop_repo();
    let (mut cmd, _d) = run(&r, &["show", "open"]);
    let out = cmd.assert().code(2);
    let err = text(&out.get_output().stderr);
    assert!(err.contains("src/shop.py:Shop.open"));
    assert!(err.contains("src/util.py:open"));
}

#[test]
fn show_unknown_exits_2() {
    let (r, _) = shop_repo();
    let (mut cmd, _d) = run(&r, &["show", "nothing_like_this"]);
    let out = cmd.assert().code(2);
    assert!(text(&out.get_output().stderr).contains("no definition matches"));
}

#[test]
fn show_json_carries_the_normalised_text() {
    let (r, _) = shop_repo();
    let raw = stdout_of(&r, &["show", "src/shop.py:Shop.open", "--json"]);
    let v: Value = serde_json::from_str(&raw).unwrap();
    assert_in_order(&raw, &["address", "partial", "normalized", "lineage"]);
    assert_eq!(v.as_object().unwrap().len(), 25);
    assert_in_order(&raw, &["partial", "tree", "size", "normalized", "lineage"]);
    assert_in_order(
        &raw,
        &[
            "lineage",
            "meaning",
            "uses",
            "uses_outside",
            "used_by",
            "names",
            "unresolved",
            "distrusted",
            "recovered",
            "dependency_half",
        ],
    );
    // No indexer is found: the references are null, and the reason is given.
    assert_eq!(v["meaning"], Value::Null);
    assert_eq!(v["dependency_half"]["status"], "unavailable");
    assert_eq!(v["lineage"], Value::Null);
    assert_eq!(v["address"], "src/shop.py:Shop.open");
    assert!(v["normalized"].as_str().unwrap().contains("$self"));
}

#[test]
fn outside_a_repository_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    let home = common::empty_home();
    let mut cmd = Command::cargo_bin("leyline").unwrap();
    let out = cmd
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(dir.path())
        .arg("defs")
        .assert()
        .code(1);
    assert_eq!(
        text(&out.get_output().stderr),
        format!("leyline: not a git repository: {}\n", dir.path().display())
    );
}

#[test]
fn an_empty_repository_exits_1() {
    let r = TestRepo::new();
    let (mut cmd, _d) = run(&r, &["defs"]);
    let out = cmd.assert().code(1);
    assert!(text(&out.get_output().stderr).starts_with("leyline: the repository has no commits"));
}

#[test]
fn an_unknown_revision_exits_1() {
    let (r, _) = shop_repo();
    let (mut cmd, _d) = run(&r, &["defs", "--at", "nope"]);
    let out = cmd.assert().code(1);
    assert_eq!(
        text(&out.get_output().stderr),
        "leyline: unknown revision: nope\n"
    );
}

#[test]
fn works_from_a_linked_worktree() {
    let (r, _) = shop_repo();
    let main_out = stdout_of(&r, &["defs"]);
    let wt_parent = tempfile::tempdir().unwrap();
    let wt = wt_parent.path().join("wt");
    r.git(&[
        "worktree",
        "add",
        "--quiet",
        "--detach",
        wt.to_str().unwrap(),
    ]);
    let home = common::empty_home();
    let out = Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(&wt)
        .arg("defs")
        .assert()
        .success();
    assert_eq!(text(&out.get_output().stdout), main_out);
    assert!(r.path().join(".git/leyline/store.db").exists());
    assert!(!wt.join(".git").join("leyline").exists());
}

#[test]
fn non_utf8_source_gives_valid_json() {
    let r = TestRepo::new();
    r.write("latin.py", b"NAME = '\xff'\n");
    r.commit("latin");
    let v = json_of(&r, &["show", "latin.py:NAME", "--json"]);
    assert_eq!(v["address"], "latin.py:NAME");
}

#[test]
fn paths_with_spaces_and_non_ascii_resolve() {
    let r = TestRepo::new();
    r.write("my dir/caf\u{e9}.py", "def f():\n    pass\n");
    r.commit("odd");
    let (mut cmd, _d) = run(&r, &["show", "my dir/caf\u{e9}.py:f"]);
    cmd.assert().success();
}

#[test]
fn a_repository_that_cannot_be_opened_names_the_git_error() {
    let dir = tempfile::tempdir().unwrap();
    let init = std::process::Command::new("git")
        .args(["init", "--quiet", "--object-format=sha256"])
        .arg(dir.path())
        .env("GIT_CONFIG_GLOBAL", empty_git_config())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    if !init.status.success() {
        testing::not_run(
            "a_repository_that_cannot_be_opened_names_the_git_error",
            &format!(
                "this git cannot create a SHA-256 repository: {}",
                String::from_utf8_lossy(&init.stderr).trim()
            ),
        );
        return;
    }
    let home = common::empty_home();
    let out = Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(dir.path())
        .arg("defs")
        .assert()
        .code(1);
    let err = text(&out.get_output().stderr);
    assert!(err.starts_with("leyline: git: "), "{err}");
    assert!(!err.contains("not a git repository"), "{err}");
    assert_eq!(err.lines().count(), 1, "{err}");
}

/// Whether `s` holds a control character other than the line breaks between rows.
fn has_raw_control(s: &str) -> bool {
    s.chars().any(|c| c.is_control() && c != '\n')
}

/// A repository with a file whose name has an escape sequence, a newline and a forged
/// row in it, and a plain `ok.py`; each defines `f`.
fn evil_repo() -> (TestRepo, String) {
    let r = TestRepo::new();
    let name = "src/evil\u{1b}[31m\nsrc/forged.py:fake  function  000000000000\t\u{85}.py";
    r.write("body.py", "def f():\n    return '\u{1b}[2J\u{9b}'\n");
    let blob = r.git(&["hash-object", "-w", "body.py"]);
    std::fs::remove_file(r.path().join("body.py")).unwrap();
    r.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("100644,{blob},{name}"),
    ]);
    r.write("ok.py", "def f():\n    pass\n");
    r.git(&["add", "ok.py"]);
    r.commit_index("evil");
    (r, name.to_string())
}

#[test]
fn control_characters_in_paths_cannot_forge_rows_or_reach_the_terminal() {
    let (r, name) = evil_repo();
    let out = stdout_of(&r, &["defs"]);
    assert_eq!(out.lines().count(), 4, "{out:?}");
    assert!(!has_raw_control(&out), "{out:?}");
    assert!(
        out.contains(r"src/evil\u{1b}[31m\nsrc/forged.py:fake"),
        "{out:?}"
    );
    assert!(out.contains(r"\t\u{85}.py:f"), "{out:?}");
    // JSON keeps the exact path, escaped by JSON's own rules.
    let v = json_of(&r, &["defs", "--json"]);
    assert_eq!(v["definitions"][2]["path"], name.as_str());
}

#[test]
fn control_characters_cannot_reach_the_terminal_from_show_or_stderr() {
    let (r, name) = evil_repo();
    let address = format!("{name}:f");
    let out = stdout_of(&r, &["show", &address]);
    assert!(!has_raw_control(&out), "{out:?}");
    assert!(out.contains(r"\u{9b}"), "{out:?}");
    // An error message naming the target.
    let (mut cmd, _d) = run(&r, &["show", "f\u{1b}]0;title\u{7}"]);
    let err = text(&cmd.assert().code(2).get_output().stderr);
    assert!(!has_raw_control(&err), "{err:?}");
    // The candidates of an ambiguous target: one per line, each line clean.
    let (mut cmd, _d) = run(&r, &["show", "f"]);
    let err = text(&cmd.assert().code(2).get_output().stderr);
    assert!(!has_raw_control(&err), "{err:?}");
    assert_eq!(err.lines().count(), 4, "{err:?}"); // summary, header, two candidates
}

#[test]
fn show_name_lists_ordinal_siblings_too() {
    let (r, _) = shop_repo();
    let (mut cmd, _d) = run(&r, &["show", "top"]);
    let err = text(&cmd.assert().code(2).get_output().stderr);
    assert!(err.contains("top matches 2 definitions:"), "{err}");
    assert!(err.contains("\n  src/shop.py:top\n"), "{err}");
    assert!(err.ends_with("\n  src/shop.py:top#2\n"), "{err}");
    // An exact address still selects one.
    let out = stdout_of(&r, &["show", "src/shop.py:top#2"]);
    assert!(out.starts_with("address   src/shop.py:top#2\n"), "{out}");
    // So does the full name with its ordinal.
    let out = stdout_of(&r, &["show", "top#2"]);
    assert!(out.starts_with("address   src/shop.py:top#2\n"), "{out}");
}

#[test]
fn show_name_lists_a_property_and_its_setter() {
    let r = TestRepo::new();
    r.write(
        "p.py",
        "class C:\n    @property\n    def x(self):\n        return 1\n\n    @x.setter\n    def x(self, v):\n        pass\n",
    );
    r.commit("p");
    let (mut cmd, _d) = run(&r, &["show", "x"]);
    let err = text(&cmd.assert().code(2).get_output().stderr);
    assert!(err.contains("\n  p.py:C.x\n  p.py:C.x#2\n"), "{err}");
}

#[test]
fn show_hex_prefix_needs_six_characters_and_ignores_case() {
    let (r, _) = shop_repo();
    let v = json_of(&r, &["defs", "--json"]);
    let shape = v["definitions"][4]["shape"].as_str().unwrap().to_string();
    // Five characters are not a prefix: nothing matches.
    let (mut cmd, _d) = run(&r, &["show", &shape[..5]]);
    let err = text(&cmd.assert().code(2).get_output().stderr);
    assert!(err.contains("no definition matches"), "{err}");
    // Six are, in either case.
    let out = stdout_of(&r, &["show", &shape[..6]]);
    assert!(
        out.starts_with("address   src/shop.py:Shop.open\n"),
        "{out}"
    );
    let upper = shape[..12].to_ascii_uppercase();
    assert_ne!(upper, shape[..12]);
    let out = stdout_of(&r, &["show", &upper]);
    assert!(
        out.starts_with("address   src/shop.py:Shop.open\n"),
        "{out}"
    );
}

#[test]
fn show_exact_address_beats_a_name() {
    // The module `x.py` and the method `x.py` of class `x` in it: `x.py` is the
    // module's exact address and the method's full name.
    let r = TestRepo::new();
    r.write("x.py", "class x:\n    def py(self):\n        pass\n");
    r.commit("x");
    let out = stdout_of(&r, &["show", "x.py"]);
    assert!(
        out.starts_with("address   x.py\nlineage   -\nkind      module\n"),
        "{out}"
    );
    let out = stdout_of(&r, &["show", "x.py:x.py"]);
    assert!(
        out.starts_with("address   x.py:x.py\nlineage   -\nkind      function\n"),
        "{out}"
    );
}

/// `leyline -C <dir> --store <fresh> <args>`, with no indexer to be found: (exit
/// code, stdout, stderr).
fn run_in(dir: &std::path::Path, args: &[&str]) -> (i32, String, String) {
    let store = tempfile::tempdir().unwrap();
    let out = Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env("LEYLINE_HOME", store.path().join("home"))
        .arg("-C")
        .arg(dir)
        .arg("--store")
        .arg(store.path().join("s.db"))
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        text(&out.stdout),
        text(&out.stderr),
    )
}

/// The first column of each line.
fn addresses(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .map(|l| l.split_whitespace().next().unwrap())
        .collect()
}

#[test]
fn defs_path_may_have_a_leading_dot_slash_or_a_trailing_slash() {
    let (r, _) = shop_repo();
    let all = stdout_of(&r, &["defs"]);
    assert_eq!(stdout_of(&r, &["defs", "src"]), all);
    assert_eq!(stdout_of(&r, &["defs", "./src"]), all);
    assert_eq!(stdout_of(&r, &["defs", "src/"]), all);
    assert_eq!(stdout_of(&r, &["defs", "."]), all);
    assert_eq!(
        addresses(&stdout_of(&r, &["defs", "./src/util.py"])),
        ["src/util.py", "src/util.py:open"]
    );
}

#[test]
fn defs_path_is_relative_to_the_directory_it_runs_from() {
    let (r, _) = shop_repo();
    let src = r.path().join("src");
    let (code, out, _) = run_in(&src, &["defs", "util.py"]);
    assert_eq!(code, 0);
    assert_eq!(addresses(&out), ["src/util.py", "src/util.py:open"]);
    let (code, out, _) = run_in(&src, &["defs", "."]);
    assert_eq!(code, 0);
    assert_eq!(out, stdout_of(&r, &["defs"]));
    let (code, out, _) = run_in(&src, &["defs", "../src/shop.py"]);
    assert_eq!(code, 0);
    assert_eq!(addresses(&out)[0], "src/shop.py");
    // Without PATH, everything, from anywhere.
    let (_, out, _) = run_in(&src, &["defs"]);
    assert_eq!(out, stdout_of(&r, &["defs"]));
    // An absolute PATH inside the working tree.
    let abs = src.join("util.py");
    let (code, out, _) = run_in(&src, &["defs", abs.to_str().unwrap()]);
    assert_eq!(code, 0);
    assert_eq!(addresses(&out), ["src/util.py", "src/util.py:open"]);
}

#[test]
fn defs_path_is_a_whole_component() {
    let (r, _) = shop_repo();
    r.write("src/shopping.py", "def buy():\n    pass\n");
    r.commit("more");
    let (code, out, err) = run_in(r.path(), &["defs", "src/shop"]);
    assert_eq!((code, out.as_str()), (0, ""));
    assert!(
        err.ends_with("leyline: no indexed file matches src/shop\n"),
        "{err}"
    );
}

#[test]
fn defs_path_matching_nothing_says_so_on_stderr() {
    let (r, id) = shop_repo();
    for json in [false, true] {
        let mut args = vec!["defs", "nothing-here"];
        if json {
            args.push("--json");
        }
        let (code, out, err) = run_in(r.path(), &args);
        assert_eq!(code, 0, "{args:?}");
        let last = err.lines().last().unwrap();
        assert_eq!(last, "leyline: no indexed file matches nothing-here");
        assert_eq!(err.lines().count(), 2, "{err}"); // the summary, then this
        if json {
            // A JSON consumer always gets a document from a successful run.
            let v: Value = serde_json::from_str(&out).expect("defs --json is JSON");
            assert_eq!(v["commit"], id.as_str());
            assert_eq!(v["definitions"], Value::Array(Vec::new()));
            assert_eq!(v["skipped"]["large"], 0);
            assert_in_order(&out, &["commit", "definitions", "skipped"]);
        } else {
            assert_eq!(out, "");
        }
    }
}

#[test]
fn defs_path_outside_the_repository_is_an_error() {
    let (r, _) = shop_repo();
    let (code, out, err) = run_in(r.path(), &["defs", "../elsewhere"]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert_eq!(
        err.lines().last().unwrap(),
        "leyline: path is outside the repository: ../elsewhere"
    );
    let (code, _, err) = run_in(&r.path().join("src"), &["defs", "../../x.py"]);
    assert_eq!(code, 1);
    assert!(
        err.ends_with("outside the repository: ../../x.py\n"),
        "{err}"
    );
    let elsewhere = tempfile::tempdir().unwrap();
    let abs = elsewhere.path().to_str().unwrap();
    let (code, _, err) = run_in(r.path(), &["defs", abs]);
    assert_eq!(code, 1);
    assert!(
        err.ends_with(&format!("outside the repository: {abs}\n")),
        "{err}"
    );
}

#[test]
fn defs_path_in_a_bare_repository_is_relative_to_the_root() {
    let (r, _) = shop_repo();
    let holder = tempfile::tempdir().unwrap();
    let bare = holder.path().join("bare.git");
    r.git(&["clone", "--quiet", "--bare", ".", bare.to_str().unwrap()]);
    let (code, out, _) = run_in(&bare, &["defs", "src/util.py"]);
    assert_eq!(code, 0);
    assert_eq!(addresses(&out), ["src/util.py", "src/util.py:open"]);
}

#[test]
fn a_stdout_that_cannot_be_written_is_an_error() {
    let (r, _) = shop_repo();
    let dir = tempfile::tempdir().unwrap();
    // Every write to it fails, and not with a broken pipe (see `unwritable_stdout`).
    let Some(stdout) = testing::unwritable_stdout() else {
        testing::cannot_here(
            "a_stdout_that_cannot_be_written_is_an_error",
            "the system offers no output that cannot be written",
        );
        return;
    };
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_leyline"))
        .env("LEYLINE_HOME", dir.path().join("home"))
        .arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(dir.path().join("s.db"))
        .arg("defs")
        .stdout(stdout)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = text(&out.stderr);
    assert!(
        err.lines()
            .last()
            .unwrap()
            .starts_with("leyline: cannot write output: "),
        "{err}"
    );
}

#[test]
fn a_closed_pipe_on_stdout_is_a_quiet_exit() {
    // Enough definitions that the output cannot fit in a pipe's buffer.
    let r = TestRepo::new();
    let body: String = (0..4000)
        .map(|i| format!("def function_number_{i}():\n    pass\n"))
        .collect();
    r.write("many.py", body);
    r.commit("many");
    let dir = tempfile::tempdir().unwrap();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_leyline"))
        .env("LEYLINE_HOME", dir.path().join("home"))
        .arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(dir.path().join("s.db"))
        .arg("defs")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let err = text(&out.stderr);
    assert_eq!(err.lines().count(), 1, "{err}");
    assert!(err.starts_with("indexed 1 files"), "{err}");
}

#[test]
fn a_linked_worktree_at_an_older_commit_lists_that_commit() {
    let (r, _) = shop_repo();
    r.write(
        "src/util.py",
        "def open(p):\n    return p\n\ndef added():\n    pass\n",
    );
    r.commit("more");
    let wt_parent = tempfile::tempdir().unwrap();
    let wt = wt_parent.path().join("wt");
    r.git(&[
        "worktree",
        "add",
        "--quiet",
        "--detach",
        wt.to_str().unwrap(),
        "HEAD~1",
    ]);
    let (code, older, _) = run_in(&wt, &["defs"]);
    assert_eq!(code, 0);
    assert!(!older.contains("added"), "{older}");
    assert_eq!(older, stdout_of(&r, &["defs", "--at", "HEAD~1"]));
    let (_, newer, _) = run_in(r.path(), &["defs"]);
    assert!(newer.contains("src/util.py:added"), "{newer}");
}

#[test]
fn the_ignore_file_at_the_root_is_read() {
    let (r, _) = shop_repo();
    r.write(".leyline/ignore", "src/util.py\n");
    let (mut cmd, _d) = run(&r, &["defs"]);
    let out = cmd.assert().success();
    let o = out.get_output();
    let stdout = text(&o.stdout);
    let addrs = addresses(&stdout);
    assert!(
        addrs.iter().all(|a| !a.starts_with("src/util.py")),
        "{addrs:?}"
    );
    assert!(addrs.contains(&"src/shop.py"), "{addrs:?}");
    assert!(
        text(&o.stderr).ends_with(", 1 ignored\n"),
        "{}",
        text(&o.stderr)
    );
}

#[test]
fn ignore_file_flag_overrides_it() {
    let (r, _) = shop_repo();
    r.write(".leyline/ignore", "src/util.py\n");
    let elsewhere = tempfile::tempdir().unwrap();
    let flag_file = elsewhere.path().join("ignore");
    std::fs::write(&flag_file, "src/shop.py\n").unwrap();
    let (mut cmd, _d) = run(&r, &["--ignore-file", flag_file.to_str().unwrap(), "defs"]);
    let out = cmd.assert().success();
    let o = out.get_output();
    assert_eq!(
        addresses(&text(&o.stdout)),
        ["src/util.py", "src/util.py:open"]
    );
    assert!(
        text(&o.stderr).ends_with(", 1 ignored\n"),
        "{}",
        text(&o.stderr)
    );
}

#[test]
fn a_missing_ignore_file_flag_is_an_error() {
    let (r, _) = shop_repo();
    let (mut cmd, _d) = run(&r, &["--ignore-file", "nope", "defs"]);
    let out = cmd.current_dir(r.path()).assert().code(1);
    let o = out.get_output();
    assert_eq!(text(&o.stdout), "");
    let err = text(&o.stderr);
    assert!(
        err.starts_with("leyline: cannot read the ignore file nope: "),
        "{err}"
    );
    assert_eq!(err.lines().count(), 1, "{err}");
}

/// A command line that holds two faults is refused for the one `run` checks first, with
/// the whole of stderr and the status of that one. The order: `--deps` asked of `WORKTREE`
/// (the arguments), then no repository, then the ignore file, then the revision. Each
/// second fault, alone, is refused too, which shows that two were present.
#[test]
fn the_first_of_two_faults_is_reported() {
    let outside = tempfile::tempdir().unwrap();
    let not_a_repository = format!(
        "leyline: not a git repository: {}\n",
        outside.path().display()
    );
    // The arguments before the repository.
    let both = ["show", "x", "--at", "WORKTREE", "--deps"];
    let (code, out, err) = run_in(outside.path(), &both);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (1, "", "leyline: --deps cannot be asked of WORKTREE\n")
    );
    let (code, out, err) = run_in(outside.path(), &["show", "x", "--at", "WORKTREE"]);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (1, "", not_a_repository.as_str())
    );
    // The repository before the ignore file.
    let (code, out, err) = run_in(outside.path(), &["--ignore-file", "nope", "defs"]);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (1, "", not_a_repository.as_str())
    );
    let (r, _) = shop_repo();
    let (code, out, err) = run_in(r.path(), &["--ignore-file", "nope", "defs"]);
    assert_eq!((code, out.as_str()), (1, ""));
    let missing = "leyline: cannot read the ignore file nope: ";
    assert!(err.starts_with(missing), "{err}");
    assert_eq!(err.lines().count(), 1, "{err}");
    // The ignore file before the revision.
    let (code, out, err) = run_in(r.path(), &["--ignore-file", "nope", "defs", "--at", "nope"]);
    assert_eq!((code, out.as_str()), (1, ""));
    assert!(err.starts_with(missing), "{err}");
    assert_eq!(err.lines().count(), 1, "{err}");
    let (code, out, err) = run_in(r.path(), &["defs", "--at", "nope"]);
    assert_eq!(
        (code, out.as_str(), err.as_str()),
        (1, "", "leyline: unknown revision: nope\n")
    );
}

/// Runs `defs` expecting the one-line failure about the ignore file, and returns the
/// reason: the text after `cannot read the ignore file PATH: `.
fn ignore_refusal(r: &TestRepo, args: &[&str], path: &std::path::Path) -> String {
    let (mut cmd, _d) = run(r, args);
    let out = cmd.assert().code(1);
    let o = out.get_output();
    assert_eq!(text(&o.stdout), "");
    let err = text(&o.stderr);
    assert_eq!(err.lines().count(), 1, "{err}");
    let prefix = format!("leyline: cannot read the ignore file {}: ", path.display());
    err.strip_prefix(&prefix)
        .unwrap_or_else(|| panic!("{err}"))
        .trim_end()
        .to_string()
}

/// The ignore file of the working tree, as the binary names it: under the canonical
/// root.
fn default_ignore(r: &TestRepo) -> std::path::PathBuf {
    paths::canonical(r.path())
        .unwrap()
        .join(".leyline")
        .join("ignore")
}

/// A repository can commit `.leyline/ignore` as a symbolic link to anything on the
/// machine (`/dev/zero`, say): it is never followed, whatever it points to.
#[test]
fn a_symlinked_ignore_file_is_refused() {
    let (r, _) = shop_repo();
    r.write(".leyline/patterns", "src/util.py\n");
    let link = r.path().join(".leyline").join("ignore");
    if let Err(e) = testing::link_to(Path::new("patterns"), &link) {
        testing::not_run(
            "a_symlinked_ignore_file_is_refused",
            &format!("a symbolic link cannot be made: {e}"),
        );
        return;
    }
    assert_eq!(
        ignore_refusal(&r, &["defs"], &default_ignore(&r)),
        "it is a symbolic link, which is not followed"
    );
    // One that points nowhere is refused all the same, not taken for no file.
    std::fs::remove_file(&link).unwrap();
    testing::link_to(Path::new("nowhere"), &link).unwrap();
    assert_eq!(
        ignore_refusal(&r, &["defs"], &default_ignore(&r)),
        "it is a symbolic link, which is not followed"
    );
    // The file the user names may be a link; it is read.
    std::fs::remove_file(&link).unwrap();
    testing::link_to(Path::new("patterns"), &link).unwrap();
    let (mut cmd, _d) = run(&r, &["--ignore-file", link.to_str().unwrap(), "defs"]);
    let out = cmd.assert().success();
    assert!(
        text(&out.get_output().stderr).ends_with(", 1 ignored\n"),
        "{}",
        text(&out.get_output().stderr)
    );
}

#[test]
fn an_ignore_file_that_is_not_a_regular_file_is_refused() {
    let (r, _) = shop_repo();
    std::fs::create_dir_all(r.path().join(".leyline/ignore")).unwrap();
    assert_eq!(
        ignore_refusal(&r, &["defs"], &default_ignore(&r)),
        "it is not a regular file"
    );
}

#[test]
fn an_oversized_ignore_file_is_refused() {
    let (r, _) = shop_repo();
    // One byte over the limit, all of it a comment.
    let mut big = vec![b'#'; 1_048_576];
    big.push(b'\n');
    r.write(".leyline/ignore", &big);
    let reason = "it is larger than 1048576 bytes";
    assert_eq!(ignore_refusal(&r, &["defs"], &default_ignore(&r)), reason);
    // The same limit for the file the user names.
    let elsewhere = tempfile::tempdir().unwrap();
    let flag_file = elsewhere.path().join("ignore");
    std::fs::write(&flag_file, &big).unwrap();
    let flag = flag_file.to_str().unwrap();
    assert_eq!(
        ignore_refusal(&r, &["--ignore-file", flag, "defs"], &flag_file),
        reason
    );
    // Exactly the limit is read.
    big.truncate(1_048_575);
    big.push(b'\n');
    r.write(".leyline/ignore", &big);
    let (mut cmd, _d) = run(&r, &["defs"]);
    cmd.assert().success();
}

#[test]
fn file_budget_failure_message() {
    let (r, _) = shop_repo();
    let (mut cmd, _d) = run(&r, &["--file-budget", "0.000000001", "defs"]);
    let out = cmd.assert().code(1);
    let o = out.get_output();
    assert_eq!(text(&o.stdout), "");
    assert_eq!(
        text(&o.stderr),
        "leyline: src/shop.py took longer than 0.000000001 s to analyse; \
         add it to .leyline/ignore, or raise --file-budget\n"
    );
}

#[test]
fn defs_json_ends_with_tree_and_size() {
    let (r, _) = shop_repo();
    let raw = stdout_of(&r, &["defs", "--json"]);
    let v: Value = serde_json::from_str(&raw).unwrap();
    let d = &v["definitions"][4];
    assert_in_order(
        &raw,
        &["shape", "skeleton", "partial", "tree", "size", "skipped"],
    );
    assert_eq!(d["tree"].as_str().unwrap().len(), 64);
    assert!(d["size"].as_u64().unwrap() > 0);
}

#[test]
fn the_readme_defs_example_is_real_output() {
    let (r, _) = shop_repo();
    let (mut cmd, _d) = run(&r, &["defs", "src/shop.py"]);
    let out = cmd.assert().success().get_output().clone();
    let block = format!(
        "$ leyline defs src/shop.py\n{}{}```",
        text(&out.stderr),
        text(&out.stdout)
    );
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    assert!(
        readme.contains(&block),
        "README is stale; real output:\n{block}"
    );
}

#[test]
fn the_readme_show_example_is_real_output() {
    let (r, _) = shop_repo();
    // As a user sees it with no indexer installed, not as the other tests run it.
    let dir = tempfile::tempdir().unwrap();
    let out = common::run_not_installed(
        &dir.path().join("s.db"),
        &r,
        &["show", "src/shop.py:Shop.open"],
        0,
        &[],
    );
    let block = format!(
        "$ leyline show src/shop.py:Shop.open\n{}{}```",
        out.stderr, out.stdout
    );
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    assert!(
        readme.contains(&block),
        "README is stale; real output:\n{block}"
    );
}

/// One run of `setup`'s places: the user's folder, the stand-in installer and its log,
/// and a directory outside any repository to run from.
struct SetupPlaces {
    _dir: tempfile::TempDir,
    home: std::path::PathBuf,
    tools: std::path::PathBuf,
    installer: std::path::PathBuf,
    outside: std::path::PathBuf,
}

impl SetupPlaces {
    fn new() -> SetupPlaces {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home");
        let tools = dir.path().join("tools");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(&tools).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        let installer = common::stand_in_installer(&tools, "0.6.8", &tools);
        SetupPlaces {
            _dir: dir,
            home,
            tools,
            installer,
            outside,
        }
    }

    fn setup(&self, code: i32, env: &[(&str, std::ffi::OsString)], remove: &[&str]) -> common::Out {
        common::run_setup(
            &self.home,
            &self.installer,
            &self.outside,
            code,
            env,
            remove,
        )
    }

    fn folder(&self) -> std::path::PathBuf {
        common::setup_copy(&self.home).0
    }

    /// What `setup` prints on its first run.
    fn installed(&self) -> String {
        let folder = self.folder();
        format!(
            "installing scip-python 0.6.8 into {folder}\n\
             running npm ci --ignore-scripts --no-audit --no-fund ({installer}) in a new folder \
             beside it: npm fetches what its files list, from where its own configuration says\n\
             checking scip-python 0.6.8 on a one-file tree\n\
             scip-python 0.6.8: installed in {folder}\n",
            folder = folder.display(),
            installer = self.installer.display(),
        )
    }
}

#[test]
fn setup_runs_outside_a_repository() {
    let p = SetupPlaces::new();
    let out = p.setup(0, &[], &[]);
    assert_eq!(out.stderr, "");
    let program = common::program_at(&common::setup_copy(&p.home).1);
    assert!(program.as_ref().is_some_and(|p| p.is_file()), "{program:?}");
    // Run from inside a repository, it is the same: the repository is not looked at.
    let (r, _) = shop_repo();
    let again = common::run_setup(&p.home, &p.installer, r.path(), 0, &[], &[]);
    assert_eq!(again.stderr, "");
    assert!(
        again.stdout.ends_with(&format!(
            "scip-python 0.6.8: already installed in {}\n",
            p.folder().display()
        )),
        "{}",
        again.stdout
    );
    assert!(!r.path().join(".git").join("leyline").exists());
}

#[test]
fn setup_installs_and_says_where() {
    let p = SetupPlaces::new();
    let out = p.setup(0, &[], &[]);
    assert_eq!(out.stdout, p.installed());
    assert_eq!(out.stderr, "");
    assert_eq!(common::installs(&p.tools), 1);
    let (folder, place) = common::setup_copy(&p.home);
    let program = common::program_at(&place);
    assert!(
        program.as_ref().is_some_and(|p| p.is_file()),
        "{}",
        place.display()
    );
    // Only the copy is left: nothing beside it but the lock.
    let parent = folder.parent().unwrap();
    let mut names: Vec<String> = std::fs::read_dir(parent)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, [".scip-python-0.6.8.lock", "scip-python-0.6.8"]);
}

#[test]
fn setup_twice_says_already_installed() {
    let p = SetupPlaces::new();
    p.setup(0, &[], &[]);
    let out = p.setup(0, &[], &[]);
    let folder = p.folder();
    assert_eq!(
        out.stdout,
        format!(
            "scip-python 0.6.8: already installed in {f}\n",
            f = folder.display()
        )
    );
    assert_eq!(out.stderr, "");
    assert_eq!(common::installs(&p.tools), 1);
}

#[test]
fn setup_without_node_says_what_to_install() {
    let p = SetupPlaces::new();
    let out = p.setup(1, &[], &["LEYLINE_NODE"]);
    assert_eq!(out.stdout, "");
    assert_eq!(
        out.stderr,
        "leyline: scip-python could not be installed: node was not found.\n\
         Install node or set LEYLINE_NODE.\n"
    );
    assert_eq!(common::installs(&p.tools), 0);
    assert!(
        !p.home.exists() || std::fs::read_dir(&p.home).unwrap().next().is_none(),
        "something was left in the home"
    );
    // The installer, likewise.
    let out = p.setup(1, &[], &["LEYLINE_NPM"]);
    assert_eq!(
        out.stderr,
        "leyline: scip-python could not be installed: npm was not found.\n\
         Install npm or set LEYLINE_NPM.\n"
    );
    assert!(!p.home.exists() || std::fs::read_dir(&p.home).unwrap().next().is_none());
}

#[test]
fn setup_with_a_variable_that_names_nothing_runnable_says_so() {
    let p = SetupPlaces::new();
    let out = p.setup(
        1,
        &[(
            "LEYLINE_NODE",
            std::ffi::OsString::from("/nonexistent/node"),
        )],
        &[],
    );
    assert_eq!(out.stdout, "");
    assert_eq!(
        out.stderr,
        "leyline: scip-python could not be installed: LEYLINE_NODE names a file that \
         cannot be run.\n\
         Correct or unset LEYLINE_NODE.\n"
    );
    assert_eq!(common::installs(&p.tools), 0);
    // The installer, likewise.
    let out = p.setup(
        1,
        &[("LEYLINE_NPM", std::ffi::OsString::from("/nonexistent/npm"))],
        &[],
    );
    assert_eq!(out.stdout, "");
    assert_eq!(
        out.stderr,
        "leyline: scip-python could not be installed: LEYLINE_NPM names a file that \
         cannot be run.\n\
         Correct or unset LEYLINE_NPM.\n"
    );
    assert_eq!(common::installs(&p.tools), 0);
    assert!(!p.home.exists() || std::fs::read_dir(&p.home).unwrap().next().is_none());
}

#[test]
fn setup_with_a_failing_installer_says_why() {
    let p = SetupPlaces::new();
    let failing = StandIn::new(&p.tools, "failing")
        .stderr("npm ERR! the registry cannot be reached\n")
        .exit(1)
        .write();
    let out = p.setup(1, &[("LEYLINE_NPM", failing.into_os_string())], &[]);
    assert!(
        out.stdout.starts_with("installing scip-python 0.6.8 into "),
        "{}",
        out.stdout
    );
    assert_eq!(
        out.stderr,
        "leyline: scip-python could not be installed: npm ERR! the registry cannot be reached.\n"
    );
    assert!(!common::setup_copy(&p.home).0.exists());
}

#[test]
fn setup_with_no_home_says_so() {
    let p = SetupPlaces::new();
    // Neither the user's home nor any variable a cache folder is read from.
    let mut remove = vec!["LEYLINE_HOME"];
    remove.extend(testing::user_cache_vars());
    remove.extend(
        testing::user_home_vars(Path::new(""))
            .iter()
            .map(|(name, _)| *name),
    );
    let out = p.setup(1, &[], &remove);
    assert_eq!(out.stdout, "");
    assert_eq!(
        out.stderr,
        "leyline: cannot tell where to install, as HOME is unset or not absolute; \
         set LEYLINE_HOME to a folder.\n"
    );
    assert_eq!(common::installs(&p.tools), 0);
}

/// A repository of two files, `a.py` and `b.py`, each with one function.
fn two_file_repo() -> TestRepo {
    let r = TestRepo::new();
    r.write("a.py", "def fa():\n    pass\n");
    r.write("b.py", "def fb():\n    pass\n");
    r.commit("two files");
    r
}

#[test]
fn the_old_ignore_file_is_not_read() {
    let r = two_file_repo();
    r.write(".montjoie/ignore", "b.py\n"); // the old name, which must not be read
    let listed = stdout_of(&r, &["defs"]);
    assert!(
        addresses(&listed).contains(&"b.py:fb"),
        "the old ignore file was read: {listed}"
    );

    let r = two_file_repo();
    r.write(".leyline/ignore", "b.py\n");
    let listed = stdout_of(&r, &["defs"]);
    assert!(
        addresses(&listed).iter().all(|a| !a.starts_with("b.py")),
        "the ignore file was not read: {listed}"
    );
    assert!(addresses(&listed).contains(&"a.py:fa"), "{listed}");
}

#[test]
fn nothing_is_kept_under_the_old_name() {
    let r = two_file_repo();
    let home = common::empty_home();
    // A file where the old store was kept: it is neither read as a store nor touched.
    let planted = r.path().join(".git/montjoie/store.db");
    std::fs::create_dir_all(planted.parent().unwrap()).unwrap();
    std::fs::write(&planted, b"junk, not a store").unwrap();
    Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(r.path())
        .arg("index")
        .assert()
        .success();
    assert!(r.path().join(".git/leyline/store.db").exists());
    assert_eq!(std::fs::read(&planted).unwrap(), b"junk, not a store");

    let fresh = two_file_repo();
    Command::cargo_bin("leyline")
        .unwrap()
        .env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env("LEYLINE_HOME", home.path())
        .arg("-C")
        .arg(fresh.path())
        .arg("index")
        .assert()
        .success();
    assert!(fresh.path().join(".git/leyline/store.db").exists());
    assert!(!fresh.path().join(".git/montjoie").exists());
}

/// The folder `doctor --json` gives for `setup`'s copy of Python's indexer, with the
/// given variables set (and the other of the two removed).
fn doctor_setup_folder(r: &TestRepo, old: Option<&Path>, new: Option<&Path>) -> String {
    // As the other runners: no indexer or node to be found, and a home and cache folder
    // of the run's own, so that the machine's are never looked in.
    let fake_home = tempfile::tempdir().unwrap();
    let empty_path = tempfile::tempdir().unwrap();
    let mut cmd = Command::cargo_bin("leyline").unwrap();
    cmd.env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env_remove("LEYLINE_NODE")
        .env_remove("LEYLINE_NPM")
        .env("PATH", empty_path.path())
        .envs(testing::user_home_vars(fake_home.path()))
        .env_remove("XDG_CACHE_HOME")
        .env_remove("MONTJOIE_HOME")
        .env_remove("LEYLINE_HOME");
    if let Some(old) = old {
        cmd.env("MONTJOIE_HOME", old);
    }
    if let Some(new) = new {
        cmd.env("LEYLINE_HOME", new);
    }
    let out = cmd
        .arg("-C")
        .arg(r.path())
        .args(["doctor", "--json"])
        .assert()
        .success();
    let v: Value = serde_json::from_slice(&out.get_output().stdout).unwrap();
    v["languages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["language"] == "python")
        .unwrap()["setup"]["folder"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn the_old_variable_is_not_read() {
    let r = two_file_repo();
    let old = tempfile::tempdir().unwrap();
    let new = tempfile::tempdir().unwrap();
    let folder = doctor_setup_folder(&r, Some(old.path()), Some(new.path()));
    assert!(
        folder.starts_with(new.path().to_str().unwrap()),
        "{folder} is not under {}",
        new.path().display()
    );
    let folder = doctor_setup_folder(&r, Some(old.path()), None);
    assert!(
        !folder.starts_with(old.path().to_str().unwrap()),
        "the old variable was read: {folder}"
    );
}
