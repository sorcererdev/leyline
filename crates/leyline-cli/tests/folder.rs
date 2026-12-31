//! `WORKTREE`: the working folder asked about as a commit that is never stored.

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use assert_cmd::Command;
use serde_json::Value;
use sorcerer_leyline_history::{Folder, Options, Repo};
use sorcerer_leyline_platform::testing;
use sorcerer_leyline_store::SqliteStore;
use sorcerer_leyline_testkit::{TestRepo, helper_program};

const RENAME_ME: &str = "def rename_me(items):\n    total = 0\n    for item in items:\n        total += item * 2\n    return total + len(items)\n";
const RENAME_ME_EDITED: &str = "def rename_me(items):\n    total = 0\n    for item in items:\n        total += item * 3\n    return total + len(items)\n";
const MOVE_ME: &str = "def move_me(text):\n    parts = text.split(',')\n    cleaned = [p.strip() for p in parts]\n    return '|'.join(cleaned)\n";
const EDIT_ME: &str = "def edit_me(a, b):\n    return a + b\n";
const EDIT_ME_2: &str = "def edit_me(a, b):\n    total = a + b\n    return total * 3\n";
const KEEP: &str = "def keep():\n    return 'kept'\n";
const COPYABLE: &str = "def copyable(rows):\n    out = {}\n    for key, val in rows:\n        out.setdefault(key, []).append(val)\n    return {k: sorted(v) for k, v in out.items()}\n";
const FRESH: &str = "def fresh(name):\n    return 'hello ' + name.upper()\n";
const BRAND_NEW: &str = "def brand_new(path):\n    with open(path) as handle:\n        lines = handle.read().splitlines()\n    return [line.strip() for line in lines if line]\n";

const MOVED_AWAY: &str = "Moved or renamed, content identical";
const FIRST_LINE: &str = "Changes through a dependency are not looked for in the working folder.";
const REFUSED: &str =
    "leyline: WORKTREE can be read with --at, or as the second revision of changed and diff\n";

/// The directory the child sees as its home, with no git configuration in it, so that
/// the machine's global excludes file is never read.
fn home() -> PathBuf {
    let home = std::env::temp_dir().join(format!("leyline-cli-folder-home-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    home
}

struct Out {
    stdout: String,
    stderr: String,
}

/// A repository of two commits, and the store every run on it shares.
struct World {
    r: TestRepo,
    dir: tempfile::TempDir,
}

fn world() -> World {
    let r = TestRepo::new();
    r.write("a.py", format!("{RENAME_ME}\n\n{EDIT_ME}\n\n{KEEP}"));
    r.write("b.py", MOVE_ME);
    r.write("c.py", COPYABLE);
    r.commit("one");
    r.write("e.py", FRESH);
    r.commit("two");
    World {
        r,
        dir: tempfile::tempdir().unwrap(),
    }
}

impl World {
    fn store(&self) -> PathBuf {
        self.dir.path().join("s.db")
    }

    fn command(&self, store: &Path, env: &[(&str, OsString)]) -> Command {
        self.command_in(self.r.path(), store, env)
    }

    fn command_in(&self, dir: &Path, store: &Path, env: &[(&str, OsString)]) -> Command {
        let mut cmd = Command::cargo_bin("leyline").unwrap();
        let home = home();
        cmd.env("LEYLINE_SCIP_PYTHON", common::NO_INDEXER)
            .env("LEYLINE_HOME", self.dir.path().join("home"))
            .envs(testing::user_home_vars(&home))
            .env("XDG_CONFIG_HOME", home.join("xdg"))
            .env("GIT_CONFIG_GLOBAL", common::empty_git_config())
            .env("GIT_CONFIG_SYSTEM", common::empty_git_config())
            .env("GIT_CONFIG_NOSYSTEM", "1");
        for (name, value) in env {
            cmd.env(name, value);
        }
        cmd.arg("-C").arg(dir).arg("--store").arg(store);
        cmd
    }

    fn run_with(&self, args: &[&str], code: i32, env: &[(&str, OsString)]) -> Out {
        let mut cmd = self.command(&self.store(), env);
        let out = cmd.args(args).assert().code(code).get_output().clone();
        Out {
            stdout: String::from_utf8(out.stdout).unwrap(),
            stderr: String::from_utf8(out.stderr).unwrap(),
        }
    }

    fn run(&self, args: &[&str]) -> Out {
        self.run_with(args, 0, &[])
    }

    fn fails(&self, args: &[&str], code: i32) -> Out {
        self.run_with(args, code, &[])
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut args = args.to_vec();
        args.push("--json");
        serde_json::from_str(&self.run(&args).stdout).unwrap()
    }

    fn head(&self) -> String {
        self.r.git(&["rev-parse", "HEAD"])
    }

    /// The folder's id, and whether the store file has a row for it.
    fn folder_has_a_row(&self) -> bool {
        let repo = Repo::discover(self.r.path()).unwrap();
        let head = repo.resolve("HEAD").unwrap();
        let id = Folder::read(
            &repo,
            sorcerer_leyline_lang::adapters::testing::grammars(),
            &head,
            &Options::default(),
        )
        .unwrap()
        .id;
        let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
            .iter()
            .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
            .collect();
        let store = SqliteStore::open(&self.store(), &languages).unwrap();
        use sorcerer_leyline_store::LineageStore;
        store.has_commit(&id.0).unwrap()
    }

    /// `rename_me` renamed, `move_me` moved to `d.py`, a new file, `edit_me` edited.
    fn edit_the_folder(&self) {
        self.r.write(
            "a.py",
            format!(
                "{}\n\n{EDIT_ME_2}\n\n{KEEP}",
                RENAME_ME.replace("rename_me", "renamed")
            ),
        );
        self.r.remove("b.py");
        self.r.write("d.py", MOVE_ME);
        self.r.write("f.py", BRAND_NEW);
    }
}

/// `value` with the folder's keys taken out and `WORKTREE` put back to `head`.
fn as_head(value: &Value, head: &str) -> Value {
    match value {
        Value::String(s) if s == "WORKTREE" => Value::String(head.to_string()),
        Value::Array(a) => Value::Array(a.iter().map(|v| as_head(v, head)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .filter(|(k, _)| !["base", "held", "broken"].contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), as_head(v, head)))
                .collect(),
        ),
        v => v.clone(),
    }
}

fn items(answer: &Value) -> &Vec<Value> {
    answer["answer"].as_array().unwrap()
}

/// The commands that ask no dependency question, each with its arguments.
fn commands() -> Vec<Vec<&'static str>> {
    vec![
        vec!["defs"],
        vec!["dupes"],
        vec!["show", "a.py:edit_me"],
        vec!["lineage", "a.py:edit_me"],
        vec!["changes", "a.py:edit_me"],
        vec!["origin", "a.py:edit_me"],
        vec!["copies", "c.py:copyable"],
    ]
}

