//! `users`, `uses` and `reach` asked of the working folder (design, section 6): answered
//! from HEAD's dependency half, each address written as it is in the folder, with the
//! definitions edited since that the answer cannot speak for.

mod common;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use common::{History, Out, after_progress, run_in_env};
use serde_json::{Value, json};
use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_history::{Folder, Options, Repo};
use sorcerer_leyline_platform::testing;
use sorcerer_leyline_store::{LineageStore, SqliteStore};

fn python() -> &'static sorcerer_leyline_lang::Language {
    sorcerer_leyline_lang::by_name("python").expect("python is registered")
}

/// HEAD's package: `g` calls `f`, `h` calls `g`, `k` calls nothing.
const A: &str = "def f():\n    return 1\n";
const B: &str = "from a import f\n\n\ndef g():\n    return f()\n";
const C: &str = "from b import g\n\n\ndef h():\n    return g()\n";
const D: &str = "def k():\n    return 0\n";

/// `g` with its body edited, still calling `f`.
const B_EDITED: &str = "from a import f\n\n\ndef g():\n    x = 2\n    return f() + x\n";

/// The note every answer about the folder carries.
const NOTE: &str = "answered from the dependency half of HEAD";

/// The planted package, committed, with a fake indexer serving HEAD's index.
fn package() -> History {
    package_of(A, B, C, D)
}

/// A package of `a.py`, `b.py`, `c.py` and `d.py` where `g` calls `f` and `h` calls `g`,
/// committed, with a fake indexer serving HEAD's index.
fn package_of(a: &str, b: &str, c: &str, d: &str) -> History {
    planted(&[("a.py", a), ("b.py", b), ("c.py", c), ("d.py", d)], &[])
}

/// `files`, committed, with a fake indexer serving HEAD's index: the `f` that `b.py`
/// writes second refers to `a.py:f`, the `g` that `c.py` writes second to `b.py:g`, and
/// each of `more` as it says.
fn planted(files: &[(&str, &str)], more: &[(At, &str)]) -> History {
    let mut index = FakeIndex::new(python(), files)
        .refer(At("b.py", "f", 2), "a.py:f")
        .refer(At("c.py", "g", 2), "b.py:g");
    for (at, to) in more {
        index = index.refer(At(at.0, at.1, at.2), to);
    }
    plant(files, index)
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
        "leyline-cli-folder-questions-home-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&home).unwrap();
    home
}

/// The binary on the package's store, with the fake indexer and no git configuration
/// of the machine's, expecting `code`.
fn run(h: &History, args: &[&str], code: i32) -> Out {
    let home = home();
    let mut env = h.fake_env();
    env.extend(testing::user_home_vars(&home));
    env.extend([
        ("XDG_CONFIG_HOME", home.join("xdg").into_os_string()),
        ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
        ("GIT_CONFIG_SYSTEM", OsString::from("/dev/null")),
        ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
    ]);
    run_in_env(&h.store(), &h.r, args, code, &env)
}

/// The JSON answer of `args` at `rev`.
fn json_at(h: &History, args: &[&str], rev: &str) -> Value {
    let mut args = args.to_vec();
    args.extend(["--at", rev, "--json"]);
    let out = run(h, &args, 0);
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
}

fn at_folder(h: &History, args: &[&str]) -> Value {
    json_at(h, args, "WORKTREE")
}

/// Whether the list `list` holds `address`.
fn contains(list: &Value, address: &str) -> bool {
    list.as_array().is_some_and(|l| l.contains(&json!(address)))
}

fn head(h: &History) -> String {
    h.r.git(&["rev-parse", "HEAD"])
}

#[test]
fn a_clean_folder_answers_as_head() {
    let h = package();
    let head = head(&h);
    for args in [&["users", "f"][..], &["uses", "g"], &["reach", "h", "f"]] {
        let mut expected = json_at(&h, args, "HEAD");
        let o = expected.as_object_mut().unwrap();
        o.insert("at".to_string(), json!("WORKTREE"));
        o["notes"].as_array_mut().unwrap().push(json!(NOTE));
        o.insert("base".to_string(), json!(head));
        o.insert("held".to_string(), json!([]));
        o.insert("broken".to_string(), json!([]));
        o.insert("edited".to_string(), json!([]));
        o.insert("inputs_changed".to_string(), json!([]));
        assert_eq!(at_folder(&h, args), expected, "{args:?}");

        // The folder's keys come last, `edited` after `broken`, `inputs_changed` after
        // `edited`.
        let mut text_args = args.to_vec();
        text_args.extend(["--at", "WORKTREE", "--json"]);
        let text = run(&h, &text_args, 0).stdout;
        let place = |key: &str| text.find(&format!("\n  \"{key}\":")).unwrap();
        assert!(place("notes") < place("base"), "{text}");
        assert!(place("broken") < place("edited"), "{text}");
        assert!(place("edited") < place("inputs_changed"), "{text}");
    }
    // A question about a commit carries none of the folder's keys.
    let v = json_at(&h, &["users", "f"], "HEAD");
    assert!(v.get("edited").is_none() && v.get("base").is_none(), "{v}");
    assert!(v.get("inputs_changed").is_none(), "{v}");
}

