//! The description of a change: its keys, its counts and its sentences. Every expected
//! value below was worked out by hand from the rules.

mod common;

use common::{def, empty_sources, fixtures, input, item, module, pairs, user};
use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, Visitor};

use sorcerer_leyline_city::{Folder, Input, Item, Reach, ReachLanguage, Sources, User, describe};

/// The keys of a JSON object, in the order it writes them.
struct Keys(Vec<String>);

impl<'de> Deserialize<'de> for Keys {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Walk;
        impl<'de> Visitor<'de> for Walk {
            type Value = Keys;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("an object")
            }
            fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Keys, M::Error> {
                let mut keys = Vec::new();
                while let Some((key, _)) = map.next_entry::<String, IgnoredAny>()? {
                    keys.push(key);
                }
                Ok(Keys(keys))
            }
        }
        deserializer.deserialize_map(Walk)
    }
}

fn keys(json: &str) -> Vec<String> {
    serde_json::from_str::<Keys>(json).unwrap().0
}

/// The text of the description, and the value inside it.
fn written(data: &Input) -> (String, serde_json::Value) {
    let text = serde_json::to_string(&describe(data)).unwrap();
    let value = serde_json::from_str(&text).unwrap();
    (text, value)
}

fn sentences(data: &Input) -> Vec<String> {
    describe(data).sentences
}

const KINDS: [&str; 7] = [
    "added",
    "removed",
    "body_changed",
    "identifiers_changed",
    "references_updated",
    "reordered",
    "moved",
];

/// A file `path` with `n` functions named `f0`, `f1`, ... at both ends.
fn file(path: &str, n: usize) -> Vec<sorcerer_leyline_city::Def> {
    let mut defs = vec![module(path, 1)];
    for i in 0..n {
        defs.push(def(&format!("{path}:f{i}"), Some(path), 10));
    }
    defs
}

fn two_commits() -> Input {
    let defs = file("src/a.py", 2);
    let mut data = input(
        defs.clone(),
        defs,
        vec![item("src/a.py:f0", "body_changed", None)],
    );
    data.from = "main".to_string();
    data.to = "feature".to_string();
    data.files = 3;
    data
}