#[test]
fn a_clean_folder_answers_as_head() {
    let w = world();
    w.run(&["index"]);
    let head = w.head();
    for command in commands() {
        let at = |rev: &str| {
            let mut args = command.clone();
            args.extend(["--at", rev]);
            w.json(&args)
        };
        // `show` says its dependency part is not asked at the folder, by design.
        let without_half = |mut v: Value| {
            if command[0] == "show" {
                v.as_object_mut().unwrap().remove("dependency_half");
            }
            v
        };
        let at_folder = at("WORKTREE");
        assert_eq!(
            without_half(as_head(&at_folder, &head)),
            without_half(at("HEAD")),
            "{command:?} at the folder"
        );
        assert_eq!(
            at_folder["base"],
            Value::String(head.clone()),
            "{command:?}"
        );
        assert_eq!(at_folder["held"], serde_json::json!([]));
        assert_eq!(at_folder["broken"], serde_json::json!([]));
    }
    let changed = w.json(&["changed"]);
    assert!(items(&changed).is_empty());
    assert_eq!(changed["complete"], Value::Bool(true));
}

#[test]
fn changed_with_no_revision_is_head_against_the_folder() {
    let w = world();
    w.r.write(
        "a.py",
        format!(
            "{}\n\n{EDIT_ME}\n\n{KEEP}",
            RENAME_ME.replace("rename_me", "renamed")
        ),
    );
    let bare = w.json(&["changed"]);
    assert_eq!(bare, w.json(&["changed", "HEAD", "WORKTREE"]));
    let found = items(&bare);
    assert_eq!(found.len(), 1, "{bare}");
    assert_eq!(found[0]["change"], "moved");
    assert_eq!(found[0]["address"], "a.py:renamed");
    assert_eq!(found[0]["from"], "a.py:rename_me");
    assert_eq!(bare["target"], "HEAD..WORKTREE");
    assert_eq!(bare["at"], "WORKTREE");
    assert_eq!(bare["base"], Value::String(w.head()));
    // One revision alone is an error that names the one missing.
    let one = w.fails(&["changed", "HEAD"], 2);
    assert!(one.stderr.contains("<B>"), "{}", one.stderr);
}