#[test]
fn an_edited_user_is_not_settled() {
    let h = package();
    h.write("b.py", B_EDITED);
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["answer"], json!(["b.py:g"]));
    assert_eq!(v["edited"], json!(["b.py:g"]));
    assert_eq!(v["complete"], json!(false));
    // In text, the status line says why.
    let text = run(&h, &["users", "f", "--at", "WORKTREE"], 0).stdout;
    assert_eq!(
        text,
        "b.py:g\n1 definition of the working folder edited since HEAD\n"
    );
}

#[test]
fn an_edit_that_does_not_write_the_name_is_settled() {
    let h = package();
    let at_head = json_at(&h, &["users", "f"], "HEAD");
    h.write("d.py", "def k():\n    return 5 + 6\n");
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["edited"], json!([]));
    assert_eq!(v["complete"], json!(true));
    assert_eq!(v["answer"], at_head["answer"]);
    // `k` is seen as edited.
    let v = at_folder(&h, &["uses", "k"]);
    assert_eq!(v["edited"], json!(["d.py:k"]));
}

#[test]
fn an_edit_that_writes_the_name_is_not_settled() {
    let h = package();
    let at_head = json_at(&h, &["users", "f"], "HEAD");
    h.write("d.py", "def k():\n    return f()\n");
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["answer"], at_head["answer"]);
    assert_eq!(v["edited"], json!(["d.py:k"]));
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_renamed_user_is_carried() {
    let h = package();
    h.write("b.py", B.replace("def g()", "def g2()"));
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["answer"], json!(["b.py:g2"]));
    assert_eq!(v["edited"], json!([]));
}

#[test]
fn a_removed_user_is_left_out() {
    let h = package();
    h.remove("b.py");
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["answer"], json!([]));
    // `c.py:h` counts as edited, since it used the removed `g`; but it was no user of
    // `f` and does not write its name, so nothing is left unsettled.
    assert_eq!(v["edited"], json!([]));
    assert_eq!(v["complete"], json!(true));
}

#[test]
fn a_renamed_target_is_asked_at_head() {
    let h = package();
    h.write("a.py", A.replace("def f()", "def f2()"));
    h.write(
        "b.py",
        B.replace("import f\n", "import f2\n")
            .replace("f()", "f2()"),
    );
    let v = at_folder(&h, &["users", "f2"]);
    assert_eq!(v["target"], json!("a.py:f2"));
    assert_eq!(v["answer"], json!(["b.py:g"]));
    // Its references alone were updated.
    assert_eq!(v["edited"], json!([]));
    assert_eq!(v["complete"], json!(true));
}