#[test]
fn the_keys_in_their_order() {
    let data = two_commits();
    let (text, value) = written(&data);
    assert_eq!(
        keys(&text),
        [
            "version",
            "from",
            "to",
            "from_given",
            "to_given",
            "within",
            "complete",
            "files",
            "files_not_read",
            "sentences",
            "notes",
            "counts",
            "changes",
            "size",
            "districts",
            "blocks",
            "buildings",
            "reach",
            "lines",
        ]
    );
    assert_eq!(value["version"], 1);
    assert_eq!(value["from"], "main");
    assert_eq!(value["to"], "feature");
    assert!(value["within"].is_null());
    assert!(value["reach"].is_null());
    assert_eq!(value["complete"], true);
    assert_eq!(value["files"], 3);
    assert_eq!(value["files_not_read"], 0);
    assert!(value.get("base").is_none());

    let inner = |key: &str| {
        let start = text.find(&format!("\"{key}\":")).unwrap();
        let rest = &text[start + key.len() + 3..];
        let open = rest.find(['{', '[']).unwrap();
        let rest = &rest[open..];
        // The first object of the list, or the object itself.
        let rest = rest.strip_prefix('[').unwrap_or(rest);
        let mut depth = 0;
        let mut end = 0;
        for (i, c) in rest.char_indices() {
            match c {
                '{' | '[' => depth += 1,
                '}' | ']' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        keys(&rest[..end])
    };
    assert_eq!(
        inner("counts"),
        KINDS.iter().map(|k| k.to_string()).collect::<Vec<_>>()
    );
    assert_eq!(
        inner("changes"),
        ["address", "from", "kind", "change", "guess"]
    );
    assert_eq!(
        inner("districts"),
        ["path", "at", "files", "definitions", "changes"]
    );
    assert_eq!(
        inner("blocks"),
        [
            "path",
            "address",
            "drawn",
            "now",
            "at",
            "language",
            "shape",
            "change",
            "definitions",
            "changes",
            "loud",
            "reach",
        ]
    );
    assert_eq!(
        inner("buildings"),
        [
            "address", "drawn", "now", "at", "lot", "kind", "shape", "change"
        ]
    );
    assert_eq!(value["blocks"][0]["drawn"], "present");
    assert_eq!(value["blocks"][0]["language"], "py");
    assert!(value["blocks"][0]["reach"].is_null());
    assert_eq!(value["size"].as_array().unwrap().len(), 2);
}

#[test]
fn code_comes_straight_after_changes() {
    // With the files' bytes, the code comes straight after the changes.
    let mut data = two_commits();
    data.sources = Some(empty_sources(&["src/a.py"]));
    let (text, _) = written(&data);
    let all = keys(&text);
    let at = all.iter().position(|key| key == "changes").unwrap();
    assert_eq!(all[at + 1], "code");
    assert_eq!(all.len(), 20);
}

#[test]
fn the_folder_adds_its_three_keys() {
    let mut data = two_commits();
    data.folder = Some(Folder {
        base: "abc123".to_string(),
        held: vec!["src/b.py".to_string()],
        broken: vec![],
    });
    // The code is carried, as the command carries it unless told not to.
    data.sources = Some(empty_sources(&["src/a.py"]));
    let (text, value) = written(&data);
    let all = keys(&text);
    assert_eq!(
        all[all.len() - 5..],
        ["reach", "lines", "base", "held", "broken"]
    );
    assert!(all.contains(&"code".to_string()));
    assert_eq!(all.len(), 23);
    assert_eq!(value["complete"], false);
    assert_eq!(value["base"], "abc123");
    assert_eq!(value["held"], serde_json::json!(["src/b.py"]));
    assert_eq!(value["broken"], serde_json::json!([]));

    // A clean folder is complete, and still has the keys.
    data.folder = Some(Folder {
        base: "abc123".to_string(),
        held: vec![],
        broken: vec![],
    });
    let (_, value) = written(&data);
    assert_eq!(value["complete"], true);
    assert_eq!(value["held"], serde_json::json!([]));

    // Files that could not be read make it incomplete, folder or not.
    data.folder = None;
    data.files_not_read = 1;
    let (_, value) = written(&data);
    assert_eq!(value["complete"], false);
}

#[test]
fn the_counts_are_the_items_by_kind() {
    let defs = file("a.py", 8);
    let items = vec![
        item("a.py:f0", "added", None),
        item("a.py:f1", "added", None),
        item("a.py:f2", "removed", None),
        item("a.py:f3", "body_changed", None),
        item("a.py:f4", "identifiers_changed", None),
        item("a.py:f5", "references_updated", None),
        item("a.py:f6", "reordered", None),
        item("a.py:f7", "moved", Some("a.py:old")),
    ];
    let data = input(defs.clone(), defs, items.clone());
    let (text, value) = written(&data);
    let counts: Vec<u64> = KINDS
        .iter()
        .map(|k| value["counts"][*k].as_u64().unwrap())
        .collect();
    assert_eq!(counts, [2, 1, 1, 1, 1, 1, 1]);
    assert_eq!(
        keys(&serde_json::to_string(&value["counts"]).unwrap()).len(),
        7
    );
    assert!(text.contains("\"counts\":{\"added\":2,\"removed\":1,"));
    let described = describe(&data);
    assert_eq!(described.changes, items);
    assert_eq!(
        value["changes"][7],
        serde_json::json!({
            "address": "a.py:f7", "from": "a.py:old", "kind": "function",
            "change": "moved", "guess": null
        })
    );
}

#[test]
fn a_block_counts_what_is_in_it() {
    let defs = file("a.py", 4);
    let items = vec![
        item("a.py:f0", "added", None),
        item("a.py:f1", "references_updated", None),
    ];
    let mut data = input(defs.clone(), defs, items);
    data.files = 1;
    let described = describe(&data);
    let block = &described.blocks[0];
    assert_eq!((block.definitions, block.changes, block.loud), (5, 2, 1));
    let root = &described.districts[0];
    assert_eq!(root.path, "");
    assert_eq!((root.files, root.definitions, root.changes), (1, 5, 2));
}

#[test]
fn districts_sum_the_blocks_under_them() {
    // `d/e/x.py` has 3 definitions, 1 changed; `d/y.py` has 2, none; a file that went
    // keeps its outline in the count of files but its outlined things are not counted.
    let a = vec![
        module("d/e/x.py", 1),
        def("d/e/x.py:f", Some("d/e/x.py"), 10),
        def("d/e/x.py:g", Some("d/e/x.py"), 10),
        module("d/y.py", 1),
        def("d/y.py:h", Some("d/y.py"), 10),
        module("old.py", 1),
        def("old.py:k", Some("old.py"), 10),
    ];
    let b = a[..5].to_vec();
    let items = vec![
        item("d/e/x.py:f", "body_changed", None),
        item("old.py", "removed", None),
        item("old.py:k", "removed", None),
    ];
    let described = describe(&input(a, b, items));
    let at = |path: &str| {
        let d = described.districts.iter().find(|d| d.path == path).unwrap();
        (d.files, d.definitions, d.changes)
    };
    assert_eq!(at("d/e"), (1, 3, 1));
    assert_eq!(at("d"), (2, 5, 1));
    // old.py is a removed block: 2 definitions, both removed.
    assert_eq!(at(""), (3, 7, 3));
}

#[test]
fn every_item_is_drawn_with_its_change() {
    for (name, data) in fixtures() {
        let described = describe(&data);
        let mut carried: Vec<(String, String)> = Vec::new();
        for block in &described.blocks {
            if let Some(change) = &block.change {
                carried.push((block.address.clone(), change.clone()));
            }
        }
        for building in &described.buildings {
            if let Some(change) = &building.change {
                carried.push((building.address.clone(), change.clone()));
            }
        }
        let mut wanted: Vec<(String, String)> = data
            .items
            .iter()
            .map(|i| (i.address.clone(), i.change.clone()))
            .collect();
        carried.sort();
        wanted.sort();
        assert_eq!(carried, wanted, "{name}");
    }
}

#[test]
fn drawn_is_written_in_lower_case() {
    for (name, data) in fixtures() {
        let (_, value) = written(&data);
        for list in ["blocks", "buildings"] {
            for thing in value[list].as_array().unwrap() {
                let drawn = thing["drawn"].as_str().unwrap();
                assert!(
                    ["present", "removed", "was", "carried"].contains(&drawn),
                    "{name}: {drawn}"
                );
            }
        }
    }
}

#[test]
fn a_language_comes_from_the_end_that_is_drawn() {
    let mut old = module("a.py", 1);
    old.language = "one".to_string();
    let mut new = module("a.py", 1);
    new.language = "two".to_string();
    let gone = {
        let mut m = module("gone.py", 1);
        m.language = "three".to_string();
        m
    };
    let a = vec![old, gone];
    let b = vec![new];
    let described = describe(&input(a, b, vec![item("gone.py", "removed", None)]));
    let language = |path: &str| {
        described
            .blocks
            .iter()
            .find(|b| b.address == path)
            .unwrap()
            .language
            .clone()
    };
    assert_eq!(language("a.py"), "two");
    assert_eq!(language("gone.py"), "three");
}

/// 3 added, 1 removed, 4 body changed and 1 moved: 6 in `src`, 2 in `tests`, 1 at the
/// root, in 4 files of 212.
fn a_big_change() -> Input {
    let a = vec![
        module("tests/t.py", 1),
        def("tests/t.py:h2", Some("tests/t.py"), 5),
        module("top.py", 1),
        def("top.py:j", Some("top.py"), 5),
    ];
    let b = vec![
        module("src/a.py", 1),
        def("src/a.py:f1", Some("src/a.py"), 5),
        def("src/a.py:f2", Some("src/a.py"), 5),
        def("src/a.py:f3", Some("src/a.py"), 5),
        module("src/b.py", 1),
        def("src/b.py:g1", Some("src/b.py"), 5),
        def("src/b.py:g2", Some("src/b.py"), 5),
        def("src/b.py:g3", Some("src/b.py"), 5),
        module("tests/t.py", 1),
        def("tests/t.py:h1", Some("tests/t.py"), 5),
        module("top.py", 1),
        def("top.py:k", Some("top.py"), 5),
    ];
    let items = vec![
        item("src/a.py:f1", "added", None),
        item("src/a.py:f2", "added", None),
        item("src/a.py:f3", "body_changed", None),
        item("src/b.py:g1", "added", None),
        item("src/b.py:g2", "body_changed", None),
        item("src/b.py:g3", "body_changed", None),
        item("tests/t.py:h1", "body_changed", None),
        item("tests/t.py:h2", "removed", None),
        item("top.py:k", "moved", Some("top.py:j")),
    ];
    let mut data = input(a, b, items);
    data.files = 212;
    data
}

#[test]
fn the_sentences_of_a_change() {
    assert_eq!(
        sentences(&a_big_change()),
        [
            "9 definitions (functions, classes and the like) differ, in 4 of 212 files.",
            "3 were added, 1 was removed and 4 were changed.",
            "1 was moved or renamed with nothing else changed.",
            "The folders with the most are src (6), tests (2) and the top folder (1).",
        ]
    );
}

#[test]
fn one_definition_is_singular() {
    let defs = file("src/x.py", 1);
    let mut data = input(
        defs.clone(),
        defs,
        vec![item("src/x.py:f0", "references_updated", None)],
    );
    data.files = 3;
    assert_eq!(
        sentences(&data),
        [
            "1 definition (a function, a class or the like) differs, in 1 of 3 files.",
            "1 only had names updated.",
            "All of it is in src.",
        ]
    );
}

#[test]
fn two_folders() {
    let mut defs = file("a/x.py", 2);
    defs.extend(file("b/y.py", 1));
    let items = vec![
        item("a/x.py:f0", "body_changed", None),
        item("b/y.py:f0", "body_changed", None),
        item("a/x.py:f1", "body_changed", None),
    ];
    let mut data = input(defs.clone(), defs, items);
    data.files = 2;
    let sentences = sentences(&data);
    assert_eq!(sentences[1], "3 were changed.");
    assert_eq!(sentences[2], "It is in two folders: a (2) and b (1).");
    assert_eq!(sentences.len(), 3);
}

#[test]
fn folders_of_equal_count_go_by_path() {
    let mut defs = file("z/x.py", 1);
    defs.extend(file("m/y.py", 1));
    let items = vec![
        item("z/x.py:f0", "added", None),
        item("m/y.py:f0", "added", None),
    ];
    let described = describe(&input(defs.clone(), defs, items));
    assert_eq!(
        described.sentences[2],
        "It is in two folders: m (1) and z (1)."
    );
}

#[test]
fn nothing_differs() {
    let defs = file("a.py", 1);
    let mut data = input(defs.clone(), defs, vec![]);
    data.files = 1;
    assert_eq!(sentences(&data), ["Nothing differs in the code."]);
    let (_, value) = written(&data);
    assert_eq!(value["complete"], true);
}

#[test]
fn what_could_not_be_read_comes_first() {
    let defs = file("a.py", 1);
    let mut data = input(defs.clone(), defs, vec![item("a.py:f0", "added", None)]);
    data.files = 4;
    data.files_not_read = 2;
    data.folder = Some(Folder {
        base: "b".to_string(),
        held: vec!["h.py".to_string()],
        broken: vec![],
    });
    let all = sentences(&data);
    assert_eq!(
        all[..2],
        [
            "2 files could not be read, so what changed in them is not shown.",
            "1 file has a syntax error and is shown as it was at the last commit.",
        ]
    );
    assert_eq!(
        all[2],
        "1 definition (a function, a class or the like) differs, in 1 of 4 files."
    );

    // Broken files count with the ones not read; singular and plural of both.
    data.files_not_read = 0;
    data.folder = Some(Folder {
        base: "b".to_string(),
        held: vec!["h.py".to_string(), "i.py".to_string()],
        broken: vec!["c.py".to_string()],
    });
    let all = sentences(&data);
    assert_eq!(
        all[..2],
        [
            "1 file could not be read, so what changed in it is not shown.",
            "2 files have a syntax error and are shown as they were at the last commit.",
        ]
    );

    // Nothing differs: the sentence about files stays before it, and nothing follows.
    data.items.clear();
    let all = sentences(&data);
    assert_eq!(all.len(), 3);
    assert_eq!(all[2], "Nothing differs in the code.");
}

#[test]
fn no_engine_word_in_a_sentence() {
    let defs = file("src/a.py", 8);
    let items: Vec<Item> = KINDS
        .iter()
        .enumerate()
        .map(|(i, kind)| item(&format!("src/a.py:f{i}"), kind, None))
        .collect();
    let mut data = input(defs.clone(), defs, items);
    data.files = 2;
    data.files_not_read = 1;
    for sentence in sentences(&data) {
        for word in ["_", "body", "identifiers", "references", "remainder"] {
            assert!(!sentence.contains(word), "{word} in {sentence}");
        }
    }
}

/// The numbers written in a text, in order.
fn numbers(text: &str) -> Vec<u64> {
    let mut found = Vec::new();
    let mut digits = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if !digits.is_empty() {
            found.push(digits.parse().unwrap());
            digits.clear();
        }
    }
    found
}

#[test]
fn every_number_is_a_count() {
    let data = a_big_change();
    let count = |kinds: &[&str]| {
        data.items
            .iter()
            .filter(|i| kinds.contains(&i.change.as_str()))
            .count() as u64
    };
    let mut files: Vec<&str> = data
        .items
        .iter()
        .map(|i| i.address.split(':').next().unwrap())
        .collect();
    files.sort();
    files.dedup();
    let in_folder = |dir: &str| {
        data.items
            .iter()
            .filter(|i| {
                let file = i.address.split(':').next().unwrap();
                file.rsplit_once('/').map_or("", |(d, _)| d) == dir
            })
            .count() as u64
    };
    let expected = [
        data.items.len() as u64,
        files.len() as u64,
        u64::from(data.files),
        count(&["added"]),
        count(&["removed"]),
        count(&["body_changed", "identifiers_changed"]),
        count(&["moved"]),
        in_folder("src"),
        in_folder("tests"),
        in_folder(""),
    ];
    let written: Vec<u64> = sentences(&data).iter().flat_map(|s| numbers(s)).collect();
    assert_eq!(written, expected);
}

// ---- what the change reaches ----

fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn language(name: &str, status: &str, not_covered: &[&str]) -> ReachLanguage {
    ReachLanguage {
        language: name.to_string(),
        status: status.to_string(),
        reason: None,
        names: None,
        unresolved: None,
        not_covered: strings(not_covered),
    }
}

/// `src/a.py` with `f0` to `f3` (`f0` edited), `src/c.py` with `f0`, and `other/b.py`
/// with `g`, at both ends; the language of each is `py`.
fn reaching(within: Option<&str>, reach: Reach) -> Input {
    let mut defs = file("src/a.py", 4);
    defs.extend(file("src/c.py", 1));
    defs.push(module("other/b.py", 1));
    defs.push(def("other/b.py:g", Some("other/b.py"), 10));
    let mut data = input(
        defs.clone(),
        defs,
        vec![item("src/a.py:f0", "body_changed", None)],
    );
    data.files = 3;
    data.within = within.map(str::to_string);
    data.reach = Some(reach);
    data
}

/// A reach whose users all use their cause through others.
fn reach_of(
    causes: &[(&str, &[&str])],
    unattributed: &[&str],
    languages: &[ReachLanguage],
) -> Reach {
    let causes: Vec<(&str, Vec<User>)> = causes
        .iter()
        .map(|(cause, found)| (*cause, found.iter().map(|a| user(a, false)).collect()))
        .collect();
    reach_of_users(&causes, unattributed, languages)
}

fn reach_of_users(
    causes: &[(&str, Vec<User>)],
    unattributed: &[&str],
    languages: &[ReachLanguage],
) -> Reach {
    Reach {
        basis: "meaning".to_string(),
        causes: causes
            .iter()
            .map(|(cause, users)| (cause.to_string(), users.clone()))
            .collect(),
        unattributed: strings(unattributed),
        cannot_speak_for: Vec::new(),
        languages: languages.to_vec(),
        inputs_changed: Vec::new(),
    }
}

fn all_covered() -> Vec<ReachLanguage> {
    vec![language("py", "ok", &[])]
}

#[test]
fn the_reach_keeps_what_is_drawn() {
    // `f1` is under `src`, which is drawn; `g` is in `other`, which is not.
    let reach = reach_of(
        &[("src/a.py:f0", &["src/a.py:f1", "other/b.py:g"])],
        &[],
        &all_covered(),
    );
    let data = reaching(Some("src"), reach);
    let (text, value) = written(&data);
    let reach = &value["reach"];
    assert_eq!(
        keys(&serde_json::to_string(&describe(&data).reach).unwrap()),
        [
            "basis",
            "total",
            "elsewhere",
            "causes",
            "unattributed",
            "cannot_speak_for",
            "not_known",
            "languages",
            "inputs_changed"
        ]
    );
    assert_eq!(reach["basis"], "meaning");
    assert_eq!(reach["total"], 1);
    assert_eq!(reach["elsewhere"], 1);
    assert_eq!(
        reach["causes"],
        serde_json::json!([{
            "cause": "src/a.py:f0", "definitions": ["src/a.py:f1"],
            "direct": [], "direct_elsewhere": 0, "through": [null]
        }])
    );
    assert!(text.contains("\"causes\":[{\"cause\":\"src/a.py:f0\",\"definitions\":"));
    assert_eq!(
        reach["languages"],
        serde_json::json!([{
            "language": "py", "status": "ok", "reason": null,
            "names": null, "unresolved": null, "not_covered": []
        }])
    );
}

#[test]
fn elsewhere_is_nothing_without_a_path_and_counts_each_once() {
    // Without a path everything is drawn: `g` is kept and listed once, though it is
    // under two causes.
    let reach = reach_of(
        &[
            ("src/a.py:f0", &["other/b.py:g", "src/a.py:f1"]),
            ("src/a.py:f2", &["other/b.py:g"]),
        ],
        &["other/b.py:g"],
        &all_covered(),
    );
    let (_, value) = written(&reaching(None, reach));
    assert_eq!(value["reach"]["total"], 2);
    assert_eq!(value["reach"]["elsewhere"], 0);
    assert_eq!(value["reach"]["causes"].as_array().unwrap().len(), 2);

    // Within `src`, `g` is outside, once, however often it is reached.
    let reach = reach_of(
        &[
            ("src/a.py:f0", &["other/b.py:g", "src/a.py:f1"]),
            ("src/a.py:f2", &["other/b.py:g"]),
        ],
        &["other/b.py:g", "src/c.py:f0"],
        &all_covered(),
    );
    let (_, value) = written(&reaching(Some("src"), reach));
    assert_eq!(value["reach"]["total"], 2);
    assert_eq!(value["reach"]["elsewhere"], 1);
    assert_eq!(
        value["reach"]["unattributed"],
        serde_json::json!(["src/c.py:f0"])
    );
}

#[test]
fn a_cause_with_nothing_kept_is_left_out() {
    let reach = reach_of(
        &[
            ("src/a.py:f0", &["other/b.py:g"]),
            ("src/a.py:f2", &["src/a.py:f3"]),
        ],
        &[],
        &all_covered(),
    );
    let (_, value) = written(&reaching(Some("src"), reach));
    let reach = &value["reach"];
    assert_eq!(
        reach["causes"],
        serde_json::json!([{
            "cause": "src/a.py:f2", "definitions": ["src/a.py:f3"],
            "direct": [], "direct_elsewhere": 0, "through": [null]
        }])
    );
    assert_eq!(reach["total"], 1);
    assert_eq!(reach["elsewhere"], 1);
}

/// The first listed cause of the description of `data`, as written.
fn first_cause(data: &Input) -> serde_json::Value {
    written(data).1["reach"]["causes"][0].clone()
}

#[test]
fn direct_users_are_named() {
    let reach = reach_of_users(
        &[(
            "src/a.py:f0",
            vec![
                user("src/a.py:f1", true),
                user("src/a.py:f2", false),
                user("src/a.py:f3", true),
            ],
        )],
        &[],
        &all_covered(),
    );
    let data = reaching(None, reach);
    let cause = &describe(&data).reach.unwrap().causes[0];
    assert_eq!(
        keys(&serde_json::to_string(cause).unwrap()),
        [
            "cause",
            "definitions",
            "direct",
            "direct_elsewhere",
            "through"
        ]
    );
    assert_eq!(
        first_cause(&data),
        serde_json::json!({
            "cause": "src/a.py:f0",
            "definitions": ["src/a.py:f1", "src/a.py:f2", "src/a.py:f3"],
            "direct": ["src/a.py:f1", "src/a.py:f3"],
            "direct_elsewhere": 0,
            "through": [null, null, null]
        })
    );
}

#[test]
fn direct_users_outside_the_path_are_counted() {
    // `g` is in `other`, which is not drawn within `src`.
    let reach = reach_of_users(
        &[(
            "src/a.py:f0",
            vec![
                user("src/a.py:f1", true),
                user("src/a.py:f2", false),
                user("other/b.py:g", true),
            ],
        )],
        &[],
        &all_covered(),
    );
    let (_, value) = written(&reaching(Some("src"), reach));
    let reach = &value["reach"];
    assert_eq!(
        reach["causes"],
        serde_json::json!([{
            "cause": "src/a.py:f0",
            "definitions": ["src/a.py:f1", "src/a.py:f2"],
            "direct": ["src/a.py:f1"],
            "direct_elsewhere": 1,
            "through": [null, null]
        }])
    );
    assert_eq!(reach["total"], 2);
    assert_eq!(reach["elsewhere"], 1);
}

#[test]
fn a_cause_with_only_direct_users_elsewhere_is_listed() {
    // Within `src`, `f0`'s users are both outside and both direct; `f2`'s only user is
    // outside and uses it through others.
    let reach = reach_of_users(
        &[
            (
                "src/a.py:f0",
                vec![user("other/b.py:g", true), user("other/b.py:h", true)],
            ),
            ("src/a.py:f2", vec![user("other/b.py:h", false)]),
        ],
        &[],
        &all_covered(),
    );
    let (_, value) = written(&reaching(Some("src"), reach));
    assert_eq!(
        value["reach"]["causes"],
        serde_json::json!([{
            "cause": "src/a.py:f0",
            "definitions": [],
            "direct": [],
            "direct_elsewhere": 2,
            "through": []
        }])
    );
}

#[test]
fn the_sentences_do_not_move() {
    // The expected sentences were made from this input by the description as it stood
    // before it named the direct users, when every user was a plain address.
    let reach = reach_of_users(
        &[
            (
                "src/a.py:f0",
                vec![
                    user("src/a.py:f1", true),
                    user("src/a.py:f2", false),
                    user("other/b.py:g", true),
                ],
            ),
            (
                "src/a.py:f2",
                vec![user("other/b.py:g", true), user("other/b.py:h", true)],
            ),
            ("src/a.py:f3", vec![user("other/b.py:h", false)]),
        ],
        &["src/c.py:f0"],
        &all_covered(),
    );
    let mut data = reaching(Some("src"), reach);
    data.a.push(def("other/b.py:h", Some("other/b.py"), 10));
    data.b.push(def("other/b.py:h", Some("other/b.py"), 10));
    let description = describe(&data);
    assert_eq!(
        description.sentences,
        [
            "1 definition (a function, a class or the like) differs, in 1 of 3 files.",
            "1 was changed.",
            "All of it is in src.",
            "3 other definitions use what changed, directly or through others.",
            "2 more are outside src.",
        ]
    );
    let reach = description.reach.unwrap();
    assert_eq!((reach.total, reach.elsewhere), (3, 2));
    // `f2` is listed now, for its two direct users outside `src`.
    assert_eq!(reach.causes.len(), 2);
}

#[test]
fn what_cannot_be_spoken_for_is_kept_when_drawn() {
    let mut reach = reach_of(&[], &[], &all_covered());
    reach.cannot_speak_for = strings(&["src/a.py:f2", "other/b.py:g"]);
    reach.inputs_changed = strings(&["a.py"]);
    reach.basis = "uses_at_head".to_string();
    let (_, value) = written(&reaching(Some("src"), reach));
    assert_eq!(
        value["reach"]["cannot_speak_for"],
        serde_json::json!(["src/a.py:f2"])
    );
    assert_eq!(
        value["reach"]["inputs_changed"],
        serde_json::json!(["a.py"])
    );
    assert_eq!(value["reach"]["basis"], "uses_at_head");
    // Nothing is reached, and `g` was not counted as elsewhere.
    assert_eq!(value["reach"]["elsewhere"], 0);
}

/// The `reach` of each block, by path.
fn block_reaches(value: &serde_json::Value) -> Vec<(String, serde_json::Value)> {
    value["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| (b["path"].as_str().unwrap().to_string(), b["reach"].clone()))
        .collect()
}

#[test]
fn a_language_with_no_entry_is_not_known() {
    let mut data = reaching(None, reach_of(&[], &[], &all_covered()));
    for d in data.b.iter_mut().chain(data.a.iter_mut()) {
        if d.path == "other/b.py" {
            d.language = "hs".to_string();
        }
    }
    let (_, value) = written(&data);
    assert_eq!(
        block_reaches(&value),
        [
            ("other/b.py".to_string(), serde_json::json!("not_known")),
            ("src/a.py".to_string(), serde_json::json!("known")),
            ("src/c.py".to_string(), serde_json::json!("known")),
        ]
    );
    assert_eq!(
        value["reach"]["not_known"],
        serde_json::json!(["other/b.py"])
    );
}

#[test]
fn a_language_that_was_not_asked_or_not_had_is_not_known() {
    // `head` and `ok` are known; any other status is not.
    for (status, known) in [
        ("ok", true),
        ("head", true),
        ("unavailable", false),
        ("skipped", false),
        ("none", false),
    ] {
        let data = reaching(None, reach_of(&[], &[], &[language("py", status, &[])]));
        let (_, value) = written(&data);
        let expected = if known {
            serde_json::json!("known")
        } else {
            serde_json::json!("not_known")
        };
        assert!(
            block_reaches(&value).iter().all(|(_, r)| *r == expected),
            "{status}: {value}"
        );
        let listed = value["reach"]["not_known"].as_array().unwrap().len();
        assert_eq!(listed, if known { 0 } else { 3 }, "{status}");
    }
}

#[test]
fn a_file_not_covered_is_not_known() {
    let reach = reach_of(&[], &[], &[language("py", "ok", &["src/c.py", "gone.py"])]);
    let (_, value) = written(&reaching(None, reach));
    assert_eq!(
        block_reaches(&value),
        [
            ("other/b.py".to_string(), serde_json::json!("known")),
            ("src/a.py".to_string(), serde_json::json!("known")),
            ("src/c.py".to_string(), serde_json::json!("not_known")),
        ]
    );
    // Sorted, and only the present blocks.
    assert_eq!(value["reach"]["not_known"], serde_json::json!(["src/c.py"]));
}

#[test]
fn an_outlined_block_has_no_reach() {
    let a = vec![module("old.py", 40), def("old.py:f", Some("old.py"), 10)];
    let b = vec![module("new.py", 40), def("new.py:f", Some("new.py"), 10)];
    let mut data = input(
        a,
        b,
        vec![
            item("new.py", "moved", Some("old.py")),
            item("new.py:f", "moved", Some("old.py:f")),
        ],
    );
    data.carried = common::pairs(&[("old.py", "new.py"), ("old.py:f", "new.py:f")]);
    data.reach = Some(reach_of(&[], &[], &[]));
    let (_, value) = written(&data);
    let reaches = block_reaches(&value);
    assert_eq!(reaches.len(), 2, "{value}");
    for (block, (_, reach)) in value["blocks"].as_array().unwrap().iter().zip(&reaches) {
        let expected = if block["drawn"] == "present" {
            serde_json::json!("not_known")
        } else {
            serde_json::Value::Null
        };
        assert_eq!(*reach, expected, "{block}");
    }
    assert_eq!(value["reach"]["not_known"], serde_json::json!(["new.py"]));
}

/// The sentences of `data` that follow those it has with no reach.
fn reach_sentences(mut data: Input) -> Vec<String> {
    let with = sentences(&data);
    data.reach = None;
    let without = sentences(&data);
    assert_eq!(with[..without.len()], without[..]);
    with[without.len()..].to_vec()
}

#[test]
fn the_sentences_of_a_reach() {
    // Plural: three kept, two outside `src`, two files and two definitions not told.
    let mut reach = reach_of(
        &[(
            "src/a.py:f0",
            &["src/a.py:f1", "src/a.py:f2", "src/a.py:f3"],
        )],
        &["other/b.py:g", "other/x.py:y"],
        &[language("py", "ok", &["src/a.py", "src/c.py"])],
    );
    reach.cannot_speak_for = strings(&["src/a.py:f1", "src/a.py:f2"]);
    assert_eq!(
        reach_sentences(reaching(Some("src"), reach)),
        [
            "3 other definitions use what changed, directly or through others.",
            "2 more are outside src.",
            "For 2 files the engine cannot tell what uses them.",
            "For 2 definitions edited here the engine cannot tell what they now use.",
        ]
    );

    // Singular.
    let mut reach = reach_of(
        &[("src/a.py:f0", &["src/a.py:f1", "other/b.py:g"])],
        &[],
        &[language("py", "ok", &["src/c.py"])],
    );
    reach.cannot_speak_for = strings(&["src/a.py:f2"]);
    assert_eq!(
        reach_sentences(reaching(Some("src"), reach)),
        [
            "1 other definition uses what changed, directly or through others.",
            "1 more is outside src.",
            "For 1 file the engine cannot tell what uses it.",
            "For 1 definition edited here the engine cannot tell what it now uses.",
        ]
    );

    // Nothing reached, nothing else to say.
    let reach = reach_of(&[], &[], &all_covered());
    assert_eq!(
        reach_sentences(reaching(None, reach)),
        ["The engine found no other definition that uses what changed."]
    );
}

#[test]
fn no_sentence_of_users_when_no_dependency_half_was_had() {
    // The only language has no half: the engine never looked, so it says nothing of
    // what uses what changed; what it cannot tell is still said.
    // One block is present.
    let reach = reach_of(&[], &[], &[language("py", "none", &[])]);
    let defs = file("src/a.py", 1);
    let mut data = input(
        defs.clone(),
        defs,
        vec![item("src/a.py:f0", "body_changed", None)],
    );
    data.files = 1;
    data.reach = Some(reach);
    let told = reach_sentences(data);
    assert_eq!(told, ["For 1 file the engine cannot tell what uses it."]);

    // The opposite: a half was had and found nothing.
    let reach = reach_of(&[], &[], &[language("py", "ok", &[])]);
    assert_eq!(
        reach_sentences(reaching(None, reach)),
        ["The engine found no other definition that uses what changed."]
    );
}

#[test]
fn no_reach_no_sentence() {
    let data = two_commits();
    assert_eq!(
        sentences(&data),
        [
            "1 definition (a function, a class or the like) differs, in 1 of 3 files.",
            "1 was changed.",
            "All of it is in src.",
        ]
    );
    let (_, value) = written(&data);
    assert!(value["reach"].is_null());
    assert!(value["blocks"][0]["reach"].is_null());

    // With no item there is nothing to add to.
    let mut data = two_commits();
    data.items.clear();
    data.reach = Some(reach_of(&[], &[], &all_covered()));
    assert_eq!(sentences(&data), ["Nothing differs in the code."]);
}

// ---- the names as given, and the notes ----

#[test]
fn the_given_names_are_carried() {
    let mut data = two_commits();
    data.from_given = "v1".to_string();
    data.to_given = "HEAD~1".to_string();
    let described = describe(&data);
    assert_eq!(described.from_given, "v1");
    assert_eq!(described.to_given, "HEAD~1");
    assert_eq!(described.from, "main");
    assert_eq!(described.to, "feature");
}

#[test]
fn the_keys_are_in_their_order() {
    let (text, _) = written(&two_commits());
    let all = keys(&text);
    let at = |key: &str| all.iter().position(|k| k == key).unwrap();
    assert!(at("to") < at("from_given"));
    assert!(at("from_given") < at("to_given"));
    assert!(at("to_given") < at("within"));
    assert!(at("sentences") < at("notes"));
    assert!(at("notes") < at("counts"));
}

fn notes_of(reach: Reach) -> Vec<String> {
    describe(&reaching(None, reach)).notes
}

fn reach_with(languages: Vec<ReachLanguage>, inputs_changed: &[&str]) -> Reach {
    let mut reach = reach_of(&[], &[], &languages);
    reach.inputs_changed = strings(inputs_changed);
    reach
}

fn counted(name: &str, names: u64, unresolved: u64) -> ReachLanguage {
    ReachLanguage {
        names: Some(names),
        unresolved: Some(unresolved),
        ..language(name, "ok", &[])
    }
}

fn not_followed(name: &str, status: &str, reason: Option<&str>) -> ReachLanguage {
    ReachLanguage {
        reason: reason.map(str::to_string),
        ..language(name, status, &[])
    }
}

#[test]
fn no_reach_one_note() {
    let mut data = input(Vec::new(), Vec::new(), Vec::new());
    data.sources = Some(Sources::default());
    assert_eq!(
        describe(&data).notes,
        ["What this change reaches was not asked for (--deps)."]
    );
}

const NO_CODE: &str = "The code was left out (--no-code).";

#[test]
fn the_note_of_code_left_out() {
    // Without a reach: after the note of the reach.
    let notes = describe(&two_commits()).notes;
    assert_eq!(
        notes,
        [
            "What this change reaches was not asked for (--deps).",
            NO_CODE
        ]
    );
    // With a reach, after every other note, and alone when there is no other.
    let notes = notes_of(a_reach_of_three_notes());
    assert_eq!(notes.len(), 4);
    assert_eq!(notes.last().unwrap(), NO_CODE);
    let quiet = || reach_with(vec![counted("py", 10, 0)], &[]);
    assert_eq!(notes_of(quiet()), [NO_CODE]);
    // With the files' bytes there is none, reach or not.
    let mut data = two_commits();
    data.sources = Some(empty_sources(&["src/a.py"]));
    assert!(!describe(&data).notes.iter().any(|n| n == NO_CODE));
    let mut data = reaching(None, quiet());
    data.sources = Some(empty_sources(&["src/a.py"]));
    assert!(describe(&data).notes.is_empty());
    let mut data = reaching(None, a_reach_of_three_notes());
    data.sources = Some(empty_sources(&["src/a.py"]));
    assert_eq!(describe(&data).notes.len(), 3);
}

fn a_reach_of_three_notes() -> Reach {
    reach_with(
        vec![
            counted("py", 24744, 4996),
            not_followed("hs", "none", Some("no indexer for this language")),
        ],
        &["package.json", "uv.lock"],
    )
}

#[test]
fn the_notes_of_a_reach() {
    assert_eq!(
        notes_of(a_reach_of_three_notes()),
        [
            "py: 4996 of 24744 names could not be followed to a definition here. A use made through one of them is not counted.",
            "hs: what uses these files is not known (no indexer for this language).",
            "2 files the indexer reads were edited, so names it settles may have moved.",
            NO_CODE,
        ]
    );
}

#[test]
fn one_file_the_indexer_reads() {
    let notes = notes_of(reach_with(Vec::new(), &["package.json"]));
    assert_eq!(
        notes,
        [
            "1 file the indexer reads was edited, so names it settles may have moved.",
            NO_CODE
        ]
    );
}

#[test]
fn a_language_at_head() {
    let notes = notes_of(reach_with(vec![language("py", "head", &[])], &[]));
    assert_eq!(
        notes,
        [
            "py: uses are followed as they stood at the last commit, not in the edited files.",
            NO_CODE
        ]
    );
}

#[test]
fn a_status_with_no_reason_is_named() {
    let notes = notes_of(reach_with(vec![not_followed("py", "failed", None)], &[]));
    assert_eq!(
        notes,
        ["py: what uses these files is not known (failed).", NO_CODE]
    );
}

#[test]
fn nothing_to_say_no_note() {
    let covered = ["src/a.py", "src/c.py", "other/b.py"];
    let mut reach = reach_with(
        vec![counted("rs", 10, 0), language("py", "ok", &covered)],
        &[],
    );
    reach.cannot_speak_for = strings(&["src/a.py:f0", "src/a.py:f1"]);
    let mut data = reaching(None, reach);
    data.sources = Some(empty_sources(&["src/a.py"]));
    let described = describe(&data);
    let kept = described.reach.as_ref().unwrap();
    assert_eq!(kept.not_known.len(), 3);
    assert_eq!(kept.cannot_speak_for.len(), 2);
    assert!(described.notes.is_empty());
}

#[test]
fn every_number_in_a_note_is_a_count() {
    let reach = a_reach_of_three_notes();
    let allowed = [4996, 24744, reach.inputs_changed.len() as u64];
    for note in notes_of(reach) {
        for n in numbers(&note) {
            assert!(allowed.contains(&n), "{n} in {note}");
        }
    }
}

#[test]
fn a_reason_is_kept_as_it_is() {
    let reason = r#"<b>no & "half"</b>"#;
    let notes = notes_of(reach_with(
        vec![not_followed("py", "none", Some(reason))],
        &[],
    ));
    assert_eq!(
        notes,
        [
            format!("py: what uses these files is not known ({reason})."),
            NO_CODE.to_string()
        ]
    );
}

#[test]
fn the_note_says_not_known_exactly_when_the_reach_does() {
    for status in [
        "ok",
        "head",
        "none",
        "skipped",
        "unavailable",
        "no-such-status",
    ] {
        let described = describe(&reaching(
            None,
            reach_with(vec![not_followed("py", status, None)], &[]),
        ));
        let listed = !described.reach.as_ref().unwrap().not_known.is_empty();
        let noted = described
            .notes
            .iter()
            .any(|note| note.starts_with("py:") && note.contains("is not known"));
        assert_eq!(noted, listed, "{status}: {:?}", described.notes);
    }
}

// A file whose path changed is counted once, and one file reads "in the only file".

fn first_sentence(data: &Input) -> String {
    sentences(data).remove(0)
}

fn files_key(data: &Input) -> u64 {
    written(data).1["files"].as_u64().unwrap()
}

/// `old.py` becomes `new.py` among `other.py`, nothing else: the command counts 3.
fn renamed_among_others() -> Input {
    let a = vec![module("old.py", 1), module("other.py", 1)];
    let b = vec![module("new.py", 1), module("other.py", 1)];
    let items = vec![item("new.py", "moved", Some("old.py"))];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("old.py", "new.py")]);
    data.files = 3;
    data
}

