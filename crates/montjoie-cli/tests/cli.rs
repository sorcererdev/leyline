use assert_cmd::Command;
use montjoie_testkit::TestRepo;
use serde_json::Value;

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

/// `montjoie -C <repo> --store <fresh> <args>`; the returned dir holds the store.
fn run(r: &TestRepo, args: &[&str]) -> (Command, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let mut cmd = Command::cargo_bin("montjoie").unwrap();
    cmd.arg("-C")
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
         0 symlinks, 0 submodules\n"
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
            "skipped",
            "large",
            "non_utf8_paths",
            "symlinks",
            "submodules",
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
        text(&o.stderr)
            .ends_with("skipped 0 large, 0 with non-UTF-8 paths, 1 symlinks, 1 submodules\n"),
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
    Command::cargo_bin("montjoie")
        .unwrap()
        .arg("-C")
        .arg(r.path())
        .arg("defs")
        .assert()
        .success();
    assert!(r.path().join(".git/montjoie/store.db").exists());
}

#[test]
fn store_flag_moves_the_store() {
    let (r, _) = shop_repo();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    Command::cargo_bin("montjoie")
        .unwrap()
        .arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(&store)
        .arg("defs")
        .assert()
        .success();
    assert!(store.exists());
    assert!(!r.path().join(".git/montjoie").exists());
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
    assert_in_order(&raw, &["address", "partial", "normalized"]);
    assert_eq!(v.as_object().unwrap().len(), 13);
    assert_eq!(v["address"], "src/shop.py:Shop.open");
    assert!(v["normalized"].as_str().unwrap().contains("$self"));
}

#[test]
fn outside_a_repository_exits_1() {
    let dir = tempfile::tempdir().unwrap();
    let (mut cmd, _d) = (Command::cargo_bin("montjoie").unwrap(), ());
    let out = cmd.arg("-C").arg(dir.path()).arg("defs").assert().code(1);
    assert_eq!(
        text(&out.get_output().stderr),
        format!("montjoie: not a git repository: {}\n", dir.path().display())
    );
}

#[test]
fn an_empty_repository_exits_1() {
    let r = TestRepo::new();
    let (mut cmd, _d) = run(&r, &["defs"]);
    let out = cmd.assert().code(1);
    assert!(text(&out.get_output().stderr).starts_with("montjoie: the repository has no commits"));
}

#[test]
fn an_unknown_revision_exits_1() {
    let (r, _) = shop_repo();
    let (mut cmd, _d) = run(&r, &["defs", "--at", "nope"]);
    let out = cmd.assert().code(1);
    assert_eq!(
        text(&out.get_output().stderr),
        "montjoie: unknown revision: nope\n"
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
    let out = Command::cargo_bin("montjoie")
        .unwrap()
        .arg("-C")
        .arg(&wt)
        .arg("defs")
        .assert()
        .success();
    assert_eq!(text(&out.get_output().stdout), main_out);
    assert!(r.path().join(".git/montjoie/store.db").exists());
    assert!(!wt.join(".git").join("montjoie").exists());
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
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    if !init.status.success() {
        println!("skipped: this git cannot create a SHA-256 repository");
        return;
    }
    let out = Command::cargo_bin("montjoie")
        .unwrap()
        .arg("-C")
        .arg(dir.path())
        .arg("defs")
        .assert()
        .code(1);
    let err = text(&out.get_output().stderr);
    assert!(err.starts_with("montjoie: git: "), "{err}");
    assert!(!err.contains("not a git repository"), "{err}");
    assert_eq!(err.lines().count(), 1, "{err}");
}