#[test]
fn the_folder_answers_as_the_commit_it_becomes() {
    let w = world();
    w.edit_the_folder();
    let changed = w.json(&["changed", "HEAD", "WORKTREE"]);
    let defs = w.json(&["defs", "--at", "WORKTREE"]);
    let kinds: Vec<&str> = items(&changed)
        .iter()
        .map(|i| i["change"].as_str().unwrap())
        .collect();
    for kind in ["moved", "added", "body_changed"] {
        assert!(kinds.contains(&kind), "{kind} in {kinds:?}");
    }
    w.r.commit("three");
    let committed = w.json(&["changed", "HEAD~1", "HEAD"]);
    assert_eq!(items(&changed), items(&committed));
    assert_eq!(
        defs["definitions"],
        w.json(&["defs"])["definitions"],
        "the definitions"
    );
}

#[test]
fn lineage_ends_with_the_step_not_committed() {
    let w = world();
    w.run(&["index"]);
    w.r.write(
        "a.py",
        format!(
            "{}\n\n{EDIT_ME}\n\n{KEEP}",
            RENAME_ME.replace("rename_me", "renamed")
        ),
    );
    let new = w.json(&["lineage", "a.py:renamed", "--at", "WORKTREE"]);
    let events = new["events"].as_array().unwrap();
    let last = events.last().unwrap();
    assert_eq!(last["kind"], "renamed");
    assert_eq!(last["commit"], "WORKTREE");
    assert_eq!(last["time"], Value::Null);
    assert_eq!(last["from"], "a.py:rename_me");
    let old = w.json(&["lineage", "a.py:rename_me", "--at", "HEAD"]);
    assert_eq!(
        &events[..events.len() - 1],
        &old["events"].as_array().unwrap()[..]
    );
    let text = w
        .run(&["lineage", "a.py:renamed", "--at", "WORKTREE"])
        .stdout;
    let last = text.lines().last().unwrap();
    assert!(last.contains("not committed"), "{text}");
    assert!(last.contains("renamed"), "{text}");
}

#[test]
fn a_new_definition_keeps_its_lineage_id_between_commands() {
    let w = world();
    w.r.write("f.py", BRAND_NEW);
    let first = w.json(&["lineage", "a.py:edit_me", "--at", "WORKTREE"]);
    assert_eq!(first["commit"], "WORKTREE");
    let one = w.json(&["lineage", "f.py:brand_new", "--at", "WORKTREE"]);
    w.r.write("a.py", format!("{RENAME_ME}\n\n{EDIT_ME_2}\n\n{KEEP}"));
    let two = w.json(&["lineage", "f.py:brand_new", "--at", "WORKTREE"]);
    assert_eq!(one["lineage"], two["lineage"]);
    assert_eq!(one, two);
}

#[test]
fn an_open_bracket_deletes_nothing() {
    let w = world();
    let at_head = w.json(&["defs"]);
    w.r.write(
        "a.py",
        format!("{RENAME_ME_EDITED}\n\ndef edit_me(a, b):\n    return (a + b\n\n\n{KEEP}"),
    );
    let broken = w.json(&["changed"]);
    assert!(items(&broken).is_empty(), "{broken}");
    assert_eq!(broken["held"], serde_json::json!(["a.py"]));
    assert_eq!(broken["complete"], Value::Bool(false));
    let text = w.run(&["changed"]).stdout;
    assert!(
        !text.lines().last().unwrap().starts_with("complete"),
        "{text}"
    );
    let at_folder = w.json(&["defs", "--at", "WORKTREE"]);
    assert_eq!(at_folder["definitions"], at_head["definitions"]);

    w.r.write("a.py", format!("{RENAME_ME_EDITED}\n\n{EDIT_ME}\n\n{KEEP}"));
    let closed = w.json(&["changed"]);
    let found = items(&closed);
    assert_eq!(found.len(), 1, "{closed}");
    assert_eq!(found[0]["change"], "body_changed");
    assert_eq!(found[0]["address"], "a.py:rename_me");
    assert_eq!(closed["held"], serde_json::json!([]));
    assert_eq!(closed["complete"], Value::Bool(true));
}

