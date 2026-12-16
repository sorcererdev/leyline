//! `leyline city`: the description of a change and the page that carries it. Every
//! expected value comes from `changed` or from the rules, never from what the command
//! printed.

mod common;

use std::collections::BTreeSet;
use std::path::Path;

use common::{History, run_in};
use serde_json::Value;

const OPEN: &str = "<script type=\"application/json\" id=\"city-description\">";

const PY_KEEP: &str = "def keep(x):\n    y = x + 1\n    return y * 2\n";
const PY_EDIT: &str = "def edit_me(a, b):\n    return a + b\n";
const PY_EDIT_2: &str = "def edit_me(a, b):\n    total = a + b\n    return total * 3\n";
const PY_GONE: &str = "def gone(rows):\n    out = {}\n    for key, val in rows:\n        out.setdefault(key, []).append(val)\n    return {k: sorted(v) for k, v in out.items()}\n";
const PY_NEW: &str = "def brand_new(path):\n    with open(path) as handle:\n        lines = handle.read().splitlines()\n    return [line.strip() for line in lines if line]\n";
const PY_RENAME_ME: &str = "def rename_me(items):\n    total = 0\n    for item in items:\n        total += item * 2\n    return total + len(items)\n";
const PY_FIRST: &str = "def first(a):\n    return a * 11 + 3\n";
const PY_SECOND: &str = "def second(b):\n    return b - 7 * b\n";
const RS_ONE: &str = "pub fn one(x: u32) -> u32 {\n    let y = x + 1;\n    y * 2\n}\n";
const RS_TWO: &str = "pub fn two(x: u32) -> u32 {\n    let y = x + 2;\n    y * 3\n}\n";
const RS_THREE: &str = "pub fn three(x: u32) -> u32 {\n    x * x + 5\n}\n";

/// Two commits in two languages: a function added, one removed, one edited, one
/// renamed, two reordered.
fn history() -> History {
    let mut h = History::new();
    h.write(
        "src/a.py",
        format!("{PY_KEEP}\n\n{PY_EDIT}\n\n{PY_GONE}\n\n{PY_RENAME_ME}"),
    )
    .write("src/order.py", format!("{PY_FIRST}\n\n{PY_SECOND}"))
    .write("src/lib.rs", format!("{RS_ONE}\n{RS_TWO}"))
    .write("tests/t.py", PY_KEEP);
    h.commit("one");
    h.write(
        "src/a.py",
        format!(
            "{PY_KEEP}\n\n{PY_EDIT_2}\n\n{}\n\n{PY_NEW}",
            PY_RENAME_ME.replace("rename_me", "renamed")
        ),
    )
    .write("src/order.py", format!("{PY_SECOND}\n\n{PY_FIRST}"))
    .write("src/lib.rs", format!("{RS_TWO}\n{RS_ONE}\n{RS_THREE}"))
    .write("tests/t.py", format!("{PY_KEEP}\n\n{PY_EDIT_2}"));
    h.commit("two");
    h
}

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
    let mut h = History::new();
    let generic = |n: u32| {
        format!(
            "pub struct Holder<T> {{\n    pub inner: T,\n}}\n\nimpl<T: Clone> Holder<T> {{\n    pub fn get(&self) -> T {{\n        let copy = self.inner.clone();\n        let _ = {n};\n        copy\n    }}\n}}\n"
        )
    };
    h.write("src/g.rs", generic(1))
        .write("a</script>.py", PY_EDIT);
    h.commit("one");
    h.write("src/g.rs", generic(2))
        .write("a</script>.py", PY_EDIT_2);
    h.commit("two");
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
