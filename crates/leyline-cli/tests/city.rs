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

/// What the change reaches: `--deps`, with the fake indexer. A package of `a.py` `f`,
/// `b.py` `g` calling `f`, and `c.py` `h` calling `g`.
#[cfg(unix)]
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
