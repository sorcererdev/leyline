//! `leyline city`: the description of a change and the page that carries it. Every
//! expected value comes from `changed` or from the rules, never from what the command
//! printed.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::{
    History, PY_EDIT, PY_EDIT_2, PY_FIRST, PY_GONE, PY_KEEP, PY_NEW, PY_RENAME_ME, PY_SECOND,
    RS_ONE, RS_THREE, RS_TWO, history, run_in,
};
use serde_json::Value;

const OPEN: &str = "<script type=\"application/json\" id=\"city-description\">";

fn json_of(out: &str) -> Value {
    serde_json::from_str(out).unwrap_or_else(|e| panic!("{e}: {out}"))
}

fn city_json(h: &History, args: &[&str]) -> Value {
    let mut all = vec!["city"];
    all.extend_from_slice(args);
    all.push("--json");
    json_of(&h.run(&all).stdout)
}

fn changed_json(h: &History, args: &[&str]) -> Value {
    let mut all = vec!["changed"];
    all.extend_from_slice(args);
    all.push("--json");
    json_of(&h.run(&all).stdout)
}

/// The description read back from the text of the page's element.
fn read_back(page: &str) -> Value {
    let start = page.find(OPEN).expect("the element is there") + OPEN.len();
    let rest = &page[start..];
    let end = rest.find("</script>").expect("the element is closed");
    json_of(&rest[..end])
}