#[test]
fn a_renamed_file_is_counted_once() {
    let data = renamed_among_others();
    assert_eq!(files_key(&data), 2);
    assert_eq!(
        first_sentence(&data),
        "1 definition (a function, a class or the like) differs, in 1 of 2 files."
    );
}

#[test]
fn a_removal_in_a_renamed_file_counts_with_the_moved_file() {
    let mut a = file("old.py", 2);
    a.push(module("other.py", 1));
    let mut b = vec![module("new.py", 1), def("new.py:f0", Some("new.py"), 10)];
    b.push(module("other.py", 1));
    let items = vec![
        item("new.py", "moved", Some("old.py")),
        item("old.py:f1", "removed", None),
    ];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("old.py", "new.py"), ("old.py:f0", "new.py:f0")]);
    data.files = 3;
    assert_eq!(files_key(&data), 2);
    assert_eq!(
        first_sentence(&data),
        "2 definitions (functions, classes and the like) differ, in 1 of 2 files."
    );
}

#[test]
fn the_only_file_is_said_so() {
    let defs = file("a.py", 3);
    let mut data = input(
        defs.clone(),
        defs.clone(),
        vec![item("a.py:f0", "body_changed", None)],
    );
    data.files = 1;
    assert_eq!(
        first_sentence(&data),
        "1 definition (a function, a class or the like) differs, in the only file."
    );
    data.items = vec![
        item("a.py:f0", "body_changed", None),
        item("a.py:f1", "body_changed", None),
        item("a.py:f2", "body_changed", None),
    ];
    assert_eq!(
        first_sentence(&data),
        "3 definitions (functions, classes and the like) differ, in the only file."
    );
}