#[test]
fn a_new_broken_file_is_listed_as_broken() {
    let w = world();
    w.r.write("z.py", "def broken(:\n    return (1\n");
    let answer = w.json(&["changed"]);
    assert!(items(&answer).is_empty(), "{answer}");
    assert_eq!(answer["broken"], serde_json::json!(["z.py"]));
    assert_eq!(answer["held"], serde_json::json!([]));
    assert_eq!(answer["complete"], Value::Bool(false));
}

/// The reasons of the languages of a diff's `dependency_half`.
fn reasons(v: &Value) -> Vec<String> {
    v["dependency_half"]["languages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["reason"].as_str().unwrap().to_string())
        .collect()
}

/// The lists of a diff, by key.
const LISTS: [&str; 7] = [
    "added",
    "removed",
    "changed",
    "reordered",
    "moved",
    "references_updated",
    "formatting_only_files",
];

/// The indexer that would fail, in a folder of its own with a helper that does nothing,
/// and the variables that make them the ones found.
fn failing() -> (tempfile::TempDir, [(&'static str, OsString); 2]) {
    let tools = tempfile::tempdir().unwrap();
    let failing = sorcerer_leyline_testkit::failing_indexer(tools.path(), "it would fail");
    let env = [
        ("LEYLINE_SCIP_PYTHON", failing.into_os_string()),
        (
            "LEYLINE_NODE",
            helper_program(tools.path()).into_os_string(),
        ),
    ];
    (tools, env)
}

#[test]
fn diff_at_the_folder_with_no_deps_asks_no_dependency_half() {
    let w = world();
    w.edit_the_folder();
    let (tools, env) = failing();
    let text = w
        .run_with(&["diff", "HEAD", "WORKTREE", "--no-deps"], 0, &env)
        .stdout;
    assert_eq!(text.lines().next().unwrap(), FIRST_LINE);
    assert!(
        text.contains(MOVED_AWAY) || text.contains("Added"),
        "{text}"
    );
    let at_folder: Value = serde_json::from_str(
        &w.run_with(
            &["diff", "HEAD", "WORKTREE", "--no-deps", "--json"],
            0,
            &env,
        )
        .stdout,
    )
    .unwrap();
    assert!(!tools.path().join("runs.log").exists());
    assert_eq!(at_folder["to"], "WORKTREE");
    assert_eq!(at_folder["base"], Value::String(w.head()));
    assert_eq!(reasons(&at_folder), ["--no-deps was given"]);
    assert!(at_folder["through_dependency"].is_null());
    assert!(at_folder.get("inputs_changed").is_none(), "{at_folder}");
}

#[test]
fn diff_at_the_folder_whose_half_at_head_cannot_be_had_gives_the_lists() {
    let w = world();
    w.edit_the_folder();
    let (_tools, env) = failing();
    // No table at HEAD was had: the first line is as before, and the language's line
    // says why.
    let text = w.run_with(&["diff", "HEAD", "WORKTREE"], 0, &env).stdout;
    assert_eq!(text.lines().next().unwrap(), FIRST_LINE);
    assert!(
        text.contains("\nDependencies: python: scip-python failed: it would fail.\n"),
        "{text}"
    );
    let at_folder: Value = serde_json::from_str(
        &w.run_with(&["diff", "HEAD", "WORKTREE", "--json"], 0, &env)
            .stdout,
    )
    .unwrap();
    let languages = at_folder["dependency_half"]["languages"]
        .as_array()
        .unwrap();
    assert_eq!(languages.len(), 1, "{at_folder}");
    assert_eq!(languages[0]["status"], "unavailable");
    assert!(at_folder["through_dependency"].is_null());

    w.r.commit("three");
    let committed = w.json(&["diff", "HEAD~1", "HEAD", "--no-deps"]);
    for list in LISTS {
        assert_eq!(at_folder[list], committed[list], "{list}");
    }
}

#[test]
fn show_at_the_folder_has_no_dependency_part() {
    let w = world();
    let shown = w.json(&["show", "a.py:edit_me", "--at", "WORKTREE"]);
    let half = &shown["dependency_half"];
    assert_eq!(half["status"], "unavailable");
    assert_eq!(
        half["reason"],
        "not asked for the working folder: ask users and uses"
    );
    assert!(shown["uses"].is_null() && shown["used_by"].is_null());
    let text = w.run(&["show", "a.py:edit_me", "--at", "WORKTREE"]).stdout;
    assert!(text.contains("not asked for the working folder"), "{text}");
    let refused = w.fails(&["show", "a.py:edit_me", "--at", "WORKTREE", "--deps"], 1);
    assert_eq!(
        refused.stderr,
        "leyline: --deps cannot be asked of WORKTREE\n"
    );
    assert_eq!(refused.stdout, "");
}

#[test]
fn show_has_a_lineage_only_when_the_history_is_stored() {
    let w = world();
    let before = w.json(&["show", "a.py:edit_me", "--at", "WORKTREE"]);
    assert!(before["lineage"].is_null(), "{before}");
    assert!(!w.folder_has_a_row());
    w.run(&["index"]);
    let after = w.json(&["show", "a.py:edit_me", "--at", "WORKTREE"]);
    let head = w.json(&["show", "a.py:edit_me", "--at", "HEAD"]);
    assert!(head["lineage"].is_string());
    assert_eq!(after["lineage"], head["lineage"]);
}

#[test]
fn a_repository_with_no_commits_fails_as_today() {
    let r = TestRepo::new();
    let w = World {
        r,
        dir: tempfile::tempdir().unwrap(),
    };
    let at_head = w.fails(&["defs", "--at", "HEAD"], 1);
    let at_folder = w.fails(&["defs", "--at", "WORKTREE"], 1);
    assert!(
        at_head.stderr.starts_with("leyline: "),
        "{}",
        at_head.stderr
    );
    assert_eq!(at_folder.stderr, at_head.stderr);
}

#[test]
fn worktree_is_refused_where_it_is_not_read() {
    let w = world();
    for args in [
        vec!["index", "WORKTREE"],
        vec!["changes", "a.py:edit_me", "--since", "WORKTREE"],
        vec!["changed", "WORKTREE", "HEAD"],
        vec!["diff", "WORKTREE", "HEAD"],
    ] {
        let out = w.fails(&args, 1);
        assert_eq!(out.stderr, REFUSED, "{args:?}");
        assert_eq!(out.stdout, "", "{args:?}");
    }
}

#[test]
fn a_ref_named_worktree_is_reached_by_its_long_name() {
    let w = world();
    w.r.git(&["branch", "WORKTREE", "HEAD~1"]);
    let first = w.r.git(&["rev-parse", "HEAD~1"]);
    let by_ref = w.json(&["defs", "--at", "refs/heads/WORKTREE"]);
    assert_eq!(by_ref["commit"], Value::String(first));
    let by_word = w.json(&["defs", "--at", "WORKTREE"]);
    assert_eq!(by_word["commit"], "WORKTREE");
    assert_eq!(by_word["base"], Value::String(w.head()));
}

#[test]
fn an_answer_about_a_commit_has_no_new_key() {
    let w = world();
    w.run(&["index"]);
    let mut asks = commands();
    asks.push(vec!["changed", "HEAD~1", "HEAD"]);
    asks.push(vec!["diff", "HEAD~1", "HEAD", "--no-deps"]);
    let ask = |w: &World| -> Vec<Value> {
        asks.iter()
            .map(|command| {
                let mut args = command.clone();
                if command[0] != "changed" && command[0] != "diff" {
                    args.extend(["--at", "HEAD"]);
                }
                w.json(&args)
            })
            .collect()
    };
    let clean = ask(&w);
    w.edit_the_folder();
    w.r.write("z.py", "def broken(:\n");
    let dirty = ask(&w);
    assert_eq!(clean, dirty);
    for answer in &dirty {
        for key in ["base", "held", "broken"] {
            assert!(answer.get(key).is_none(), "{key} in {answer}");
        }
    }
}

#[test]
fn a_question_about_the_folder_writes_nothing_into_it() {
    let w = world();
    w.run(&["index"]);
    w.edit_the_folder();
    w.r.write("z.py", "def broken(:\n");
    let state = |w: &World| {
        (
            w.r.git(&["status", "--porcelain"]),
            w.r.git(&["count-objects", "-v"]),
            w.r.git(&["for-each-ref"]),
        )
    };
    let before = state(&w);
    let mut asks: Vec<Vec<&str>> = commands()
        .into_iter()
        .map(|mut c| {
            c.extend(["--at", "WORKTREE"]);
            c
        })
        .collect();
    asks.push(vec!["changed"]);
    asks.push(vec!["changed", "HEAD", "WORKTREE"]);
    asks.push(vec!["diff", "HEAD", "WORKTREE"]);
    for ask in &asks {
        let mut with_json = ask.clone();
        with_json.push("--json");
        w.run(&with_json);
        w.run(ask);
        assert_eq!(state(&w), before, "{ask:?}");
        assert!(!w.folder_has_a_row(), "{ask:?}");
    }
    // The same, on a store that has no history at all.
    let fresh = tempfile::tempdir().unwrap();
    let mut cmd = w.command(&fresh.path().join("f.db"), &[]);
    cmd.args(["lineage", "a.py:edit_me", "--at", "WORKTREE"])
        .assert()
        .success();
    assert_eq!(state(&w), before);
    // That store never had a row for the folder either.
    let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    let store = SqliteStore::open(&fresh.path().join("f.db"), &languages).unwrap();
    use sorcerer_leyline_store::LineageStore;
    let repo = Repo::discover(w.r.path()).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    let id = Folder::read(
        &repo,
        sorcerer_leyline_lang::adapters::testing::grammars(),
        &head,
        &Options::default(),
    )
    .unwrap()
    .id;
    assert!(!store.has_commit(&id.0).unwrap());
}

#[test]
fn the_same_folder_gives_the_same_bytes() {
    let w = world();
    w.edit_the_folder();
    let asks: [&[&str]; 3] = [
        &["changed", "--json"],
        &["defs", "--at", "WORKTREE", "--json"],
        &["lineage", "a.py:renamed", "--at", "WORKTREE", "--json"],
    ];
    for ask in asks {
        let once = w.run(ask).stdout;
        let again = w.run(ask).stdout;
        let single = w
            .run_with(ask, 0, &[("RAYON_NUM_THREADS", OsString::from("1"))])
            .stdout;
        assert_eq!(once, again, "{ask:?}");
        assert_eq!(once, single, "{ask:?}");
    }
}

const CANCEL: &str = "def cancel_invoice(invoice):\n    invoice.status = \"cancelled\"\n    invoice.total = 0\n    return invoice\n";

#[test]
fn the_readme_changed_example_is_real_output() {
    let w = World {
        r: TestRepo::new(),
        dir: tempfile::tempdir().unwrap(),
    };
    w.r.write("src/billing/commands.py", CANCEL);
    w.r.commit("create");
    w.r.write(
        "src/billing/commands.py",
        CANCEL.replace("cancel_invoice", "void_invoice"),
    );
    let out = w.run(&["changed"]);
    let block = format!("$ leyline changed\n{}{}```", out.stderr, out.stdout);
    let readme =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../README.md")).unwrap();
    assert!(
        readme.contains(&block),
        "README is stale; real output:\n{block}"
    );
}

#[test]
fn show_at_the_folder_never_rewrites_the_store() {
    let w = world();
    w.run(&["index"]);
    let commits = |w: &World| w.r.git(&["rev-list", "--count", "HEAD"]);
    assert_eq!(commits(&w), "2");
    w.edit_the_folder();
    let ignore = w.dir.path().join("ignore");
    std::fs::write(&ignore, "e.py\n").unwrap();
    let ignore = ignore.to_str().unwrap();
    let out = w.run(&[
        "--ignore-file",
        ignore,
        "show",
        "a.py:edit_me",
        "--at",
        "WORKTREE",
        "--json",
    ]);
    let shown: Value = serde_json::from_str(&out.stdout).unwrap();
    assert!(shown["lineage"].is_null(), "{shown}");
    assert!(!out.stderr.contains("indexed history"), "{}", out.stderr);
    // The history is still stored, under the original options.
    let again = w.run(&["lineage", "a.py:edit_me", "--json"]);
    assert!(
        again
            .stderr
            .contains("2 commits (0 processed, 2 already done)"),
        "{}",
        again.stderr
    );
    // And under the same options, `show` at the folder says nothing of indexing.
    let same = w.run(&["show", "a.py:edit_me", "--at", "WORKTREE", "--json"]);
    assert!(!same.stderr.contains("indexed history"), "{}", same.stderr);
    let shown: Value = serde_json::from_str(&same.stdout).unwrap();
    assert!(shown["lineage"].is_string());
    assert!(!w.folder_has_a_row());
}

#[test]
fn the_indexed_history_line_counts_commits_of_the_repository_only() {
    let w = world();
    w.edit_the_folder();
    let first = w.run(&["changed"]);
    assert!(
        first
            .stderr
            .contains("indexed history: 2 commits (2 processed, 0 already done), "),
        "{}",
        first.stderr
    );
    let again = w.run(&["changed"]);
    assert!(
        again
            .stderr
            .contains("indexed history: 2 commits (0 processed, 2 already done), 0 events"),
        "{}",
        again.stderr
    );
}

#[test]
fn a_bare_repository_and_a_sparse_checkout_are_refused() {
    let w = world();
    // A bare clone.
    let bare = w.dir.path().join("bare.git");
    w.r.git(&["clone", "--quiet", "--bare", ".", bare.to_str().unwrap()]);
    let mut cmd = w.command_in(&bare, &w.dir.path().join("b.db"), &[]);
    let out = cmd
        .args(["defs", "--at", "WORKTREE"])
        .assert()
        .code(1)
        .get_output()
        .clone();
    assert_eq!(out.stdout, b"");
    assert_eq!(
        String::from_utf8(out.stderr).unwrap(),
        "leyline: the repository has no working folder\n"
    );
    // Sparse checkout switched on.
    w.r.git(&["config", "core.sparseCheckout", "true"]);
    let out = w.fails(&["defs", "--at", "WORKTREE"], 1);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr.starts_with("leyline: ") && out.stderr.contains("sparse"),
        "{}",
        out.stderr
    );
}

#[test]
fn a_new_broken_file_is_said_once_in_the_status_line() {
    let w = world();
    w.r.write("z.py", "def broken(:\n    return (1\n");
    let text = w.run(&["changed"]).stdout;
    let last = text.lines().last().unwrap();
    assert_eq!(last, "1 file of the working folder not read", "{text}");
}

/// `a.py` grown past the size limit.
fn grow_past_the_limit(w: &World) {
    let mut big = format!("{RENAME_ME}\n\n{EDIT_ME}\n\n{KEEP}");
    while (big.len() as u64) <= sorcerer_leyline_history::MAX_FILE_BYTES {
        big.push_str("# padding padding padding padding padding padding\n");
    }
    w.r.write("a.py", big);
}

/// `c.py` replaced by a link to `b.py`; the error when the link cannot be made.
fn link_in_place_of_a_file(w: &World) -> std::io::Result<()> {
    w.r.remove("c.py");
    testing::link_to(Path::new("b.py"), &w.r.path().join("c.py"))
}

/// A new link `n.py` to `b.py`; the error when it cannot be made.
fn new_link(w: &World) -> std::io::Result<()> {
    testing::link_to(Path::new("b.py"), &w.r.path().join("n.py"))
}

#[test]
fn what_the_folder_cannot_read_is_counted_as_the_commit_counts_it() {
    type Make = fn(&World) -> std::io::Result<()>;
    let grown: Make = |w| {
        grow_past_the_limit(w);
        Ok(())
    };
    let cases: [(&str, Make); 3] = [
        ("a file grown past the limit", grown),
        ("a file replaced by a link", link_in_place_of_a_file),
        ("a new link", new_link),
    ];
    for (case, make) in cases {
        let w = world();
        if let Err(e) = make(&w) {
            testing::not_run(
                "what_the_folder_cannot_read_is_counted_as_the_commit_counts_it",
                &format!("{case}: a symbolic link cannot be made: {e}"),
            );
            continue;
        }
        let changed = w.json(&["changed", "HEAD", "WORKTREE"]);
        let defs = w.json(&["defs", "--at", "WORKTREE"]);
        w.r.commit("three");
        let committed = w.json(&["changed", "HEAD~1", "HEAD"]);
        let committed_defs = w.json(&["defs"]);
        assert_eq!(changed["complete"], committed["complete"], "{case}");
        assert_eq!(
            changed["files_not_read"], committed["files_not_read"],
            "{case}"
        );
        assert_ne!(changed["files_not_read"], serde_json::json!(0), "{case}");
        assert_eq!(items(&changed), items(&committed), "{case}");
        assert_eq!(defs["skipped"], committed_defs["skipped"], "{case}");
    }
}

/// The definitions `defs` lists at `rev`, as addresses.
fn def_addresses(w: &World, rev: &str) -> Vec<String> {
    w.json(&["defs", "--at", rev])["definitions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            format!(
                "{}:{}",
                d["path"].as_str().unwrap(),
                d["name"].as_str().unwrap()
            )
        })
        .collect()
}