fn names(path: &Path) -> BTreeSet<String> {
    std::fs::read_dir(path)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

fn two_files() -> BTreeSet<String> {
    ["city.html", "city.json"].map(String::from).into()
}

#[test]
fn the_description_holds_every_item_of_changed() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let city = city_json(&h, &[a, b]);
    let changed = changed_json(&h, &[a, b]);
    let items = changed["answer"].as_array().unwrap();
    assert_eq!(city["changes"], changed["answer"]);
    let kinds: BTreeSet<&str> = items
        .iter()
        .map(|i| i["change"].as_str().unwrap())
        .collect();
    for kind in ["added", "removed", "body_changed", "reordered"] {
        assert!(kinds.contains(kind), "no {kind} among {kinds:?}");
    }
    assert!(
        kinds.contains("identifiers_changed") || kinds.contains("moved"),
        "no rename among {kinds:?}"
    );
    assert_eq!(city["from"], *a);
    assert_eq!(city["to"], *b);
    // Every item is drawn with its change, and nothing else carries one.
    let mut carried: Vec<(String, String)> = Vec::new();
    for key in ["blocks", "buildings"] {
        for thing in city[key].as_array().unwrap() {
            if let Some(change) = thing["change"].as_str() {
                carried.push((
                    thing["address"].as_str().unwrap().to_string(),
                    change.to_string(),
                ));
            }
        }
    }
    let mut listed: Vec<(String, String)> = items
        .iter()
        .map(|i| {
            (
                i["address"].as_str().unwrap().to_string(),
                i["change"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    carried.sort();
    listed.sort();
    assert_eq!(carried, listed);
    assert_eq!(city["files_not_read"], changed["files_not_read"]);
    assert!(city.get("base").is_none());
}

#[test]
fn the_description_says_what_was_given() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let city = city_json(&h, &["HEAD~1", "HEAD"]);
    assert_eq!(city["from_given"], "HEAD~1");
    assert_eq!(city["to_given"], "HEAD");
    assert_eq!(city["from"], a.as_str());
    assert_eq!(city["to"], b.as_str());
    let at_folder = city_json(&h, &[]);
    assert_eq!(at_folder["from_given"], "HEAD");
    assert_eq!(at_folder["to_given"], "WORKTREE");
    assert_eq!(at_folder["to"], "WORKTREE");
}

/// With the store in the working folder, what the engine makes there for a tree (an
/// export, a scratch directory) is not read: not added, not among the files not read;
/// a directory of the same look that the engine never names so is read.
#[test]
fn what_the_engine_made_for_a_tree_is_not_read() {
    let h = history();
    let store = h.r.path().join("data").join("s.db");
    let tree = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
    h.write(
        &format!("data/export-{tree}/m.py"),
        "def exported_copy():\n    return 1\n",
    )
    .write(
        &format!("data/scratch-edited-{tree}/m.py"),
        "def scratch_copy():\n    return 2\n",
    )
    .write("data/export-notes/m.py", "def kept_note():\n    return 3\n");
    let out = run_in(&store, &h.r, &["city", "--json"], 0);
    let city = json_of(&out.stdout);
    let added: Vec<&str> = city["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["change"] == "added")
        .map(|i| i["address"].as_str().unwrap())
        .collect();
    assert!(
        added.contains(&"data/export-notes/m.py:kept_note"),
        "{added:?}"
    );
    for said in [&out.stdout, &out.stderr] {
        assert!(!said.contains(&format!("export-{tree}")), "{said}");
        assert!(!said.contains("scratch-edited-"), "{said}");
        assert!(!said.contains("exported_copy"), "{said}");
        assert!(!said.contains("scratch_copy"), "{said}");
    }
}

#[test]
fn the_same_bytes_twice_and_with_one_thread() {
    let h = history();
    let args = ["city", &h.c[0], &h.c[1], "--json"];
    let first = h.run(&args).stdout;
    let second = h.run(&args).stdout;
    let one = run_in(&h.store(), &h.r, &args, 0).stdout;
    assert_eq!(first, second);
    assert_eq!(first, one);
    let threaded = common::run_in_env(
        &h.store(),
        &h.r,
        &args,
        0,
        &[("RAYON_NUM_THREADS", "1".into())],
    )
    .stdout;
    assert_eq!(first, threaded);
}

#[test]
fn it_writes_two_files_beside_the_store() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let out = h.run(&["city", a, b]);
    let dir = h.store().parent().unwrap().join("city");
    let shown = |name: &str| dir.join(name).display().to_string();
    assert_eq!(
        out.stdout,
        format!(
            "wrote {}\nwrote {}\n",
            shown("city.html"),
            shown("city.json")
        )
    );
    assert_eq!(names(&dir), two_files());
    let bytes = h.run(&["city", a, b, "--json"]).stdout;
    assert_eq!(
        std::fs::read_to_string(dir.join("city.json")).unwrap(),
        bytes
    );
    assert_eq!(h.r.git(&["status", "--porcelain"]), "");
}

#[test]
fn out_names_the_directory() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let target = tempfile::tempdir().unwrap();
    let dir = target.path().join("made").join("here");
    h.run(&["city", a, b, "--out", dir.to_str().unwrap()]);
    assert_eq!(names(&dir), two_files());
    assert!(!h.store().parent().unwrap().join("city").exists());
    assert_eq!(names(target.path()), BTreeSet::from(["made".to_string()]));
    assert_eq!(h.r.git(&["status", "--porcelain"]), "");
}

#[test]
fn the_page_carries_the_description() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    h.run(&["city", a, b]);
    let dir = h.store().parent().unwrap().join("city");
    let page = std::fs::read_to_string(dir.join("city.html")).unwrap();
    let json = json_of(&std::fs::read_to_string(dir.join("city.json")).unwrap());
    assert_eq!(read_back(&page), json);
    for banned in ["http:", "https:", "src=", "fetch("] {
        assert!(!page.contains(banned), "the page holds {banned}");
    }
}

#[test]
fn no_revision_is_the_working_folder() {
    let h = history();
    h.write(
        "src/a.py",
        format!("{PY_KEEP}\n\n{PY_EDIT}\n\ndef added_later(n):\n    return n * 99 + 1\n"),
    );
    let city = city_json(&h, &[]);
    let changed = changed_json(&h, &[]);
    assert_eq!(city["to"], "WORKTREE");
    assert_eq!(city["from"], h.c[1]);
    for key in ["base", "held", "broken"] {
        assert_eq!(city[key], changed[key], "{key}");
    }
    assert_eq!(city["base"], h.c[1]);
    assert_eq!(city["changes"], changed["answer"]);
    assert!(
        city["changes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["address"] == "src/a.py:added_later" && i["change"] == "added")
    );
}

#[test]
fn a_path_narrows_as_changed_does() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let city = city_json(&h, &[a, b, "src"]);
    let changed = changed_json(&h, &[a, b, "src"]);
    assert_eq!(city["changes"], changed["answer"]);
    assert_eq!(city["within"], "src");
    assert_eq!(city["within"], changed["within"]);
    // `src` holds three files at both ends.
    assert_eq!(city["files"], 3);
    for thing in city["blocks"].as_array().unwrap() {
        assert!(
            !thing["path"].as_str().unwrap().starts_with("tests"),
            "{thing}"
        );
    }
    for thing in city["buildings"].as_array().unwrap() {
        assert!(
            !thing["address"].as_str().unwrap().starts_with("tests"),
            "{thing}"
        );
    }
    for d in city["districts"].as_array().unwrap() {
        assert!(!d["path"].as_str().unwrap().starts_with("tests"), "{d}");
    }
    let whole = city_json(&h, &[a, b]);
    assert!(whole["within"].is_null());
    assert_ne!(whole["changes"], city["changes"]);
}

#[test]
fn a_move_across_the_edge_of_the_path() {
    let mut h = History::new();
    let moved = "def mover(rows):\n    out = {}\n    for key, val in rows:\n        out.setdefault(key, []).append(val)\n    return {k: sorted(v) for k, v in out.items()}\n";
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{moved}"))
        .write("src/a.py", PY_EDIT);
    h.commit("one");
    h.write("tests/t.py", PY_KEEP)
        .write("src/a.py", format!("{PY_EDIT}\n\n{moved}"));
    h.commit("two");
    let (a, b) = (&h.c[0], &h.c[1]);
    let city = city_json(&h, &[a, b, "src"]);
    let changed = changed_json(&h, &[a, b, "src"]);
    assert_eq!(city["changes"], changed["answer"]);
    let item = city["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["address"] == "src/a.py:mover")
        .unwrap_or_else(|| panic!("{city}"));
    assert_eq!(item["from"], "tests/t.py:mover");
    let present = city["buildings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["address"] == "src/a.py:mover" && t["drawn"] == "present")
        .unwrap_or_else(|| panic!("{city}"));
    assert_eq!(present["change"], item["change"]);
    let outline = city["buildings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["address"] == "tests/t.py:mover")
        .unwrap_or_else(|| panic!("{city}"));
    assert_eq!(outline["drawn"], "was");
    assert_eq!(outline["now"], "src/a.py:mover");
    // The item's address is under the path: the one file `src/a.py` is read.
    assert_eq!(city["files"], 1);
    // Seen from `tests` the item is there by its `from`, and its address is in `src/a.py`,
    // which the path does not hold: that file is one more.
    let from_tests = city_json(&h, &[a, b, "tests"]);
    assert_eq!(from_tests["within"], "tests");
    assert_eq!(from_tests["files"], 2);
}

#[test]
fn a_path_that_matches_nothing() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let (expected, code) =
        common::run_in_env_any(&h.store(), &h.r, &["changed", a, b, "nowhere"], &[]);
    let (out, city_code) =
        common::run_in_env_any(&h.store(), &h.r, &["city", a, b, "nowhere"], &[]);
    assert_eq!(code, 2);
    assert_eq!(city_code, 2);
    // The same message; the line of indexing progress before it is not part of it.
    assert_eq!(out.stderr.lines().last(), expected.stderr.lines().last());
    assert_eq!(out.stdout, "");
    assert!(!h.store().parent().unwrap().join("city").exists());
}

#[test]
fn a_name_that_could_break_the_page() {
    let paths = ["src/g.rs", "a</script>.py"];
    for made in common::ways_to_make("a_name_that_could_break_the_page", &paths) {
        eprintln!("the commits made {made:?}");
        let mut h = History::new();
        let generic = |n: u32| {
            format!(
                "pub struct Holder<T> {{\n    pub inner: T,\n}}\n\nimpl<T: Clone> Holder<T> {{\n    pub fn get(&self) -> T {{\n        let copy = self.inner.clone();\n        let _ = {n};\n        copy\n    }}\n}}\n"
            )
        };
        h.r.put(made, "src/g.rs", generic(1))
            .put(made, "a</script>.py", PY_EDIT);
        h.record(h.r.commit_made(made, "one"));
        h.r.put(made, "src/g.rs", generic(2))
            .put(made, "a</script>.py", PY_EDIT_2);
        h.record(h.r.commit_made(made, "two"));
        let (a, b) = (&h.c[0], &h.c[1]);
        let city = city_json(&h, &[a, b]);
        let addresses: Vec<&str> = city["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["address"].as_str().unwrap())
            .collect();
        assert!(
            addresses.iter().any(|a| a.contains('<') && a.contains('>')),
            "{addresses:?}"
        );
        assert!(
            addresses.iter().any(|a| a.contains("</script>")),
            "{addresses:?}"
        );
        h.run(&["city", a, b]);
        let dir = h.store().parent().unwrap().join("city");
        let page = std::fs::read_to_string(dir.join("city.html")).unwrap();
        assert_eq!(read_back(&page), city);
        assert_eq!(
            page.matches("</script>").count(),
            page.matches("<script").count()
        );
    }
}

#[test]
fn worktree_first_is_refused() {
    let h = history();
    let (expected, code) =
        common::run_in_env_any(&h.store(), &h.r, &["changed", "WORKTREE", "HEAD"], &[]);
    let (out, city_code) =
        common::run_in_env_any(&h.store(), &h.r, &["city", "WORKTREE", "HEAD"], &[]);
    assert_eq!(code, 1);
    assert_eq!(city_code, 1);
    assert_eq!(out.stderr, expected.stderr);
    assert_eq!(out.stdout, "");
}

// ---- the code ----

const NO_CODE_NOTE: &str = "The code was left out (--no-code).";

/// The text of the lines of `entry` that have a number at `end` (`a` or `b`), joined by
/// line feeds; `None` when no line has one.
fn joined(entry: &Value, end: &str) -> Option<String> {
    let lines: Vec<&str> = entry["lines"]
        .as_array()
        .unwrap_or_else(|| panic!("no lines: {entry}"))
        .iter()
        .filter(|line| line.get(end).is_some())
        .map(|line| line["text"].as_str().unwrap())
        .collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// A text as its lines read: with no final line feed.
fn text(s: &str) -> String {
    s.strip_suffix('\n').unwrap_or(s).to_string()
}

fn first_line(s: &str) -> &str {
    s.lines().next().unwrap()
}

/// The entry of `code` for the first item at `address`.
fn code_at<'v>(city: &'v Value, address: &str) -> &'v Value {
    let at = city["changes"]
        .as_array()
        .unwrap()
        .iter()
        .position(|i| i["address"] == address)
        .unwrap_or_else(|| panic!("no item at {address}: {}", city["changes"]));
    &city["code"][at]
}

fn strings_of(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap_or_else(|| panic!("not a list: {list}"))
        .iter()
        .map(|s| s.as_str().unwrap().to_string())
        .collect()
}

/// The lines of the bodies the history holds, but for a lone bracket, which a page may
/// hold by chance.
fn body_lines() -> Vec<&'static str> {
    [
        PY_KEEP,
        PY_EDIT,
        PY_EDIT_2,
        PY_GONE,
        PY_NEW,
        PY_RENAME_ME,
        PY_FIRST,
        PY_SECOND,
        RS_ONE,
        RS_TWO,
        RS_THREE,
    ]
    .iter()
    .flat_map(|source| source.lines().skip(1))
    .map(str::trim)
    .filter(|line| line.len() > 1)
    .collect()
}

#[test]
fn the_code_of_each_change_is_carried() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let city = city_json(&h, &[a, b]);
    let changes = city["changes"].as_array().unwrap();
    let code = city["code"]
        .as_array()
        .unwrap_or_else(|| panic!("no code: {city}"));
    assert_eq!(code.len(), changes.len());
    // By hand, from what the test committed: the text at the first commit and at the
    // second of the first item of each kind. The module's own lines are the first line
    // of each function it holds, and the lines between them.
    let renamed = PY_RENAME_ME.replace("rename_me", "renamed");
    let lib_b = format!(
        "{}\n\n{}\n\n{}",
        first_line(RS_TWO),
        first_line(RS_ONE),
        first_line(RS_THREE)
    );
    let expected: [(&str, &str, Option<String>, Option<String>); 5] = [
        ("added", "src/a.py:brand_new", None, Some(text(PY_NEW))),
        ("removed", "src/a.py:gone", Some(text(PY_GONE)), None),
        (
            "body_changed",
            "src/a.py:edit_me",
            Some(text(PY_EDIT)),
            Some(text(PY_EDIT_2)),
        ),
        ("moved", "src/a.py:renamed", None, Some(text(&renamed))),
        ("reordered", "src/lib.rs", None, Some(lib_b)),
    ];
    let kinds: BTreeSet<&str> = changes
        .iter()
        .map(|i| i["change"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        expected.iter().map(|e| e.0).collect::<BTreeSet<&str>>()
    );
    for (kind, address, at_a, at_b) in expected {
        let first = changes.iter().find(|i| i["change"] == kind).unwrap();
        assert_eq!(first["address"], address, "the first {kind}");
        let entry = code_at(&city, address);
        assert_eq!(joined(entry, "a"), at_a, "{address} at the first commit");
        assert_eq!(joined(entry, "b"), at_b, "{address} at the second commit");
    }
}

#[test]
fn no_code_leaves_the_code_out() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let mut with = city_json(&h, &[a, b]);
    let mut without = city_json(&h, &[a, b, "--no-code"]);
    assert!(with.get("code").is_some());
    assert!(without.get("code").is_none(), "{without}");
    let notes = strings_of(&without["notes"]);
    assert_eq!(notes.last().map(String::as_str), Some(NO_CODE_NOTE));
    assert!(!strings_of(&with["notes"]).contains(&NO_CODE_NOTE.to_string()));
    with.as_object_mut().unwrap().remove("code");
    without["notes"].as_array_mut().unwrap().pop();
    assert_eq!(with, without);

    let dir = h.tools().join("pages");
    let page_of = |args: &[&str]| {
        let mut all = vec!["city", a, b, "--out", dir.to_str().unwrap()];
        all.extend_from_slice(args);
        h.run(&all);
        std::fs::read_to_string(dir.join("city.html")).unwrap()
    };
    let lines = body_lines();
    // The page with the code holds them: the test can see them.
    let full = page_of(&[]);
    assert!(lines.iter().any(|line| full.contains(line)));
    let page = page_of(&["--no-code"]);
    for line in lines {
        assert!(!page.contains(line), "the page holds {line}");
    }
}

#[test]
fn over_the_limit_fails_and_writes_nothing() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let city = city_json(&h, &[a, b]);
    let size: usize = city["code"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|entry| entry["lines"].as_array().unwrap())
        .map(|line| line["text"].as_str().unwrap().len())
        .sum();
    assert!(size > 1);
    let said = format!(
        "leyline: the code of this change is {size} bytes, over the limit of 1: --code-limit BYTES allows more, --no-code leaves the code out\n"
    );
    for args in [
        &["city", a, b, "--code-limit", "1"][..],
        &["city", a, b, "--code-limit", "1", "--json"],
    ] {
        let (out, code) = common::run_in_env_any(&h.store(), &h.r, args, &[]);
        assert_eq!(code, 1, "{args:?}");
        assert!(out.stderr.ends_with(&said), "{}", out.stderr);
        assert_eq!(out.stdout, "", "{args:?}");
        assert!(!h.store().parent().unwrap().join("city").exists());
    }
    // At the size itself it is not over.
    city_json(&h, &[a, b, "--code-limit", &size.to_string()]);
}

#[test]
fn no_code_and_a_limit_conflict() {
    let h = history();
    let (a, b) = (&h.c[0], &h.c[1]);
    let (out, code) = common::run_in_env_any(
        &h.store(),
        &h.r,
        &["city", a, b, "--no-code", "--code-limit", "5"],
        &[],
    );
    assert_eq!(code, 2, "{}", out.stderr);
    assert!(out.stderr.contains("--no-code"), "{}", out.stderr);
    assert!(out.stderr.contains("--code-limit"), "{}", out.stderr);
    assert_eq!(out.stdout, "");
    // A limit is a whole number of 1 or more.
    for limit in ["0", "x"] {
        let args = ["city", a, b, "--code-limit", limit];
        let (_, code) = common::run_in_env_any(&h.store(), &h.r, &args, &[]);
        assert_eq!(code, 2, "{limit}");
    }
}