#[test]
fn a_renamed_only_file_is_the_only_file() {
    let mut data = input(
        vec![module("old.py", 1)],
        vec![module("new.py", 1)],
        vec![item("new.py", "moved", Some("old.py"))],
    );
    data.carried = pairs(&[("old.py", "new.py")]);
    data.files = 2;
    assert_eq!(files_key(&data), 1);
    assert_eq!(
        first_sentence(&data),
        "1 definition (a function, a class or the like) differs, in the only file."
    );
}

#[test]
fn nothing_is_joined_when_the_old_path_is_still_a_file() {
    let mut data = renamed_among_others();
    data.b.push(module("old.py", 1));
    data.files = 4;
    assert_eq!(files_key(&data), 4);
    assert_eq!(
        first_sentence(&data),
        "1 definition (a function, a class or the like) differs, in 1 of 4 files."
    );
}

#[test]
fn nothing_is_joined_when_the_new_path_was_a_file() {
    let mut data = renamed_among_others();
    data.a.push(module("new.py", 1));
    data.files = 3;
    assert_eq!(files_key(&data), 3);
}

#[test]
fn a_file_that_came_into_the_path_does_not_lower_the_count() {
    // `old.py` is outside `src`, `src/new.py` inside: the command counted the paths
    // under `src` (2) and one more for the file outside that an item is at (`old.py`
    // holds no item address here, so only the two).
    let a = vec![module("old.py", 1), module("src/other.py", 1)];
    let b = vec![module("src/new.py", 1), module("src/other.py", 1)];
    let items = vec![item("src/new.py", "moved", Some("old.py"))];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("old.py", "src/new.py")]);
    data.within = Some("src".to_string());
    data.files = 2;
    assert_eq!(files_key(&data), 2);
    assert_eq!(
        first_sentence(&data),
        "1 definition (a function, a class or the like) differs, in 1 of 2 files."
    );
}