#[test]
fn a_new_target_answers_empty_and_not_complete() {
    let h = package();
    h.write("a.py", format!("{A}\n\ndef n():\n    return 2\n"));
    let v = at_folder(&h, &["users", "n"]);
    assert_eq!(v["target"], json!("a.py:n"));
    assert_eq!(v["answer"], json!([]));
    assert!(
        v["edited"].as_array().unwrap().contains(&json!("a.py:n")),
        "{v}"
    );
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_new_target_with_an_unread_file_does_not_fail() {
    // HEAD holds a language file that is a link: the commit reads no file there.
    let mut h = History::new();
    h.write("a.py", A);
    if let Err(e) = testing::link_to(Path::new("a.py"), &h.r.path().join("l.py")) {
        testing::not_run(
            "a_new_target_with_an_unread_file_does_not_fail",
            &format!("a symbolic link cannot be made: {e}"),
        );
        return;
    }
    h.fake("one", FakeIndex::new(python(), &[("a.py", A)]).scip());
    h.commit("one");
    h.write("a.py", format!("{A}\n\ndef n():\n    return 2\n"));
    let v = at_folder(&h, &["users", "n"]);
    assert_eq!(v["target"], json!("a.py:n"));
    assert_eq!(v["complete"], json!(false), "{v}");
    assert_eq!(v["files_not_read"], json!(1), "{v}");
}

#[test]
fn uses_of_an_edited_target_is_not_settled() {
    let h = package();
    h.write("b.py", B_EDITED);
    let v = at_folder(&h, &["uses", "g"]);
    assert_eq!(v["answer"], json!(["a.py:f"]));
    assert_eq!(v["edited"], json!(["b.py:g"]));
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn reach_through_an_edited_definition_is_not_settled() {
    let h = package();
    h.write("b.py", B_EDITED);
    let v = at_folder(&h, &["reach", "h", "f"]);
    assert_eq!(v["answer"]["answer"], json!("yes"));
    assert_eq!(v["answer"]["chain"], json!(["c.py:h", "b.py:g", "a.py:f"]));
    assert_eq!(v["edited"], json!(["b.py:g"]));
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_held_file_that_writes_the_name_counts() {
    let h = package();
    h.write("d.py", "def k():\n    return f(\n");
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["held"], json!(["d.py"]));
    assert_eq!(v["edited"], json!(["d.py", "d.py:k"]));
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn the_indexer_is_asked_of_head_only() {
    let h = package();
    h.write("b.py", B_EDITED);
    let first = run(&h, &["users", "f", "--at", "WORKTREE", "--json"], 0);
    assert_eq!(h.fake_runs(), 1);
    let short = &head(&h)[..12];
    assert!(
        first
            .stderr
            .contains(&format!("running scip-python on {short}…")),
        "{}",
        first.stderr
    );
    // HEAD's half, stored under HEAD's tree, serves the folder and HEAD alike.
    let again = run(&h, &["uses", "g", "--at", "WORKTREE"], 0);
    assert!(!again.stderr.contains("running"), "{}", again.stderr);
    run(&h, &["users", "f", "--at", "HEAD"], 0);
    assert_eq!(h.fake_runs(), 1);
    // Nothing of the folder's went into the store.
    let repo = Repo::discover(h.r.path()).unwrap();
    let base = repo.resolve("HEAD").unwrap();
    let folder = Folder::read(&repo, &base, &Options::default()).unwrap().id;
    let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    let store = SqliteStore::open(&h.store(), &languages).unwrap();
    assert!(store.has_commit(&base.0).unwrap());
    assert!(!store.has_commit(&folder.0).unwrap());
}

// The cases the brief's points leave to the builder.

/// `f` with a body the matcher pairs across a move and an edit.
const BIG_F: &str = "def f(items):\n    total = 0\n    for item in items:\n        total += \
                     item * 2\n    return total + len(items)\n";
/// `g` with a body the matcher pairs across a rename and an edit.
const BIG_G: &str = "from a import f\n\n\ndef g(rows):\n    out = {}\n    for key, val in \
                     rows:\n        out.setdefault(key, []).append(val)\n    return f(out)\n";
/// A class whose method calls `f`; the index does not settle that call.
const CLASS_D: &str = "from a import f\n\n\nclass K:\n    x = 1\n\n    def m(self):\n        \
                       return f()\n";

#[test]
fn a_chain_through_a_removed_definition_is_not_found() {
    let h = package();
    assert_eq!(
        json_at(&h, &["reach", "h", "f"], "HEAD")["answer"]["answer"],
        json!("yes")
    );
    h.remove("b.py");
    let v = at_folder(&h, &["reach", "h", "f"]);
    // `h` still writes `g`, which the folder no longer has: no chain, and `h`, which
    // used it, counts as edited.
    assert_eq!(v["answer"]["answer"], json!("no"));
    assert_eq!(v["answer"]["chain"], json!([]));
    assert_eq!(v["edited"], json!(["c.py:h"]));
    let v = at_folder(&h, &["uses", "h"]);
    assert_eq!(v["answer"], json!([]));
}

#[test]
fn a_moved_target_leaves_its_users_unsettled() {
    let h = package_of(BIG_F, BIG_G, C, D);
    h.remove("a.py");
    h.write("e.py", BIG_F.replace("* 2", "* 3"));
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["target"], json!("e.py:f"));
    assert_eq!(v["answer"], json!(["b.py:g"]));
    // `b.py` still imports `f` from `a`, which the commit would not have.
    assert!(contains(&v["edited"], "b.py:g"), "{v}");
    assert_eq!(v["complete"], json!(false));
    let v = at_folder(&h, &["reach", "h", "f"]);
    assert!(contains(&v["edited"], "b.py:g"), "{v}");
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_renamed_target_with_a_stale_user_is_not_settled() {
    let h = package();
    h.write("a.py", A.replace("def f()", "def f2()"));
    let v = at_folder(&h, &["users", "f2"]);
    assert!(contains(&v["edited"], "b.py:g"), "{v}");
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_use_of_a_removed_definition_is_not_settled() {
    let h = package();
    h.remove("b.py");
    let v = at_folder(&h, &["uses", "h"]);
    assert_eq!(v["edited"], json!(["c.py:h"]));
    assert_eq!(v["complete"], json!(false));
    let v = at_folder(&h, &["reach", "h", "f"]);
    assert_eq!(v["answer"]["answer"], json!("no"));
    assert!(contains(&v["edited"], "c.py:h"), "{v}");
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn an_unpaired_move_does_not_hide_a_chain() {
    let h = package();
    h.write("b.py", "from a import f\n");
    h.write(
        "e.py",
        "from a import f\n\n\ndef g():\n    total = [f() for _ in range(3)]\n    \
         return sum(total) * 7\n",
    );
    h.write("c.py", C.replace("from b import g", "from e import g"));
    let v = at_folder(&h, &["reach", "h", "f"]);
    assert_eq!(v["complete"], json!(false));
    assert!(contains(&v["edited"], "c.py:h"), "{v}");
}

#[test]
fn an_alias_counts_as_the_name() {
    let d = "from a import f as ff\n\n\ndef k():\n    return 0\n";
    let h = package_of(A, B, C, d);
    h.write("d.py", d.replace("return 0", "return ff()"));
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["edited"], json!(["d.py:k"]));
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_changed_import_leaves_the_file_unsettled() {
    let h = package();
    h.write("e.py", B);
    h.write("c.py", C.replace("from b import g", "from e import g"));
    let v = at_folder(&h, &["reach", "h", "f"]);
    assert!(contains(&v["edited"], "c.py:h"), "{v}");
    assert_eq!(v["complete"], json!(false));
    let v = at_folder(&h, &["users", "b.py:g"]);
    assert!(contains(&v["edited"], "c.py:h"), "{v}");
}

#[test]
fn a_definition_moved_to_another_file_is_not_settled() {
    let h = package();
    h.write("b.py", "from a import f\n");
    h.write("e.py", B);
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["answer"], json!(["e.py:g"]));
    assert!(contains(&v["edited"], "e.py:g"), "{v}");
}

#[test]
fn a_definition_that_already_wrote_the_new_name_counts() {
    let d = "def k():\n    return f2()\n";
    let h = package_of(A, B, C, d);
    h.write("a.py", A.replace("def f()", "def f2()"));
    h.write(
        "b.py",
        B.replace("import f\n", "import f2\n")
            .replace("f()", "f2()"),
    );
    let v = at_folder(&h, &["users", "f2"]);
    assert!(contains(&v["edited"], "d.py:k"), "{v}");
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_renamed_and_edited_user_is_carried_and_not_settled() {
    let h = package_of(BIG_F, BIG_G, C, D);
    h.write(
        "b.py",
        BIG_G
            .replace("def g(", "def g3(")
            .replace("append(val)", "append(val + 1)"),
    );
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["answer"], json!(["b.py:g3"]));
    assert_eq!(v["edited"], json!(["b.py:g3"]));
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_method_edited_inside_a_class() {
    let h = package_of(A, B, C, CLASS_D);
    h.write("d.py", CLASS_D.replace("return f()", "return f() + 1"));
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["edited"], json!(["d.py:K.m"]));
    let v = at_folder(&h, &["uses", "K"]);
    assert_eq!(v["edited"], json!(["d.py:K.m"]));
    // The class's own body edited: what is inside it counts as edited too, since
    // class-level text binds names for its methods.
    let h = package_of(A, B, C, CLASS_D);
    h.write("d.py", CLASS_D.replace("x = 1", "x = 2"));
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["edited"], json!(["d.py:K.m"]));
    let v = at_folder(&h, &["uses", "K"]);
    assert_eq!(v["edited"], json!(["d.py:K", "d.py:K.m"]));
}

#[test]
fn a_changed_container_leaves_what_is_inside_unsettled() {
    let files = [("a.py", A), ("b.py", B), ("c.py", C), ("d.py", CLASS_D)];
    let h = planted(&files, &[(At("d.py", "f", 2), "a.py:f")]);
    let at_head = json_at(&h, &["users", "f"], "HEAD");
    assert_eq!(at_head["answer"], json!(["b.py:g", "d.py:K.m"]));
    h.write("d.py", CLASS_D.replace("x = 1", "x = 1\n    y = 2"));
    let v = at_folder(&h, &["users", "f"]);
    assert!(contains(&v["edited"], "d.py:K.m"), "{v}");
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_reexport_under_another_name_counts() {
    let files = [
        ("a.py", A),
        ("b.py", "from a import f as f_alias\n"),
        ("z.py", "def helper():\n    return 0\n"),
        (
            "d.py",
            "from z import helper\n\n\ndef k():\n    return helper()\n",
        ),
    ];
    let index = FakeIndex::new(python(), &files).refer(At("d.py", "helper", 2), "z.py:helper");
    let h = plant(&files, index);
    h.write(
        "d.py",
        "from b import f_alias as helper\n\n\ndef k():\n    return helper()\n",
    );
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["complete"], json!(false));
    assert!(contains(&v["edited"], "d.py"), "{v}");
}

#[test]
fn a_turned_away_name_counts_as_a_use() {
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
    let at_head = json_at(&h, &["users", "a.py:f"], "HEAD");
    assert_eq!(
        at_head["remainder"]["items"][0]["why"],
        json!("turned away")
    );
    h.write("a.py", "def f9():\n    pass\n");
    let v = at_folder(&h, &["uses", "y.py:iny"]);
    assert_eq!(v["edited"], json!(["y.py:iny"]));
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_target_in_a_held_file() {
    let h = package();
    h.write("a.py", "def f():\n    return (1\n");
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["answer"], json!(["b.py:g"]));
    assert_eq!(v["held"], json!(["a.py"]));
    assert_eq!(v["edited"], json!(["a.py", "a.py:f"]));
    let v = at_folder(&h, &["uses", "g"]);
    assert_eq!(v["answer"], json!(["a.py:f"]));
    assert_eq!(v["edited"], json!([]));
    assert_eq!(v["complete"], json!(false));
    let text = run(&h, &["uses", "g", "--at", "WORKTREE"], 0).stdout;
    assert_eq!(
        text,
        "a.py:f\n1 file of the working folder held at HEAD's reading\n"
    );
}

#[test]
fn what_a_deleted_file_wrote_is_left_out() {
    // `d.py` has an `f` of its own, which `m` writes; `m2` writes `f` too, not settled.
    let d = "def f():\n    pass\n\n\ndef m():\n    f()\n\n\ndef m2():\n    f()\n";
    let files = [("a.py", A), ("b.py", B), ("c.py", C), ("d.py", d)];
    let h = planted(&files, &[(At("d.py", "f", 2), "d.py:f")]);
    let v = json_at(&h, &["users", "a.py:f"], "HEAD");
    assert_eq!(v["elsewhere"]["by"], json!({"d.py:f": 1}));
    assert_eq!(v["remainder"]["count"], json!(1));
    assert_eq!(v["remainder"]["items"][0]["in"], json!("d.py:m2"));
    h.remove("d.py");
    let v = at_folder(&h, &["users", "a.py:f"]);
    assert_eq!(v["answer"], json!(["b.py:g"]));
    assert_eq!(v["elsewhere"], json!({"count": 0, "by": {}}));
    assert_eq!(v["remainder"]["count"], json!(0));
    assert_eq!(v["remainder"]["items"], json!([]));
}

#[test]
fn a_path_is_a_path_of_the_folder() {
    let h = package();
    std::fs::create_dir_all(h.r.path().join("pkg")).unwrap();
    h.remove("b.py");
    h.write("pkg/b.py", B);
    let v = at_folder(&h, &["users", "f", "pkg"]);
    assert_eq!(v["answer"], json!(["pkg/b.py:g"]));
    assert_eq!(v["within"], json!("pkg"));
    let out = run(&h, &["users", "f", "b.py", "--at", "WORKTREE"], 2);
    assert_eq!(
        after_progress(&out),
        "leyline: no file read at WORKTREE matches b.py\n"
    );
}

#[test]
fn a_file_the_folder_cannot_read_is_counted_as_the_commit_counts_it() {
    let h = package();
    // `d.py` replaced by a link: the commit the folder becomes reads no file there.
    h.remove("d.py");
    if let Err(e) = testing::link_to(Path::new("a.py"), &h.r.path().join("d.py")) {
        testing::not_run(
            "a_file_the_folder_cannot_read_is_counted_as_the_commit_counts_it",
            &format!("a symbolic link cannot be made: {e}"),
        );
        return;
    }
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["files_not_read"], json!(1), "{v}");
    assert_eq!(v["complete"], json!(false));
}

/// HEAD's package with a class `K` of one method that calls nothing, in a file that
/// already imports `f`.
const K_ONE: &str = "from a import f\n\n\nclass K:\n    def m(self):\n        return 0\n";

#[test]
fn reach_from_a_container_that_gained_a_member_is_not_settled() {
    let files = [("a.py", A), ("k.py", K_ONE)];
    let h = plant(&files, FakeIndex::new(python(), &files));
    let at_head = json_at(&h, &["reach", "k.py:K", "a.py:f"], "HEAD");
    assert_eq!(at_head["answer"]["answer"], json!("no"));
    h.write(
        "k.py",
        format!("{K_ONE}\n    def n(self):\n        return f()\n"),
    );
    let v = at_folder(&h, &["reach", "k.py:K", "a.py:f"]);
    assert_eq!(v["answer"]["answer"], json!("no"));
    assert!(contains(&v["edited"], "k.py:K.n"), "{v}");
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn reach_from_a_module_that_gained_a_function_is_not_settled() {
    let files = [("a.py", A), ("k.py", K_ONE)];
    let h = plant(&files, FakeIndex::new(python(), &files));
    h.write("k.py", format!("{K_ONE}\n\ndef n():\n    return f()\n"));
    let v = at_folder(&h, &["reach", "k.py", "a.py:f"]);
    assert_eq!(v["answer"]["answer"], json!("no"));
    assert!(contains(&v["edited"], "k.py:n"), "{v}");
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_name_inside_an_interpolation_counts() {
    let h = package();
    h.write("d.py", "def k():\n    return f\"{f()=}\"\n");
    let v = at_folder(&h, &["users", "f"]);
    assert!(contains(&v["edited"], "d.py:k"), "{v}");
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_use_through_an_implied_member_counts() {
    let foo = "class Foo:\n    def __init__(self):\n        self.x = 1\n";
    let h = package_of(&format!("{A}\n\n{foo}"), B, C, D);
    h.write("d.py", "def k():\n    return Foo()\n");
    let v = at_folder(&h, &["users", "a.py:Foo.__init__"]);
    assert!(contains(&v["edited"], "d.py:k"), "{v}");
    assert_eq!(v["complete"], json!(false));
}

#[test]
fn a_changed_stub_leaves_the_answer_unsettled() {
    // A stub beside the source: the indexer is shown it, and no language claims it.
    let files = [("a.py", A), ("b.py", B), ("c.py", C), ("d.py", D)];
    let mut h = History::new();
    for (path, text) in files {
        h.write(path, text);
    }
    h.write("a.pyi", "def f() -> int: ...\n");
    let index = FakeIndex::new(python(), &files)
        .refer(At("b.py", "f", 2), "a.py:f")
        .refer(At("c.py", "g", 2), "b.py:g");
    h.fake("one", index.scip());
    h.commit("one");
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["inputs_changed"], json!([]), "{v}");
    assert_eq!(v["complete"], json!(true));
    h.write("a.pyi", "def f() -> str: ...\n");
    for args in [&["users", "f"][..], &["uses", "g"], &["reach", "h", "f"]] {
        let v = at_folder(&h, args);
        assert_eq!(v["inputs_changed"], json!(["a.pyi"]), "{args:?} {v}");
        assert_eq!(v["complete"], json!(false), "{args:?}");
    }
    let text = run(&h, &["users", "f", "--at", "WORKTREE"], 0).stdout;
    assert_eq!(
        text,
        "b.py:g\n1 file shown to the indexer differs from HEAD\n"
    );
    // New and gone count too.
    h.write("e.pyi", "x: int\n");
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["inputs_changed"], json!(["a.pyi", "e.pyi"]));
    h.remove("a.pyi");
    h.remove("e.pyi");
    let v = at_folder(&h, &["users", "f"]);
    assert_eq!(v["inputs_changed"], json!(["a.pyi"]));
    // Nothing is said of them for the other commands.
    let v = json_at(&h, &["defs"], "WORKTREE");
    assert!(v.get("inputs_changed").is_none(), "{v}");
}