/// Asserts the folder of `w` answers as HEAD: `changed` lists nothing and `defs` lists
/// each definition once, as at HEAD.
fn answers_as_head(w: &World) {
    let changed = w.json(&["changed"]);
    assert!(items(&changed).is_empty(), "{changed}");
    let here = def_addresses(w, "WORKTREE");
    let mut once = here.clone();
    once.dedup();
    assert_eq!(here, once, "listed twice");
    assert_eq!(here, def_addresses(w, "HEAD"));
}

#[test]
fn a_name_stored_decomposed_is_the_path_git_has() {
    let composed = "caf\u{e9}.py";
    let decomposed = "cafe\u{301}.py";
    let w = world();
    w.r.git(&["config", "core.precomposeunicode", "true"]);
    w.r.write(composed, FRESH);
    w.r.commit("composed");
    // The same file, its name stored decomposed.
    w.r.remove(composed);
    w.r.write(decomposed, FRESH);
    let stored: Vec<String> = std::fs::read_dir(w.r.path())
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .collect();
    if !stored.iter().any(|n| n == decomposed) || !w.r.path().join(composed).exists() {
        testing::cannot_here(
            "a_name_stored_decomposed_is_the_path_git_has",
            "the file system does not keep a decomposed name that the composed one also opens",
        );
        return;
    }
    assert_eq!(w.r.git(&["status", "--porcelain"]), "");
    answers_as_head(&w);
}