#[test]
fn the_folder_s_code_is_what_was_read() {
    let h = history();
    // An edited file: its edited lines at `B`.
    let edited = "def edit_me(a, b):\n    total = a - b\n    return total * 4\n";
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{edited}"));
    let city = city_json(&h, &[]);
    let entry = code_at(&city, "tests/t.py:edit_me");
    assert_eq!(joined(entry, "b"), Some(text(edited)));
    assert_eq!(joined(entry, "a"), Some(text(PY_EDIT_2)));

    // A held file: its definitions are the last commit's, and so is their text.
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_EDIT_2}"));
    h.write(
        "src/a.py",
        format!("{PY_KEEP}\n\ndef edit_me(a, b):\n    return (a + b\n"),
    );
    let city = city_json(&h, &[&h.c[0], "WORKTREE"]);
    assert_eq!(city["held"], serde_json::json!(["src/a.py"]), "{city}");
    let entry = code_at(&city, "src/a.py:edit_me");
    assert_eq!(joined(entry, "b"), Some(text(PY_EDIT_2)));
    assert_eq!(joined(entry, "a"), Some(text(PY_EDIT)));
}

#[test]
fn bytes_that_are_not_text_are_replaced() {
    let mut h = History::new();
    h.write("s.py", "def f():\n    return \"ab\"\n");
    h.commit("one");
    h.write("s.py", b"def f():\n    return \"a\xffb\"\n");
    h.commit("two");
    let (a, b) = (&h.c[0], &h.c[1]);
    let city = city_json(&h, &[a, b]);
    let changes = city["changes"].as_array().unwrap();
    let at = changes
        .iter()
        .position(|i| i["address"] == "s.py:f" && i["change"] == "body_changed")
        .unwrap_or_else(|| panic!("{city}"));
    assert_eq!(
        joined(&city["code"][at], "b"),
        Some("def f():\n    return \"a\u{FFFD}b\"".to_string())
    );
    h.run(&["city", a, b]);
}

/// What the change reaches: `--deps`, with the fake indexer. A package of `a.py` `f`,
/// `b.py` `g` calling `f`, and `c.py` `h` calling `g`.
mod reach {
    use std::path::{Path, PathBuf};

    use serde_json::{Value, json};
    use sorcerer_leyline_deps::testing::{At, FakeIndex};

    use super::{common, json_of, names, two_files};
    use common::{History, after_progress};

    const A: &str = "def f():\n    return 1\n";
    const A_EDITED: &str = "def f():\n    y = 3\n    return 1 + y\n";
    const B: &str = "from a import f\n\n\ndef g():\n    return f()\n";
    const B_IMPORTS: &str = "from a import f\nimport os\n\n\ndef g():\n    return f()\n";
    const C: &str = "from b import g\n\n\ndef h():\n    return g()\n";
    const HASKELL: &str = "module A where\n\nk :: Int\nk = 1\n";