#[test]
fn a_file_renamed_inside_the_path_lowers_the_count() {
    let a = vec![module("src/old.py", 1), module("src/other.py", 1)];
    let b = vec![module("src/new.py", 1), module("src/other.py", 1)];
    let items = vec![item("src/new.py", "moved", Some("src/old.py"))];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("src/old.py", "src/new.py")]);
    data.within = Some("src".to_string());
    data.files = 3;
    assert_eq!(files_key(&data), 2);
}

#[test]
fn a_definition_moved_between_files_joins_no_file() {
    let a = vec![
        module("a.py", 1),
        def("a.py:f", Some("a.py"), 5),
        module("b.py", 1),
    ];
    let b = vec![
        module("a.py", 1),
        module("b.py", 1),
        def("b.py:f", Some("b.py"), 5),
    ];
    let mut data = input(a, b, vec![item("b.py:f", "moved", Some("a.py:f"))]);
    data.carried = pairs(&[("a.py:f", "b.py:f")]);
    data.files = 2;
    assert_eq!(files_key(&data), 2);
    assert_eq!(
        first_sentence(&data),
        "1 definition (a function, a class or the like) differs, in 1 of 2 files."
    );
}

#[test]
fn two_files_carried_to_one_path_join_once() {
    let a = vec![module("x.py", 1), module("y.py", 1), module("z.py", 1)];
    let b = vec![module("n.py", 1), module("z.py", 1)];
    let mut data = input(a, b, vec![item("n.py", "moved", Some("x.py"))]);
    data.carried = pairs(&[("x.py", "n.py"), ("y.py", "n.py")]);
    data.files = 4;
    assert_eq!(files_key(&data), 3);
}