#[test]
fn a_name_differing_in_case_is_the_path_git_has() {
    let w = world();
    w.r.git(&["config", "core.ignorecase", "true"]);
    w.r.write("Utils.py", FRESH);
    w.r.commit("utils");
    if !w.r.path().join("utils.py").exists() {
        testing::cannot_here(
            "a_name_differing_in_case_is_the_path_git_has",
            "the file system keeps names apart by letter case",
        );
        return;
    }
    w.r.git(&["mv", "Utils.py", "utils.py"]);
    let stored: Vec<String> = std::fs::read_dir(w.r.path())
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().into_string().ok())
        .collect();
    assert!(stored.iter().any(|n| n == "utils.py"), "{stored:?}");
    // A rename in letter case alone is not seen where the file system folds case.
    answers_as_head(&w);
}

#[test]
fn held_and_broken_files_are_named_on_stderr() {
    let w = world();
    w.r.write(
        "a.py",
        format!("{RENAME_ME}\n\ndef edit_me(a, b):\n    return (a + b\n\n\n{KEEP}"),
    );
    w.r.write("z.py", "def broken(:\n    return (1\n");
    let held = "working folder: held at HEAD's reading (a syntax error): a.py\n";
    let broken = "working folder: not read (a syntax error, and not in HEAD): z.py\n";
    for args in [
        &["diff", "HEAD", "WORKTREE"][..],
        &["defs", "--at", "WORKTREE"],
    ] {
        let out = w.run(args);
        assert!(out.stderr.contains(held), "{args:?}: {}", out.stderr);
        assert!(out.stderr.contains(broken), "{args:?}: {}", out.stderr);
        assert!(!out.stdout.contains("working folder:"), "{args:?}");
    }
    // A clean folder says nothing of the kind.
    let w = world();
    let out = w.run(&["defs", "--at", "WORKTREE"]);
    assert!(!out.stderr.contains("working folder:"), "{}", out.stderr);
}