    fn python() -> &'static sorcerer_leyline_lang::Language {
        sorcerer_leyline_lang::by_name("python").expect("python is registered")
    }

    /// The index of `files`: `g`'s `f` refers to `a.py:f` and `h`'s `g` to `b.py:g`.
    fn index(files: &[(&str, &str)]) -> Vec<u8> {
        let sources: Vec<(&str, &str)> = files
            .iter()
            .copied()
            .filter(|(path, _)| path.ends_with(".py"))
            .collect();
        FakeIndex::new(python(), &sources)
            .refer(At("b.py", "f", 2), "a.py:f")
            .refer(At("c.py", "g", 2), "b.py:g")
            .scip()
    }

    fn commit(h: &mut History, key: &str, files: &[(&str, &str)]) {
        for (path, text) in files {
            h.write(path, text);
        }
        h.fake(key, index(files));
        h.commit(key);
    }

    /// The package, then `f`'s body edited; `extra` files are in both commits.
    fn history_with(extra: &[(&str, &str)]) -> History {
        let mut h = History::new();
        let at = |a: &'static str| [&[("a.py", a), ("b.py", B), ("c.py", C)][..], extra].concat();
        commit(&mut h, "one", &at(A));
        commit(&mut h, "two", &at(A_EDITED));
        h
    }

    fn two_commits() -> History {
        history_with(&[])
    }

    /// The package at one commit.
    fn one_commit() -> History {
        let mut h = History::new();
        commit(&mut h, "one", &[("a.py", A), ("b.py", B), ("c.py", C)]);
        h
    }

    fn city(h: &History, args: &[&str]) -> Value {
        let mut all = vec!["city"];
        all.extend_from_slice(args);
        all.push("--json");
        json_of(&h.run_fake(&all, 0).stdout)
    }

    fn diff(h: &History, args: &[&str]) -> Value {
        let mut all = vec!["diff"];
        all.extend_from_slice(args);
        all.push("--json");
        json_of(&h.run_fake(&all, 0).stdout)
    }

    fn addresses(list: &Value) -> Vec<String> {
        list.as_array()
            .unwrap_or_else(|| panic!("not a list: {list}"))
            .iter()
            .map(|d| d["address"].as_str().unwrap().to_string())
            .collect()
    }

    /// The addresses under each cause of `diff`'s `through_dependency`, cause by cause.
    fn diff_causes(through: &Value) -> Vec<(String, Vec<String>)> {
        through["causes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["cause"].as_str().unwrap().to_string(),
                    addresses(&c["definitions"]),
                )
            })
            .collect()
    }

    /// The same of the city's `reach`.
    fn city_causes(reach: &Value) -> Vec<(String, Vec<String>)> {
        reach["causes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let found = c["definitions"].as_array().unwrap();
                (
                    c["cause"].as_str().unwrap().to_string(),
                    found
                        .iter()
                        .map(|d| d.as_str().unwrap().to_string())
                        .collect(),
                )
            })
            .collect()
    }

    fn strings(list: &Value) -> Vec<String> {
        list.as_array()
            .unwrap_or_else(|| panic!("not a list: {list}"))
            .iter()
            .map(|s| s.as_str().unwrap().to_string())
            .collect()
    }

    #[test]
    fn what_is_lit_is_what_diff_lists() {
        let h = two_commits();
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        let through = diff(&h, &["HEAD~1", "HEAD"])["through_dependency"].clone();
        let reach = &v["reach"];
        assert_eq!(reach["basis"], "meaning");
        // By hand: `f` is edited, `g` calls it and `h` calls `g`.
        assert_eq!(
            city_causes(reach),
            [(
                "a.py:f".to_string(),
                vec!["b.py:g".to_string(), "c.py:h".to_string()]
            )]
        );
        assert_eq!(reach["total"], 2);
        assert_eq!(reach["elsewhere"], 0);
        assert_eq!(city_causes(reach), diff_causes(&through));
        assert_eq!(
            strings(&reach["unattributed"]),
            addresses(&through["unattributed"])
        );
        assert_eq!(reach["total"], through["total"]);
        assert_eq!(reach["cannot_speak_for"], json!([]));
        assert_eq!(reach["inputs_changed"], json!([]));
        assert_eq!(reach["not_known"], json!([]));
        let languages = reach["languages"].as_array().unwrap();
        assert_eq!(languages.len(), 1, "{reach}");
        assert_eq!(languages[0]["language"], "python");
        assert_eq!(languages[0]["status"], "ok");
        assert_eq!(languages[0]["not_covered"], json!([]));
        for block in v["blocks"].as_array().unwrap() {
            assert_eq!(block["reach"], "known", "{block}");
        }
    }

    /// The addresses `diff` marks `direct` under each cause, cause by cause.
    fn diff_direct(through: &Value) -> Vec<(String, Vec<String>)> {
        through["causes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                let direct = c["definitions"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|d| d["direct"].as_bool().unwrap())
                    .map(|d| d["address"].as_str().unwrap().to_string())
                    .collect();
                (c["cause"].as_str().unwrap().to_string(), direct)
            })
            .collect()
    }

    /// The `direct` of each cause of the city's `reach`.
    fn city_direct(reach: &Value) -> Vec<(String, Vec<String>)> {
        reach["causes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["cause"].as_str().unwrap().to_string(),
                    strings(&c["direct"]),
                )
            })
            .collect()
    }

    #[test]
    fn direct_users_come_from_diff() {
        // By hand: `g` calls `f` itself; `h` reaches it through `g`.
        let expected = [("a.py:f".to_string(), vec!["b.py:g".to_string()])];
        let h = two_commits();
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        let through = diff(&h, &["HEAD~1", "HEAD"])["through_dependency"].clone();
        assert_eq!(city_direct(&v["reach"]), expected);
        assert_eq!(city_direct(&v["reach"]), diff_direct(&through));
        assert_eq!(v["reach"]["causes"][0]["direct_elsewhere"], 0);

        // At the folder, from the folder's answer.
        let h = one_commit();
        h.write("a.py", A_EDITED);
        let v = city(&h, &["--deps"]);
        let through = diff(&h, &["HEAD", "WORKTREE"])["through_dependency"].clone();
        assert_eq!(city_direct(&v["reach"]), expected);
        assert_eq!(city_direct(&v["reach"]), diff_direct(&through));
    }

    #[test]
    fn without_the_option_nothing_is_asked() {
        let h = two_commits();
        let v = city(&h, &["HEAD~1", "HEAD"]);
        assert_eq!(v["reach"], Value::Null);
        for block in v["blocks"].as_array().unwrap() {
            assert_eq!(block["reach"], Value::Null);
        }
        assert_eq!(h.fake_runs(), 0);
        let sentences = strings(&v["sentences"]);
        assert!(
            sentences
                .iter()
                .all(|s| !s.contains("what changed, directly")),
            "{sentences:?}"
        );
    }

    #[test]
    fn a_language_with_no_indexer_is_not_known() {
        let h = history_with(&[("A.hs", HASKELL)]);
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        let reaches: Vec<(String, Value)> = v["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| (b["path"].as_str().unwrap().to_string(), b["reach"].clone()))
            .collect();
        assert!(
            reaches.contains(&("A.hs".to_string(), json!("not_known"))),
            "{reaches:?}"
        );
        assert!(
            reaches.contains(&("a.py".to_string(), json!("known"))),
            "{reaches:?}"
        );
        assert_eq!(v["reach"]["not_known"], json!(["A.hs"]));
        let entry = v["reach"]["languages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["language"] == "haskell")
            .unwrap_or_else(|| panic!("no entry for the language: {}", v["reach"]));
        assert_eq!(entry["status"], "none");
        assert!(
            strings(&v["sentences"])
                .contains(&"For 1 file the engine cannot tell what uses it.".to_string())
        );
        assert_eq!(
            strings(&v["notes"]),
            [
                "haskell: what uses these files is not known (no indexer for this language).",
                "python: 2 of 4 names could not be followed to a definition here. A use made through one of them is not counted.",
            ]
        );
    }

    #[test]
    fn no_dependency_half_for_any_language_says_nothing_of_users() {
        // Only files of a language with no indexer; `two` calls `one`, `one` is edited.
        let mut h = History::new();
        h.write(
            "A.hs",
            "module A where\n\none :: Int\none = 1\n\ntwo :: Int\ntwo = one + 1\n",
        );
        h.commit("one");
        h.write(
            "A.hs",
            "module A where\n\none :: Int\none = 1 + 2 * 3\n\ntwo :: Int\ntwo = one + 1\n",
        );
        h.commit("two");
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        let reach = &v["reach"];
        assert_eq!(reach["total"], 0, "{reach}");
        assert_eq!(reach["not_known"], json!(["A.hs"]));
        assert_eq!(reach["languages"][0]["status"], "none");
        let told = strings(&v["sentences"]);
        assert!(
            told.contains(&"For 1 file the engine cannot tell what uses it.".to_string()),
            "{told:?}"
        );
        assert!(
            told.iter()
                .all(|s| !s.contains("what changed, directly") && !s.contains("uses what changed")),
            "{told:?}"
        );
        assert!(
            told.iter()
                .all(|s| !s.contains("found no other definition")),
            "{told:?}"
        );
    }

    fn bytes_of(dir: &Path) -> Vec<Vec<u8>> {
        ["city.html", "city.json"]
            .iter()
            .map(|name| std::fs::read(dir.join(name)).unwrap())
            .collect()
    }

    /// The first line of what a failure says after the progress lines.
    fn first_line(stderr_after_progress: &str) -> String {
        stderr_after_progress.lines().next().unwrap().to_string()
    }

    #[test]
    fn the_half_that_cannot_be_had_fails_and_writes_nothing() {
        let h = two_commits();
        let out: PathBuf = h.tools().join("kept");
        let dir = out.to_str().unwrap();
        // An earlier run, with no dependency half asked, leaves its two files.
        h.run_fake(&["city", "HEAD~1", "HEAD", "--out", dir], 0);
        assert_eq!(names(&out), two_files());
        let before = bytes_of(&out);

        let failing = h.failing("cannot read the project");
        let said = h.run_with(
            &failing,
            &["city", "HEAD~1", "HEAD", "--deps", "--out", dir],
            1,
        );
        assert_eq!(said.stdout, "");
        let lines = after_progress(&said);
        assert!(
            lines
                .to_lowercase()
                .trim_end()
                .ends_with("leave out --deps."),
            "{lines}"
        );
        assert_eq!(bytes_of(&out), before);
        assert_eq!(names(&out), two_files());

        // `diff` fails the same way for the same failure.
        let other = two_commits();
        let failing = other.failing("cannot read the project");
        let expected = other.run_with(&failing, &["diff", "HEAD~1", "HEAD"], 1);
        assert_eq!(
            first_line(&lines),
            first_line(&after_progress(&expected)),
            "{}",
            said.stderr
        );

        // A new directory is not made, and nothing is written on stdout.
        let fresh = h.tools().join("fresh");
        let again = h.run_with(
            &failing,
            &[
                "city",
                "HEAD~1",
                "HEAD",
                "--deps",
                "--out",
                fresh.to_str().unwrap(),
            ],
            1,
        );
        assert_eq!(again.stdout, "");
        assert!(!fresh.exists());
        let json = h.run_with(&failing, &["city", "HEAD~1", "HEAD", "--deps", "--json"], 1);
        assert_eq!(json.stdout, "");
    }

    #[test]
    fn at_the_folder_it_draws_the_folders_answer() {
        let h = one_commit();
        h.write("a.py", A_EDITED);
        h.write("b.py", B_IMPORTS);
        let v = city(&h, &["--deps"]);
        let through = diff(&h, &["HEAD", "WORKTREE"]);
        let (reach, answer) = (&v["reach"], &through["through_dependency"]);
        assert_eq!(reach["basis"], "uses_at_head");
        // By hand: `g` is edited by its imports and cannot be spoken for, so `f`'s
        // edit does not go past it; `h` is reached from apart.
        assert_eq!(reach["causes"], json!([]));
        assert_eq!(reach["unattributed"], json!(["c.py:h"]));
        assert_eq!(reach["cannot_speak_for"], json!(["b.py:g"]));
        assert_eq!(reach["total"], 1);
        assert_eq!(city_causes(reach), diff_causes(answer));
        assert_eq!(
            strings(&reach["unattributed"]),
            addresses(&answer["unattributed"])
        );
        assert_eq!(reach["cannot_speak_for"], answer["cannot_speak_for"]);
        assert_eq!(reach["inputs_changed"], through["inputs_changed"]);
        assert!(reach["inputs_changed"].is_array());
        assert_eq!(reach["languages"][0]["status"], "head");
        assert_eq!(
            strings(&v["notes"]),
            [
                "python: uses are followed as they stood at the last commit, not in the edited files."
            ]
        );
        assert!(
            strings(&v["sentences"]).contains(
                &"For 1 definition edited here the engine cannot tell what it now uses."
                    .to_string()
            ),
            "{}",
            v["sentences"]
        );

        // `f` alone, and its users follow.
        h.write("b.py", B);
        let v = city(&h, &["--deps"]);
        let through = diff(&h, &["HEAD", "WORKTREE"]);
        assert_eq!(
            city_causes(&v["reach"]),
            [(
                "a.py:f".to_string(),
                vec!["b.py:g".to_string(), "c.py:h".to_string()]
            )]
        );
        assert_eq!(
            city_causes(&v["reach"]),
            diff_causes(&through["through_dependency"])
        );
        assert_eq!(v["reach"]["total"], through["through_dependency"]["total"]);
    }

    #[test]
    fn at_the_folder_a_missing_half_fails() {
        let h = one_commit();
        h.write("a.py", A_EDITED);
        let failing = h.failing("cannot read the project");
        let out = h.run_with(&failing, &["city", "--deps", "--json"], 1);
        assert_eq!(out.stdout, "");
        let lines = after_progress(&out);
        assert!(
            lines.lines().next().unwrap().contains(" at HEAD: "),
            "{lines}"
        );
        let beside = h.store().parent().unwrap().join("city");
        let into = h.tools().join("nowhere");
        let out = h.run_with(
            &failing,
            &["city", "--deps", "--out", into.to_str().unwrap()],
            1,
        );
        assert_eq!(out.stdout, "");
        assert!(!into.exists());
        assert!(!beside.exists());
    }

    #[test]
    fn from_another_revision_to_the_folder_is_refused() {
        let h = two_commits();
        h.write("a.py", format!("{A_EDITED}\n\ndef more():\n    return 2\n"));
        let out = h.run_fake(&["city", "HEAD~1", "WORKTREE", "--deps"], 1);
        assert_eq!(
            out.stderr,
            "leyline: --deps at the working folder is answered only from HEAD\n"
        );
        assert_eq!(out.stdout, "");
        assert_eq!(h.fake_runs(), 0);
        assert!(!h.store().parent().unwrap().join("city").exists());
        // From HEAD, and with no `--deps` from anywhere, it is answered.
        h.run_fake(&["city", "HEAD", "WORKTREE", "--deps", "--json"], 0);
        h.run_fake(&["city", "HEAD~1", "WORKTREE", "--json"], 0);
    }

    #[test]
    fn the_sentence_counts_what_is_lit() {
        let h = two_commits();
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        let total = diff(&h, &["HEAD~1", "HEAD"])["through_dependency"]["total"]
            .as_u64()
            .unwrap();
        assert_eq!(total, 2);
        let said = strings(&v["sentences"]);
        let sentence = said
            .iter()
            .find(|s| s.ends_with("use what changed, directly or through others."))
            .unwrap_or_else(|| panic!("{said:?}"));
        assert_eq!(
            sentence,
            &format!("{total} other definitions use what changed, directly or through others.")
        );
    }
}

#[test]
fn a_renamed_file_is_counted_once() {
    let mut h = History::new();
    h.write("src/old.py", PY_EDIT)
        .write("src/other.py", PY_KEEP);
    h.commit("one");
    h.r.mv("src/old.py", "src/new.py");
    h.commit("two");
    let city = city_json(&h, &[&h.c[0], &h.c[1]]);
    assert_eq!(city["files"], 2);
    let first = city["sentences"][0].as_str().unwrap();
    assert!(first.ends_with("in 1 of 2 files."), "{first}");
}

#[test]
fn one_file_is_the_only_file() {
    let mut h = History::new();
    h.write("a.py", PY_EDIT);
    h.commit("one");
    h.write("a.py", PY_EDIT_2);
    h.commit("two");
    let city = city_json(&h, &[&h.c[0], &h.c[1]]);
    assert_eq!(city["files"], 1);
    assert_eq!(
        city["sentences"][0],
        "1 definition (a function, a class or the like) differs, in the only file."
    );
}

/// The lines between definitions of the later commit: `--deps`, with the fake indexer.
mod lines {
    use serde_json::{Value, json};
    use sorcerer_leyline_deps::testing::{At, FakeIndex};

    use super::{common, json_of};
    use common::{History, RS_ONE};

    const A: &str = "class Base:\n    def __init__(self):\n        pass\n\n\
                     def f():\n    return 1\n";
    /// `a.py` with `return 2` added to `f`.
    const A_EDITED: &str = "class Base:\n    def __init__(self):\n        pass\n\n\
                            def f():\n    return 1\n    return 2\n";
    const B: &str = "from a import Base, f\n\n\
                     class Sub(Base):\n    def run(self):\n        f()\n        return f\n\n\
                     def make():\n    g()\n    return Base()\n";
    /// `b.py` whose `make` no longer calls `Base`.
    const B_NO_BASE: &str = "from a import Base, f\n\n\
                             class Sub(Base):\n    def run(self):\n        f()\n        return f\n\n\
                             def make():\n    g()\n    return 2\n";

    fn python() -> &'static sorcerer_leyline_lang::Language {
        sorcerer_leyline_lang::by_name("python").expect("python is registered")
    }

    /// The index of the tree "Kinds" with `a` and `b` the texts of its two files; with
    /// `base_called`, the `Base` of `return Base()` refers to `a.py:Base`.
    fn kinds_index(a: &str, b: &str, base_called: bool) -> Vec<u8> {
        let fake = FakeIndex::new(python(), &[("a.py", a), ("b.py", b)])
            .module(At("b.py", "a", 1), "a")
            .refer(At("b.py", "Base", 1), "a.py:Base")
            .refer(At("b.py", "f", 1), "a.py:f")
            .refer(At("b.py", "Base", 2), "a.py:Base")
            .refer(At("b.py", "f", 2), "a.py:f")
            .refer(At("b.py", "f", 3), "a.py:f")
            .local(At("a.py", "self", 1), 1)
            .local(At("b.py", "self", 1), 1);
        let fake = if base_called {
            fake.refer(At("b.py", "Base", 3), "a.py:Base")
        } else {
            fake
        };
        fake.scip()
    }

    /// `files` written and committed as `key`, the fake indexer giving `index`.
    fn commit(h: &mut History, key: &str, files: &[(&str, &str)], index: Vec<u8>) {
        for (path, text) in files {
            h.write(path, text);
        }
        h.fake(key, index);
        h.commit(key);
    }

    /// The tree "Kinds", then `return 2` added to `f`; `extra` files are in both commits.
    fn kinds_with(extra: &[(&str, &str)]) -> History {
        let mut h = History::new();
        let one = [&[("a.py", A), ("b.py", B)][..], extra].concat();
        commit(&mut h, "one", &one, kinds_index(A, B, true));
        let two = [&[("a.py", A_EDITED), ("b.py", B)][..], extra].concat();
        commit(&mut h, "two", &two, kinds_index(A_EDITED, B, true));
        h
    }

    fn city_out(h: &History, args: &[&str]) -> String {
        let mut all = vec!["city"];
        all.extend_from_slice(args);
        all.push("--json");
        h.run_fake(&all, 0).stdout
    }

    fn city(h: &History, args: &[&str]) -> Value {
        json_of(&city_out(h, args))
    }

    /// The addresses of the things of a description, by number: `blocks`, then
    /// `buildings`.
    fn things(v: &Value) -> Vec<String> {
        ["blocks", "buildings"]
            .iter()
            .flat_map(|key| v[*key].as_array().unwrap().clone())
            .map(|t| t["address"].as_str().unwrap().to_string())
            .collect()
    }

    /// The numbers of "Kinds" as Task 5 gives them.
    const KINDS_THINGS: [&str; 8] = [
        "a.py",
        "b.py",
        "a.py:Base",
        "a.py:Base.__init__",
        "a.py:f",
        "b.py:Sub",
        "b.py:Sub.run",
        "b.py:make",
    ];

    #[test]
    fn the_city_of_two_commits_has_the_lines_of_the_later() {
        let h = kinds_with(&[]);
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        assert_eq!(things(&v), KINDS_THINGS, "{v}");
        let lines = &v["lines"];
        assert_eq!(
            lines["between"],
            json!([
                [1, 0, 0, 0, 0, 0, 1, 0],
                [1, 2, 0, 0, 0, 0, 1, 0],
                [1, 4, 0, 0, 0, 0, 1, 0],
                [5, 2, 1, 0, 1, 0, 0, 0],
                [5, 3, 0, 0, 0, 0, 0, 1],
                [6, 4, 2, 1, 0, 1, 0, 0],
                [7, 2, 1, 1, 0, 0, 0, 0],
                [7, 3, 0, 0, 0, 0, 0, 1]
            ]),
            "{lines}"
        );
        assert_eq!(lines["files"], json!([[1, 0, 4, 2, 1, 1, 3]]));
        assert_eq!(lines["areas"], json!([]));
        assert_eq!(lines["left_out"], 0);
        assert_eq!(lines["unfollowed"], json!([[7, 1]]));
        assert_eq!(lines["not_certain"], json!([]));
        assert_eq!(lines["not_yet"], json!([]));
        // The later commit's table comes from the index its half stored: the indexer
        // ran once for each commit, and not again.
        assert_eq!(h.fake_runs(), 2);
    }

    #[test]
    fn a_city_of_two_commits_asks_the_indexer_its_version_once() {
        let h = kinds_with(&[]);
        city(&h, &["HEAD~1", "HEAD", "--deps"]);
        assert_eq!(h.fake_version_asks(), 1);
        assert_eq!(h.fake_runs(), 2);
    }

    /// The lines of `text`, from `  "lines": {` to its closing brace at two spaces.
    fn lines_part(text: &str) -> Vec<&str> {
        let all: Vec<&str> = text.lines().collect();
        let from = all.iter().position(|l| *l == "  \"lines\": {").unwrap();
        let to = from + all[from..].iter().position(|l| *l == "  }").unwrap();
        all[from..=to].to_vec()
    }

    #[test]
    fn a_row_of_the_lines_is_on_one_line() {
        let h = kinds_with(&[]);
        let text = city_out(&h, &["HEAD~1", "HEAD", "--deps"]);
        let v = json_of(&text);
        let lines = &v["lines"];
        assert!(!lines["between"].as_array().unwrap().is_empty(), "{text}");
        let part = lines_part(&text);
        let mut wanted_count = 2;
        for (key, value) in lines.as_object().unwrap() {
            let items = value.as_array();
            let rows = matches!(key.as_str(), "between" | "files" | "areas" | "unfollowed");
            let Some(items) = items.filter(|i| !i.is_empty()) else {
                // A number, or an empty list: one line (`"key": 0,` or `"key": [],`).
                wanted_count += 1;
                continue;
            };
            // The line that opens the list, each item, the line that closes it.
            wanted_count += items.len() + 2;
            if !rows {
                continue;
            }
            for (at, row) in items.iter().enumerate() {
                let numbers: Vec<String> = row
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|n| n.to_string())
                    .collect();
                let written = format!("      [{}]", numbers.join(", "));
                let comma = if at + 1 < items.len() { "," } else { "" };
                let line = format!("{written}{comma}");
                assert!(part.contains(&line.as_str()), "{line:?} not in {part:#?}");
            }
        }
        assert_eq!(part.len(), wanted_count, "{part:#?}");
        let plain = city_out(&h, &["HEAD~1", "HEAD"]);
        assert!(plain.ends_with("  \"lines\": null\n}\n"), "{plain}");
    }

    #[test]
    fn a_line_only_the_earlier_commit_had_is_not_there() {
        let mut h = History::new();
        commit(
            &mut h,
            "one",
            &[("a.py", A), ("b.py", B)],
            kinds_index(A, B, true),
        );
        commit(
            &mut h,
            "two",
            &[("a.py", A), ("b.py", B_NO_BASE)],
            kinds_index(A, B_NO_BASE, false),
        );
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        assert_eq!(things(&v), KINDS_THINGS, "{v}");
        // By hand: `make` no longer calls `Base`, so neither its line to `Base` nor the
        // one to `Base.__init__` it implied is there; `g` is still not followed.
        assert_eq!(
            v["lines"]["between"],
            json!([
                [1, 0, 0, 0, 0, 0, 1, 0],
                [1, 2, 0, 0, 0, 0, 1, 0],
                [1, 4, 0, 0, 0, 0, 1, 0],
                [5, 2, 1, 0, 1, 0, 0, 0],
                [5, 3, 0, 0, 0, 0, 0, 1],
                [6, 4, 2, 1, 0, 1, 0, 0]
            ]),
            "{}",
            v["lines"]
        );
        assert_eq!(v["lines"]["files"], json!([[1, 0, 3, 1, 1, 1, 3]]));
        assert_eq!(v["lines"]["unfollowed"], json!([[7, 1]]));
    }

    #[test]
    fn a_file_of_a_language_with_no_indexer_has_no_rows() {
        let h = kinds_with(&[("lib.rs", RS_ONE)]);
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        let block = v["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["path"] == "lib.rs")
            .unwrap_or_else(|| panic!("no block of lib.rs: {v}"));
        assert_eq!(block["reach"], "not_known");
        // The numbers of the things in the file: its block and its buildings.
        let in_file: Vec<u64> = things(&v)
            .iter()
            .enumerate()
            .filter(|(_, a)| a.as_str() == "lib.rs" || a.starts_with("lib.rs:"))
            .map(|(i, _)| i as u64)
            .collect();
        assert!(in_file.len() >= 2, "{in_file:?}: {v}");
        let lines = &v["lines"];
        let named = |row: &Value, at: &[usize]| {
            at.iter()
                .any(|&i| in_file.contains(&row[i].as_u64().unwrap()))
        };
        // A block's number in `blocks`, as `files` and `areas` of kind 1 give it, is its
        // number as a thing: the blocks come first.
        for row in lines["between"].as_array().unwrap() {
            assert!(!named(row, &[0, 1]), "{row}");
        }
        for row in lines["files"].as_array().unwrap() {
            assert!(!named(row, &[0, 1]), "{row}");
        }
        for row in lines["areas"].as_array().unwrap() {
            for (kind, at) in [(0, 1), (2, 3)] {
                assert!(row[kind] == 0 || !named(row, &[at]), "{row}");
            }
        }
        for row in lines["unfollowed"].as_array().unwrap() {
            assert!(!named(row, &[0]), "{row}");
        }
        // The rest of the tree still has its lines.
        assert_eq!(lines["between"].as_array().unwrap().len(), 8, "{lines}");
    }

    #[test]
    fn a_language_gone_from_the_later_commit_runs_no_indexer() {
        // The first commit has the tree "Kinds"; the second has none of its files.
        let mut h = History::new();
        commit(
            &mut h,
            "one",
            &[("a.py", A), ("b.py", B)],
            kinds_index(A, B, true),
        );
        h.remove("a.py").remove("b.py").write("lib.rs", RS_ONE);
        h.commit("two");
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        assert_eq!(h.fake_runs(), 1);
        assert_eq!(v["lines"]["between"], json!([]), "{}", v["lines"]);
        assert_eq!(v["lines"]["unfollowed"], json!([]));
    }

    /// `c.py`: `go` calls `make` of `b.py`.
    const C_CALLS_MAKE: &str = "from b import make\n\n\ndef go():\n    return make()\n";

    /// The tree "Kinds" with `c.py`, in two commits, `f` edited in the second; the
    /// indexer could not analyse the files `fails[n]` lists at commit `n`. Returns the
    /// history and the picky stand-in that fails on them.
    fn kinds_left_out(fails: [&str; 2]) -> (History, std::path::PathBuf) {
        let mut h = History::new();
        for (n, (key, a)) in [("one", A), ("two", A_EDITED)].into_iter().enumerate() {
            let files = [("a.py", a), ("b.py", B), ("c.py", C_CALLS_MAKE)];
            let index = FakeIndex::new(python(), &files)
                .module(At("b.py", "a", 1), "a")
                .refer(At("b.py", "Base", 1), "a.py:Base")
                .refer(At("b.py", "f", 1), "a.py:f")
                .refer(At("b.py", "Base", 2), "a.py:Base")
                .refer(At("b.py", "f", 2), "a.py:f")
                .refer(At("b.py", "f", 3), "a.py:f")
                .refer(At("b.py", "Base", 3), "a.py:Base")
                .local(At("a.py", "self", 1), 1)
                .local(At("b.py", "self", 1), 1)
                .module(At("c.py", "b", 1), "b")
                .refer(At("c.py", "make", 1), "b.py:make")
                .refer(At("c.py", "make", 2), "b.py:make")
                .scip();
            h.write(".fake-fails.pyi", fails[n]);
            commit(&mut h, key, &files, index);
        }
        let picky = h.picky();
        (h, picky)
    }

    /// `between` by address: from, to, and the six numbers after them.
    fn rows_by_address(v: &Value) -> Vec<(String, String, Vec<u64>)> {
        let things = things(v);
        let thing = |n: &Value| things[n.as_u64().unwrap() as usize].clone();
        v["lines"]["between"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let r = r.as_array().unwrap();
                let numbers = r[2..].iter().map(|n| n.as_u64().unwrap()).collect();
                (thing(&r[0]), thing(&r[1]), numbers)
            })
            .collect()
    }

    /// The things of the list `key` of `lines` by address: each entry, or its first
    /// number when it is a row.
    fn listed(v: &Value, key: &str) -> Vec<String> {
        let things = things(v);
        v["lines"][key]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                let n = if e.is_array() { &e[0] } else { e };
                things[n.as_u64().unwrap() as usize].clone()
            })
            .collect()
    }

    fn block_reach(v: &Value, path: &str) -> Value {
        v["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["path"] == path)
            .unwrap_or_else(|| panic!("no block of {path}: {v}"))["reach"]
            .clone()
    }

    fn of_b(address: &str) -> bool {
        address == "b.py" || address.starts_with("b.py:")
    }

    /// The things of `b.py`, in the order of the description.
    const B_THINGS: [&str; 4] = ["b.py", "b.py:Sub", "b.py:Sub.run", "b.py:make"];

    #[test]
    fn a_file_the_indexer_left_out_at_the_later_commit_starts_no_line() {
        let (h, picky) = kinds_left_out(["", "b.py\n"]);
        let out = h.run_with(&picky, &["city", "HEAD~1", "HEAD", "--deps", "--json"], 0);
        let v = json_of(&out.stdout);
        assert_eq!(block_reach(&v, "b.py"), "not_known", "{}", v["reach"]);
        let rows = rows_by_address(&v);
        // No row of any kind, import included, starts at a thing of `b.py`, and none of
        // its things has a name not followed.
        assert!(rows.iter().all(|(from, _, _)| !of_b(from)), "{rows:?}");
        assert!(listed(&v, "unfollowed").iter().all(|a| !of_b(a)));
        // The rows of `c.py` into `b.py`, which the table settles, are there.
        let into_b: Vec<(&str, &str)> = rows
            .iter()
            .filter(|(_, to, _)| of_b(to))
            .map(|(from, to, _)| (from.as_str(), to.as_str()))
            .collect();
        assert_eq!(
            into_b,
            [
                ("c.py", "b.py"),
                ("c.py", "b.py:make"),
                ("c.py:go", "b.py:make")
            ],
            "{rows:?}"
        );
        // What the things of `b.py` use is not known.
        assert_eq!(listed(&v, "not_yet"), B_THINGS, "{}", v["lines"]);
    }

    #[test]
    fn a_file_left_out_only_to_match_the_earlier_commit_keeps_its_lines() {
        // The indexer could not analyse `b.py` at the earlier commit only: `diff` leaves
        // it out of the later commit's half to match, so the reach does not know it, but
        // the later commit's own table analysed it, and its lines are settled uses.
        let (h, picky) = kinds_left_out(["b.py\n", ""]);
        let out = h.run_with(&picky, &["city", "HEAD~1", "HEAD", "--deps", "--json"], 0);
        let v = json_of(&out.stdout);
        assert_eq!(block_reach(&v, "b.py"), "not_known", "{}", v["reach"]);
        // The eight rows of "Kinds", all from `b.py`, are there.
        let rows = rows_by_address(&v);
        let from_b = rows.iter().filter(|(from, _, _)| of_b(from)).count();
        assert_eq!(from_b, 8, "{rows:?}");
        // The one assertion to turn round if the owner rules the other way.
        assert!(listed(&v, "not_yet").is_empty(), "{}", v["lines"]);
    }

    /// The tree "Kinds" committed once: HEAD, whose table the folder's lines are from.
    fn kinds_at_head() -> History {
        let mut h = History::new();
        let files = [("a.py", A), ("b.py", B)];
        commit(&mut h, "one", &files, kinds_index(A, B, true));
        h
    }

    /// The eight rows of "Kinds" by address, in their order: from, to, and the six
    /// numbers after them.
    fn kinds_rows() -> Vec<(String, String, Vec<u64>)> {
        [
            ("b.py", "a.py", [0, 0, 0, 0, 1, 0]),
            ("b.py", "a.py:Base", [0, 0, 0, 0, 1, 0]),
            ("b.py", "a.py:f", [0, 0, 0, 0, 1, 0]),
            ("b.py:Sub", "a.py:Base", [1, 0, 1, 0, 0, 0]),
            ("b.py:Sub", "a.py:Base.__init__", [0, 0, 0, 0, 0, 1]),
            ("b.py:Sub.run", "a.py:f", [2, 1, 0, 1, 0, 0]),
            ("b.py:make", "a.py:Base", [1, 1, 0, 0, 0, 0]),
            ("b.py:make", "a.py:Base.__init__", [0, 0, 0, 0, 0, 1]),
        ]
        .into_iter()
        .map(|(from, to, n)| (from.to_string(), to.to_string(), n.to_vec()))
        .collect()
    }

    /// `b.py` with the body of `make` edited.
    const B_MAKE_EDITED: &str = "from a import Base, f\n\n\
                                 class Sub(Base):\n    def run(self):\n        f()\n        return f\n\n\
                                 def make():\n    g()\n    x = 3\n    return Base()\n";

    #[test]
    fn the_folder_keeps_heads_lines() {
        let h = kinds_at_head();
        let v = city(&h, &["--deps"]);
        assert_eq!(v["reach"]["basis"], "uses_at_head", "{}", v["reach"]);
        assert_eq!(things(&v), KINDS_THINGS, "{v}");
        let lines = &v["lines"];
        // The rows of "Kinds" as the city of two commits gives them.
        assert_eq!(
            lines["between"],
            json!([
                [1, 0, 0, 0, 0, 0, 1, 0],
                [1, 2, 0, 0, 0, 0, 1, 0],
                [1, 4, 0, 0, 0, 0, 1, 0],
                [5, 2, 1, 0, 1, 0, 0, 0],
                [5, 3, 0, 0, 0, 0, 0, 1],
                [6, 4, 2, 1, 0, 1, 0, 0],
                [7, 2, 1, 1, 0, 0, 0, 0],
                [7, 3, 0, 0, 0, 0, 0, 1]
            ]),
            "{lines}"
        );
        assert_eq!(lines["files"], json!([[1, 0, 4, 2, 1, 1, 3]]));
        assert_eq!(lines["areas"], json!([]));
        assert_eq!(lines["left_out"], 0);
        assert_eq!(lines["unfollowed"], json!([[7, 1]]));
        assert_eq!(lines["not_certain"], json!([]));
        assert_eq!(lines["not_yet"], json!([]));
        // Without `--deps` the folder has no lines.
        assert_eq!(city(&h, &[])["lines"], Value::Null);
    }

    #[test]
    fn a_file_that_does_not_parse_has_its_lines_marked_not_certain() {
        let h = kinds_at_head();
        h.write("b.py", B.replace("return Base()", "return (Base()"));
        let v = city(&h, &["--deps"]);
        assert_eq!(v["held"], json!(["b.py"]), "{v}");
        assert_eq!(things(&v), KINDS_THINGS, "{v}");
        // HEAD's rows stand. Of `b.py`'s things, `b.py` (1), `Sub` (5), `Sub.run` (6)
        // and `make` (7) each start one: all four are not certain, nothing of `a.py`.
        assert_eq!(rows_by_address(&v), kinds_rows(), "{}", v["lines"]);
        assert_eq!(
            v["lines"]["not_certain"],
            json!([1, 5, 6, 7]),
            "{}",
            v["lines"]
        );
        // The reach of the same answer cannot speak for them either.
        let unspoken: Vec<&str> = v["reach"]["cannot_speak_for"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        for address in ["b.py", "b.py:Sub", "b.py:Sub.run", "b.py:make"] {
            assert!(unspoken.contains(&address), "{address}: {}", v["reach"]);
        }
    }

    #[test]
    fn a_definition_whose_text_changed_has_its_lines_marked_not_certain() {
        let h = kinds_at_head();
        h.write("b.py", B_MAKE_EDITED);
        let v = city(&h, &["--deps"]);
        assert_eq!(things(&v), KINDS_THINGS, "{v}");
        // HEAD's lines out of `make` are kept, and it alone is not certain.
        assert_eq!(rows_by_address(&v), kinds_rows(), "{}", v["lines"]);
        assert_eq!(v["lines"]["not_certain"], json!([7]), "{}", v["lines"]);
        assert_eq!(v["lines"]["not_yet"], json!([]));
    }

    #[test]
    fn one_that_names_an_added_definition_is_marked_too() {
        let h = kinds_at_head();
        h.write("a.py", format!("{A}\n\ndef g():\n    return 3\n"));
        let v = city(&h, &["--deps"]);
        // `make`, untouched, writes `g`, which the folder added: what it uses may have
        // changed.
        assert_eq!(rows_by_address(&v), kinds_rows(), "{}", v["lines"]);
        assert_eq!(listed(&v, "not_certain"), ["b.py:make"], "{}", v["lines"]);
        assert_eq!(listed(&v, "not_yet"), ["a.py:g"], "{}", v["lines"]);
    }

    #[test]
    fn a_line_to_a_renamed_definition_ends_at_its_new_place() {
        let h = kinds_at_head();
        h.write("a.py", A.replace("def f()", "def h()"));
        let v = city(&h, &["--deps"]);
        let rows = rows_by_address(&v);
        assert!(
            rows.contains(&(
                "b.py:Sub.run".to_string(),
                "a.py:h".to_string(),
                vec![2, 1, 0, 1, 0, 0]
            )),
            "{rows:?}"
        );
        // Every row of "Kinds" into `f` ends at `h`; the others are as they were.
        let renamed: Vec<(String, String, Vec<u64>)> = kinds_rows()
            .into_iter()
            .map(|(from, to, n)| match to.as_str() {
                "a.py:f" => (from, "a.py:h".to_string(), n),
                _ => (from, to, n),
            })
            .collect();
        assert_eq!(rows, renamed, "{}", v["lines"]);
        assert_eq!(v["lines"]["left_out"], 0);
    }

    /// `b.py` of "Kinds" with a longer `make`, long enough for a rename to be guessed:
    /// what it adds holds no name, so its lines and names are those of "Kinds".
    const B_LONG_MAKE: &str = "from a import Base, f\n\n\
                               class Sub(Base):\n    def run(self):\n        f()\n        return f\n\n\
                               def make():\n    g()\n    1 + 2 + 3 + 4 + 5 + 6 + 7 + 8\n    \
                               return Base()\n";

    #[test]
    fn a_line_from_a_renamed_and_edited_definition_starts_at_its_new_place() {
        let mut h = History::new();
        let files = [("a.py", A), ("b.py", B_LONG_MAKE)];
        commit(&mut h, "one", &files, kinds_index(A, B_LONG_MAKE, true));
        // In the folder `make` is renamed `build` and one number of it is edited.
        h.write(
            "b.py",
            B_LONG_MAKE
                .replace("def make()", "def build()")
                .replace("+ 8", "+ 9"),
        );
        let v = city(&h, &["--deps"]);
        let moved: Vec<(&str, &str)> = v["changes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["from"].is_string())
            .map(|c| (c["address"].as_str().unwrap(), c["from"].as_str().unwrap()))
            .collect();
        assert_eq!(
            moved,
            [("b.py:build", "b.py:make")],
            "the fixture is as meant: {}",
            v["changes"]
        );
        // By hand: `build` is the last present building, as `make` was, number 7; the
        // outline of `make`, where it was, is 8.
        let mut now = KINDS_THINGS.to_vec();
        now[7] = "b.py:build";
        now.push("b.py:make");
        assert_eq!(things(&v), now, "{v}");
        assert_eq!(v["buildings"][5]["drawn"], "present");
        assert_eq!(v["buildings"][6]["drawn"], "was");
        // HEAD's two rows out of `make` start at 7, `build`, never at the outline, with
        // their numbers; every other row of "Kinds" is as it was.
        assert_eq!(
            v["lines"]["between"],
            json!([
                [1, 0, 0, 0, 0, 0, 1, 0],
                [1, 2, 0, 0, 0, 0, 1, 0],
                [1, 4, 0, 0, 0, 0, 1, 0],
                [5, 2, 1, 0, 1, 0, 0, 0],
                [5, 3, 0, 0, 0, 0, 0, 1],
                [6, 4, 2, 1, 0, 1, 0, 0],
                [7, 2, 1, 1, 0, 0, 0, 0],
                [7, 3, 0, 0, 0, 0, 0, 1]
            ]),
            "{}",
            v["lines"]
        );
        // Its text changed: its lines may have changed, under its new address. Its name
        // not followed, `g`, is counted under that address too.
        assert_eq!(listed(&v, "not_certain"), ["b.py:build"], "{}", v["lines"]);
        assert_eq!(listed(&v, "unfollowed"), ["b.py:build"], "{}", v["lines"]);
        assert_eq!(v["lines"]["not_yet"], json!([]));
        assert_eq!(v["lines"]["left_out"], 0);
    }

    #[test]
    fn a_line_to_a_removed_definition_is_gone() {
        let h = kinds_at_head();
        h.write(
            "a.py",
            "class Base:\n    def __init__(self):\n        pass\n",
        );
        let v = city(&h, &["--deps"]);
        // By hand: the rows of "Kinds" into `f` (the import of `b.py` and the uses of
        // `Sub.run`) are gone; the other six stay, and none is counted left out.
        let kept: Vec<(String, String, Vec<u64>)> = kinds_rows()
            .into_iter()
            .filter(|(_, to, _)| to != "a.py:f")
            .collect();
        assert_eq!(kept.len(), 6);
        assert_eq!(rows_by_address(&v), kept, "{}", v["lines"]);
        assert_eq!(v["lines"]["left_out"], 0);
        // `b.py` to `a.py`: uses 2 (`Sub` and `make`), call 1, inherits 1, other 0,
        // import 2.
        assert_eq!(things(&v)[..2], ["a.py", "b.py"]);
        assert_eq!(v["lines"]["files"], json!([[1, 0, 2, 1, 1, 0, 2]]));
    }

    #[test]
    fn an_added_definition_is_not_yet() {
        let h = kinds_at_head();
        h.write("a.py", format!("{A}\n\ndef k():\n    return 3\n"));
        let v = city(&h, &["--deps"]);
        // `k` has no line out, and nothing writes its name: nothing is uncertain.
        assert_eq!(rows_by_address(&v), kinds_rows(), "{}", v["lines"]);
        assert_eq!(listed(&v, "not_yet"), ["a.py:k"], "{}", v["lines"]);
        assert_eq!(v["lines"]["not_certain"], json!([]));
    }

    #[test]
    fn an_added_definition_of_a_language_with_no_table_is_not_in_not_yet() {
        // HEAD: "Kinds" and `lib.rs`, of a language the history has no index for.
        let mut h = History::new();
        let files = [("a.py", A), ("b.py", B), ("lib.rs", RS_ONE)];
        commit(&mut h, "one", &files, kinds_index(A, B, true));
        h.write(
            "lib.rs",
            format!("{RS_ONE}\npub fn more() -> u32 {{\n    7\n}}\n"),
        );
        h.write("a.py", format!("{A}\n\ndef k():\n    return 3\n"));
        let v = city(&h, &["--deps"]);
        let added: Vec<&str> = v["changes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["change"] == "added")
            .map(|c| c["address"].as_str().unwrap())
            .collect();
        assert_eq!(added, ["a.py:k", "lib.rs:more"], "{v}");
        let block = v["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|b| b["path"] == "lib.rs")
            .unwrap_or_else(|| panic!("no block of lib.rs: {v}"));
        assert_eq!(block["reach"], "not_known");
        // `more` is like every other thing of its language: not known, never "not yet".
        assert_eq!(listed(&v, "not_yet"), ["a.py:k"], "{}", v["lines"]);
    }

    #[test]
    fn a_file_the_indexer_left_out_at_head_starts_no_line_in_the_folder() {
        // HEAD is the second commit, where the indexer could not analyse `b.py`.
        let (h, picky) = kinds_left_out(["", "b.py\n"]);
        let out = h.run_with(&picky, &["city", "--deps", "--json"], 0);
        let v = json_of(&out.stdout);
        assert_eq!(v["reach"]["basis"], "uses_at_head", "{}", v["reach"]);
        let rows = rows_by_address(&v);
        // No row of any kind starts at a thing of `b.py`, and none of its things has a
        // name not followed.
        assert!(rows.iter().all(|(from, _, _)| !of_b(from)), "{rows:?}");
        assert!(listed(&v, "unfollowed").iter().all(|a| !of_b(a)));
        // The rows of `c.py` into `b.py`, which HEAD's table settles, are there.
        let into_b: Vec<(&str, &str)> = rows
            .iter()
            .filter(|(_, to, _)| of_b(to))
            .map(|(from, to, _)| (from.as_str(), to.as_str()))
            .collect();
        assert_eq!(
            into_b,
            [
                ("c.py", "b.py"),
                ("c.py", "b.py:make"),
                ("c.py:go", "b.py:make")
            ],
            "{rows:?}"
        );
        // What the things of `b.py` use is not known.
        assert_eq!(listed(&v, "not_yet"), B_THINGS, "{}", v["lines"]);
    }

    #[test]
    fn two_runs_give_the_same_bytes() {
        let h = kinds_with(&[]);
        let first = city_out(&h, &["HEAD~1", "HEAD", "--deps"]);
        let again = city_out(&h, &["HEAD~1", "HEAD", "--deps"]);
        let between = &json_of(&first)["lines"]["between"];
        assert_eq!(between.as_array().unwrap().len(), 8, "{between}");
        assert_eq!(first, again);
        // A second store, asked from nothing, gives the same bytes too.
        let other = kinds_with(&[]);
        let fresh = city_out(&other, &["HEAD~1", "HEAD", "--deps"]);
        let ids = |h: &History, text: &str| text.replace(&h.c[0], "ONE").replace(&h.c[1], "TWO");
        assert_eq!(ids(&h, &first), ids(&other, &fresh));
    }

    #[test]
    fn without_deps_lines_is_null_and_nothing_else_differs() {
        let mut h = History::new();
        h.write("s.py", "def f():\n    return 1\n");
        h.commit("one");
        h.write("s.py", "def f():\n    return 2\n");
        h.commit("two");
        let out = city_out(&h, &["HEAD~1", "HEAD"]);
        let expected = WITHOUT_DEPS.replace("FROM", &h.c[0]).replace("TO", &h.c[1]);
        assert_eq!(out, expected);
    }

    /// The answer of `city HEAD~1 HEAD --json` on a file whose one function has its body
    /// edited, as it was before lines were drawn, with `"lines": null` after `"reach"`.
    /// `FROM` and `TO` stand for the two commits.
    const WITHOUT_DEPS: &str = r#"{
  "version": 1,
  "from": "FROM",
  "to": "TO",
  "from_given": "HEAD~1",
  "to_given": "HEAD",
  "within": null,
  "complete": true,
  "files": 1,
  "files_not_read": 0,
  "sentences": [
    "1 definition (a function, a class or the like) differs, in the only file.",
    "1 was changed.",
    "All of it is in the top folder."
  ],
  "notes": [
    "What this change reaches was not asked for (--deps)."
  ],
  "counts": {
    "added": 0,
    "removed": 0,
    "body_changed": 1,
    "identifiers_changed": 0,
    "references_updated": 0,
    "reordered": 0,
    "moved": 0
  },
  "changes": [
    {
      "address": "s.py:f",
      "from": null,
      "kind": "function",
      "change": "body_changed",
      "guess": null
    }
  ],
  "code": [
    {
      "lines": [
        {
          "mark": "kept",
          "a": 1,
          "b": 1,
          "text": "def f():"
        },
        {
          "mark": "removed",
          "a": 2,
          "text": "    return 1"
        },
        {
          "mark": "added",
          "b": 2,
          "text": "    return 2"
        }
      ],
      "folds": []
    }
  ],
  "size": [
    3,
    3
  ],
  "districts": [
    {
      "path": "",
      "at": [
        0,
        0,
        3,
        3
      ],
      "files": 1,
      "definitions": 2,
      "changes": 1
    }
  ],
  "blocks": [
    {
      "path": "s.py",
      "address": "s.py",
      "drawn": "present",
      "now": null,
      "at": [
        0,
        0,
        3,
        3
      ],
      "language": "python",
      "shape": "259c1093dfede741d51d885d20097e264e63640b3245cefbf2d37c52fd675981",
      "change": null,
      "definitions": 2,
      "changes": 1,
      "loud": 1,
      "reach": null
    }
  ],
  "buildings": [
    {
      "address": "s.py:f",
      "drawn": "present",
      "now": null,
      "at": [
        1,
        1,
        1,
        1
      ],
      "lot": false,
      "kind": "function",
      "shape": "052e369eb60930a3d9599fc3981b10ec00737c9f88926f6c90c1efaea47f44a0",
      "change": "body_changed"
    }
  ],
  "reach": null,
  "lines": null
}
"#;

    const CHAINS: &str = "def c():\n    return 1\n\n\
                          def m1():\n    return c()\n\n\
                          def m2():\n    return c()\n\n\
                          def top():\n    return m1() + m2()\n\n\
                          def p():\n    return q()\n\n\
                          def q():\n    return p() + c()\n";

    /// The index of "Chains": each name that calls refers to its definition (the `q`
    /// that `p` calls is the first `q` of the file, before `def q`).
    fn chains_index(text: &str) -> Vec<u8> {
        FakeIndex::new(python(), &[("c.py", text)])
            .refer(At("c.py", "c", 2), "c.py:c")
            .refer(At("c.py", "c", 3), "c.py:c")
            .refer(At("c.py", "m1", 2), "c.py:m1")
            .refer(At("c.py", "m2", 2), "c.py:m2")
            .refer(At("c.py", "q", 1), "c.py:q")
            .refer(At("c.py", "p", 2), "c.py:p")
            .refer(At("c.py", "c", 4), "c.py:c")
            .scip()
    }

    #[test]
    fn the_reach_names_the_one_before() {
        let mut h = History::new();
        let edited = CHAINS.replacen("return 1", "return 2", 1);
        commit(&mut h, "one", &[("c.py", CHAINS)], chains_index(CHAINS));
        commit(&mut h, "two", &[("c.py", &edited)], chains_index(&edited));
        let v = city(&h, &["HEAD~1", "HEAD", "--deps"]);
        let cause = &v["reach"]["causes"][0];
        assert_eq!(cause["cause"], "c.py:c", "{}", v["reach"]);
        assert_eq!(
            cause["definitions"],
            json!(["c.py:m1", "c.py:m2", "c.py:p", "c.py:q", "c.py:top"])
        );
        assert_eq!(
            cause["through"],
            json!(["c.py:c", "c.py:c", "c.py:q", "c.py:c", "c.py:m1"])
        );
    }

    /// HEAD's `c.py`: `top` uses `m1`, which uses `c`.
    const AT_HEAD: &str = "def c():\n    return 1\n\n\n\
                           def m1():\n    return c()\n\n\n\
                           def top():\n    return m1()\n";

    /// `AT_HEAD` committed, the fake indexer giving its index.
    fn at_head() -> History {
        let mut h = History::new();
        let index = FakeIndex::new(python(), &[("c.py", AT_HEAD)])
            .refer(At("c.py", "c", 2), "c.py:c")
            .refer(At("c.py", "m1", 2), "c.py:m1")
            .scip();
        commit(&mut h, "one", &[("c.py", AT_HEAD)], index);
        h
    }

    /// There are `causes` causes, and each non-null `through` of each is the cause
    /// itself or one of the definitions under it.
    fn every_before_is_under_its_cause(reach: &Value, causes: usize) {
        let all = reach["causes"].as_array().unwrap();
        assert_eq!(all.len(), causes, "{reach}");
        for cause in all {
            let definitions = cause["definitions"].as_array().unwrap();
            for before in cause["through"].as_array().unwrap() {
                assert!(
                    before.is_null() || *before == cause["cause"] || definitions.contains(before),
                    "{before} in {cause}"
                );
            }
        }
    }

    #[test]
    fn the_one_before_a_renamed_definition_has_its_new_address() {
        let h = at_head();
        h.write(
            "c.py",
            AT_HEAD.replace("return 1", "return 2").replace("m1", "m9"),
        );
        let v = city(&h, &["--deps"]);
        let reach = &v["reach"];
        let cause = reach["causes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["cause"] == "c.py:c")
            .unwrap_or_else(|| panic!("no cause c.py:c: {reach}"));
        let definitions = cause["definitions"].as_array().unwrap();
        let at = definitions
            .iter()
            .position(|d| d == "c.py:top")
            .unwrap_or_else(|| panic!("c.py:top is under no cause: {reach}"));
        assert_eq!(cause["through"][at], "c.py:m9", "{reach}");
        every_before_is_under_its_cause(reach, 1);
    }

    /// A method's body long enough that an edit of one line keeps it the same
    /// definition.
    const LONG: &str = "        a = 1\n        b = 2\n        d = 3\n        return a + b + d\n";

    #[test]
    fn a_direct_user_of_a_renamed_cause_is_reached_through_its_new_address() {
        // HEAD: `top` uses `c`. The folder edits `c`'s body and renames it `c9`, `top`
        // calling `c9`: `top`'s own text changed, so it is a change of its own and is
        // listed under no cause; `c9` reaches nothing else.
        let head = "def c():\n    a = 1\n    b = 2\n    d = 3\n    return a + b + d\n\n\n\
                    def top():\n    return c()\n";
        let mut h = History::new();
        let index = FakeIndex::new(python(), &[("c.py", head)])
            .refer(At("c.py", "c", 2), "c.py:c")
            .scip();
        commit(&mut h, "one", &[("c.py", head)], index);
        h.write(
            "c.py",
            head.replace("d = 3", "d = 4").replace("c()", "c9()"),
        );
        let v = city(&h, &["--deps"]);
        let changes: Vec<(&str, &str)> = v["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                (
                    c["address"].as_str().unwrap(),
                    c["change"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            changes,
            [
                ("c.py:c9", "body_changed"),
                ("c.py:top", "identifiers_changed")
            ],
            "{v}"
        );
        assert_eq!(v["changes"][0]["from"], "c.py:c");
        let reach = &v["reach"];
        every_before_is_under_its_cause(reach, 0);
        assert_eq!(reach["cannot_speak_for"], json!([]), "{reach}");
        assert_eq!(reach["total"], 0, "{reach}");

        // A user that does not write the cause's name: `top` calls `m` on what it is
        // given, and the folder renames `m`'s class, so `m`'s address changes with its
        // body while `top` stays as it was. `top` uses the cause itself, and the one
        // before it is the cause, at its new address.
        let head = format!("class K:\n    def m(self):\n{LONG}\n\ndef top(x):\n    return x.m()\n");
        let mut h = History::new();
        let index = FakeIndex::new(python(), &[("c.py", &head)])
            .refer(At("c.py", "m", 2), "c.py:K.m")
            .local(At("c.py", "self", 1), 1)
            .local(At("c.py", "x", 1), 2)
            .local(At("c.py", "x", 2), 2)
            .scip();
        commit(&mut h, "one", &[("c.py", &head)], index);
        h.write(
            "c.py",
            head.replace("d = 3", "d = 4")
                .replace("class K", "class K9"),
        );
        let v = city(&h, &["--deps"]);
        let reach = &v["reach"];
        assert_eq!(
            reach["causes"],
            json!([{
                "cause": "c.py:K9.m",
                "definitions": ["c.py:top"],
                "direct": ["c.py:top"],
                "direct_elsewhere": 0,
                "through": ["c.py:K9.m"]
            }]),
            "{reach}"
        );
        every_before_is_under_its_cause(reach, 1);
        // HEAD's lines, in the folder. The things: 0 `c.py`, 1 `c.py:K` (the outline of
        // what was, which no line ends at), 2 `c.py:K9`, 3 `c.py:K9.m`, 4 `c.py:top`.
        // `top` calls `m` (`x.m()`, the one name the index settles): one line from 4 to
        // 3, 1 use, a call. `K9.m` writes `a`, `b` and `d` twice each, names the index
        // says nothing at: 6 not followed (`self` and `x` are locals). Nothing was added.
        // The text the folder changed is `K9.m`'s, and `K9.m` starts no line; `top`
        // starts the one line and is untouched, and the reach can speak for everything:
        // nothing is not certain.
        let lines = &v["lines"];
        assert_eq!(
            lines["between"],
            json!([[4, 3, 1, 1, 0, 0, 0, 0]]),
            "{lines}"
        );
        assert_eq!(lines["unfollowed"], json!([[3, 6]]), "{lines}");
        assert_eq!(lines["not_certain"], json!([]), "{lines}");
        assert_eq!(lines["not_yet"], json!([]), "{lines}");
    }
}