#[test]
fn a_definition_that_became_a_file_joins_no_file() {
    // Only a file's own definition at each end makes a pair: a member at `A` going to a
    // whole file at `B`, and a whole file going to a member, join nothing.
    let a = vec![
        module("a.py", 1),
        def("a.py:f", Some("a.py"), 5),
        module("gone.py", 1),
    ];
    let b = vec![
        module("a.py", 1),
        module("c.py", 1),
        module("b.py", 1),
        def("b.py:g", Some("b.py"), 5),
    ];
    let mut data = input(a, b, vec![item("c.py", "moved", Some("a.py:f"))]);
    data.carried = pairs(&[("a.py:f", "c.py"), ("gone.py", "b.py:g")]);
    data.files = 4;
    assert_eq!(files_key(&data), 4);
}

#[test]
fn a_path_is_joined_to_the_first_new_path_only() {
    let a = vec![module("x.py", 1), module("z.py", 1)];
    let b = vec![module("n.py", 1), module("m.py", 1), module("z.py", 1)];
    let mut data = input(a, b, vec![item("n.py", "moved", Some("x.py"))]);
    data.carried = pairs(&[("x.py", "n.py"), ("x.py", "m.py")]);
    data.files = 4;
    assert_eq!(files_key(&data), 3);
}