#[test]
fn a_revision_two_commits_back_against_the_folder_is_as_against_the_commit() {
    let w = world();
    w.r.write("c.py", format!("{COPYABLE}\n\n{KEEP}"));
    w.r.commit("three");
    w.edit_the_folder();
    let changed = w.json(&["changed", "HEAD~2", "WORKTREE"]);
    let diff = w.json(&["diff", "HEAD~2", "WORKTREE"]);
    let changes = w.json(&[
        "changes",
        "a.py:edit_me",
        "--since",
        "HEAD~2",
        "--at",
        "WORKTREE",
    ]);
    assert!(!items(&changed).is_empty());
    w.r.commit("four");
    let committed = w.json(&["changed", "HEAD~3", "HEAD"]);
    assert_eq!(items(&changed), items(&committed));
    let committed_diff = w.json(&["diff", "HEAD~3", "HEAD", "--no-deps"]);
    for list in [
        "added",
        "removed",
        "changed",
        "reordered",
        "moved",
        "references_updated",
        "formatting_only_files",
    ] {
        assert_eq!(diff[list], committed_diff[list], "{list}");
    }
    let committed_changes = w.json(&["changes", "a.py:edit_me", "--since", "HEAD~3"]);
    let steps = |v: &Value| -> Vec<(Value, Value)> {
        v["answer"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| (s["kind"].clone(), s["address"].clone()))
            .collect()
    };
    assert_eq!(steps(&changes), steps(&committed_changes), "{changes}");
    let last = changes["answer"].as_array().unwrap().last().unwrap();
    assert_eq!(last["commit"], "WORKTREE");
}
