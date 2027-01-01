//! The lines of the description: rows by the number of each thing drawn, their sums
//! between files and between areas, and what is left out. Every expected row below was
//! worked out by hand from the rules.

mod common;

use common::{def, input, item, module, pairs};
use serde_json::{Value, json};

use sorcerer_leyline_city::domain::layout::{Line, Lines};
use sorcerer_leyline_city::{Def, Input, Reach, User, describe};

/// A line from `from` to `to` with counts `[call, inherits, other, import, implied]`.
fn line(from: &str, to: &str, counts: [u32; 5]) -> Line {
    let [call, inherits, other, import, implied] = counts;
    Line {
        from: from.to_string(),
        to: to.to_string(),
        call,
        inherits,
        other,
        import,
        implied,
    }
}

fn lines(between: Vec<Line>, unfollowed: &[(&str, u32)]) -> Lines {
    Lines {
        between,
        unfollowed: unfollowed
            .iter()
            .map(|(address, n)| (address.to_string(), *n))
            .collect(),
        not_certain: Vec::new(),
        not_yet: Vec::new(),
    }
}

/// The definitions of the tree "Kinds", with `a` and `b` as the paths of its two files
/// and `make` as the name of the last function of `b`.
fn kinds_defs(a: &str, b: &str, make: &str) -> Vec<Def> {
    let at = |path: &str, name: &str| format!("{path}:{name}");
    vec![
        module(a, 1),
        def(&at(a, "Base"), Some(a), 10),
        def(&at(a, "Base.__init__"), Some(&at(a, "Base")), 10),
        def(&at(a, "f"), Some(a), 10),
        module(b, 1),
        def(&at(b, "Sub"), Some(b), 10),
        def(&at(b, "Sub.run"), Some(&at(b, "Sub")), 10),
        def(&at(b, make), Some(b), 10),
    ]
}

/// The lines of the tree "Kinds", as the engine gives them (Task 3's first test).
fn kinds_lines(a: &str, b: &str) -> Lines {
    let at = |path: &str, name: &str| format!("{path}:{name}");
    let (base, init, f) = (at(a, "Base"), at(a, "Base.__init__"), at(a, "f"));
    let (sub, run, make) = (at(b, "Sub"), at(b, "Sub.run"), at(b, "make"));
    lines(
        vec![
            line(b, a, [0, 0, 0, 1, 0]),
            line(b, &base, [0, 0, 0, 1, 0]),
            line(b, &f, [0, 0, 0, 1, 0]),
            line(&sub, &base, [0, 1, 0, 0, 0]),
            line(&sub, &init, [0, 0, 0, 0, 1]),
            line(&run, &f, [1, 0, 1, 0, 0]),
            line(&make, &base, [1, 0, 0, 0, 0]),
            line(&make, &init, [0, 0, 0, 0, 1]),
        ],
        &[(&make, 1)],
    )
}

fn kinds() -> Input {
    let defs = kinds_defs("a.py", "b.py", "make");
    let mut data = input(defs.clone(), defs, vec![]);
    data.lines = Some(kinds_lines("a.py", "b.py"));
    data
}

fn areas() -> Input {
    let defs = kinds_defs("pkg/a.py", "app/b.py", "make");
    let mut data = input(defs.clone(), defs, vec![]);
    data.lines = Some(kinds_lines("pkg/a.py", "app/b.py"));
    data
}

fn beside() -> Input {
    let defs = vec![
        module("main.py", 1),
        def("main.py:run", Some("main.py"), 10),
        module("pkg/a.py", 1),
        def("pkg/a.py:f", Some("pkg/a.py"), 10),
    ];
    let mut data = input(defs.clone(), defs, vec![]);
    data.lines = Some(lines(
        vec![line("main.py:run", "pkg/a.py:f", [1, 0, 0, 0, 0])],
        &[],
    ));
    data
}

/// The tree "Kinds" with `b.py:make` renamed from `b.py:build`, and one line that names
/// the old address.
fn renamed() -> Input {
    let a = kinds_defs("a.py", "b.py", "build");
    let b = kinds_defs("a.py", "b.py", "make");
    let mut data = input(a, b, vec![item("b.py:make", "moved", Some("b.py:build"))]);
    data.carried = pairs(&[("b.py:build", "b.py:make")]);
    let mut given = kinds_lines("a.py", "b.py");
    given
        .between
        .push(line("b.py:build", "a.py:f", [1, 0, 0, 0, 0]));
    data.lines = Some(given);
    data
}

/// A present `a.py:f` and the outline of the `a.py:f` that was removed, at one address.
fn one_address_twice() -> Input {
    let a = vec![
        module("a.py", 1),
        def("a.py:f", Some("a.py"), 100),
        def("a.py:g", Some("a.py"), 10),
    ];
    let b = vec![module("a.py", 1), def("a.py:f", Some("a.py"), 10)];
    let items = vec![
        item("a.py:f", "removed", None),
        item("a.py:f", "moved", Some("a.py:g")),
    ];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("a.py:g", "a.py:f")]);
    data.lines = Some(lines(
        vec![line("a.py", "a.py:f", [1, 0, 0, 0, 0])],
        &[("a.py:f", 2)],
    ));
    data
}

/// Two lines between nested folders: `pkg/sub/a.py` uses `pkg/b.py`, and `a/b/c/x.py`
/// uses `a/d/y.py`.
fn nested() -> Input {
    let defs = vec![
        module("pkg/sub/a.py", 1),
        def("pkg/sub/a.py:g", Some("pkg/sub/a.py"), 10),
        module("pkg/b.py", 1),
        def("pkg/b.py:f", Some("pkg/b.py"), 10),
        module("a/b/c/x.py", 1),
        def("a/b/c/x.py:h", Some("a/b/c/x.py"), 10),
        module("a/d/y.py", 1),
        def("a/d/y.py:k", Some("a/d/y.py"), 10),
    ];
    let mut data = input(defs.clone(), defs, vec![]);
    data.lines = Some(lines(
        vec![
            line("pkg/sub/a.py:g", "pkg/b.py:f", [1, 0, 0, 0, 0]),
            line("a/b/c/x.py:h", "a/d/y.py:k", [0, 1, 0, 0, 0]),
        ],
        &[],
    ));
    data
}

/// The description of `data`, as written.
fn written(data: &Input) -> Value {
    serde_json::to_value(describe(data)).unwrap()
}

fn all_inputs() -> Vec<Input> {
    vec![
        kinds(),
        areas(),
        beside(),
        renamed(),
        one_address_twice(),
        nested(),
    ]
}

/// The rows of `key` in the lines of a description, as numbers.
fn rows(value: &Value, key: &str) -> Vec<Vec<u64>> {
    value["lines"][key]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            row.as_array()
                .unwrap()
                .iter()
                .map(|n| n.as_u64().unwrap())
                .collect()
        })
        .collect()
}

#[test]
fn the_small_tree_is_written_as_these_rows() {
    let value = written(&kinds());
    let blocks: Vec<&str> = value["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["address"].as_str().unwrap())
        .collect();
    assert_eq!(blocks, ["a.py", "b.py"]);
    let buildings: Vec<&str> = value["buildings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["address"].as_str().unwrap())
        .collect();
    assert_eq!(
        buildings,
        [
            "a.py:Base",
            "a.py:Base.__init__",
            "a.py:f",
            "b.py:Sub",
            "b.py:Sub.run",
            "b.py:make"
        ]
    );
    assert_eq!(
        value["lines"],
        json!({
            "between": [
                [1, 0, 0, 0, 0, 0, 1, 0],
                [1, 2, 0, 0, 0, 0, 1, 0],
                [1, 4, 0, 0, 0, 0, 1, 0],
                [5, 2, 1, 0, 1, 0, 0, 0],
                [5, 3, 0, 0, 0, 0, 0, 1],
                [6, 4, 2, 1, 0, 1, 0, 0],
                [7, 2, 1, 1, 0, 0, 0, 0],
                [7, 3, 0, 0, 0, 0, 0, 1]
            ],
            "files": [[1, 0, 4, 2, 1, 1, 3]],
            "areas": [],
            "left_out": 0,
            "unfollowed": [[7, 1]],
            "not_certain": [],
            "not_yet": []
        })
    );
}

#[test]
fn two_folders_give_one_row_of_areas() {
    let value = written(&areas());
    let districts: Vec<&str> = value["districts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["path"].as_str().unwrap())
        .collect();
    assert_eq!(districts, ["", "app", "pkg"]);
    assert_eq!(value["blocks"][0]["path"], "app/b.py");
    assert_eq!(value["blocks"][1]["path"], "pkg/a.py");
    assert_eq!(rows(&value, "areas"), [[0, 1, 0, 2, 4, 2, 1, 1, 3]]);
    assert_eq!(rows(&value, "files"), [[0, 1, 4, 2, 1, 1, 3]]);
}

#[test]
fn a_file_beside_a_folder_is_a_block_in_areas() {
    let value = written(&beside());
    assert_eq!(value["blocks"][0]["path"], "main.py");
    assert_eq!(value["blocks"][1]["path"], "pkg/a.py");
    assert_eq!(value["districts"][0]["path"], "");
    assert_eq!(value["districts"][1]["path"], "pkg");
    assert_eq!(rows(&value, "areas"), [[1, 0, 0, 1, 1, 1, 0, 0, 0]]);
    assert_eq!(rows(&value, "files"), [[0, 1, 1, 1, 0, 0, 0]]);
}

#[test]
fn nested_folders_meet_at_the_children_of_their_innermost_common_folder() {
    let value = written(&nested());
    let paths = |key: &str| -> Vec<String> {
        value[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x["path"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        paths("districts"),
        ["", "a", "a/b", "a/b/c", "a/d", "pkg", "pkg/sub"]
    );
    assert_eq!(
        paths("blocks"),
        ["a/b/c/x.py", "a/d/y.py", "pkg/b.py", "pkg/sub/a.py"]
    );
    // The innermost common folder of `a/b/c` and `a/d` is `a`: its children `a/b`
    // (district 2) and `a/d` (district 4), one inherits. That of `pkg/sub` and `pkg` is
    // `pkg`: its children `pkg/sub` (district 6) and the block `pkg/b.py` (block 2), one
    // call.
    assert_eq!(
        rows(&value, "areas"),
        [[0, 2, 0, 4, 1, 0, 1, 0, 0], [0, 6, 1, 2, 1, 1, 0, 0, 0]]
    );
    assert_eq!(
        rows(&value, "files"),
        [[0, 1, 1, 0, 1, 0, 0], [3, 2, 1, 1, 0, 0, 0]]
    );
}

/// The path of the file of each thing, by its number, and whether it is present.
fn things(value: &Value) -> Vec<(String, bool)> {
    let blocks = value["blocks"].as_array().unwrap();
    let buildings = value["buildings"].as_array().unwrap();
    blocks
        .iter()
        .chain(buildings)
        .map(|thing| {
            let address = thing["address"].as_str().unwrap();
            let path = address.split(':').next().unwrap().to_string();
            (path, thing["drawn"] == "present")
        })
        .collect()
}

/// Whether a file at `path` is under the area `(kind, number)` of a description.
fn under(value: &Value, path: &str, kind: u64, number: u64) -> bool {
    let n = number as usize;
    if kind == 1 {
        return value["blocks"][n]["path"] == path;
    }
    let dir = value["districts"][n]["path"].as_str().unwrap();
    dir.is_empty() || path.starts_with(&format!("{dir}/"))
}

#[test]
fn every_sum_is_the_sum_of_its_rows() {
    for data in all_inputs() {
        let value = written(&data);
        let things = things(&value);
        let between = rows(&value, "between");
        // The sum of the rows of `between` whose ends are in different files and for
        // which `holds` is true, in the columns uses to import.
        let sum = |holds: &dyn Fn(&str, &str) -> bool| -> Vec<u64> {
            let mut total = vec![0; 5];
            for row in &between {
                let (from, to) = (&things[row[0] as usize].0, &things[row[1] as usize].0);
                if from != to && holds(from, to) {
                    for (t, n) in total.iter_mut().zip(&row[2..7]) {
                        *t += n;
                    }
                }
            }
            total
        };
        for row in rows(&value, "files") {
            let expected =
                sum(&|from, to| under(&value, from, 1, row[0]) && under(&value, to, 1, row[1]));
            assert_eq!(row[2..], expected[..], "{row:?}");
        }
        for row in rows(&value, "areas") {
            let expected = sum(&|from, to| {
                under(&value, from, row[0], row[1]) && under(&value, to, row[2], row[3])
            });
            assert_eq!(row[4..], expected[..], "{row:?}");
        }
    }
}

#[test]
fn uses_is_call_plus_inherits_plus_other_in_every_row() {
    for data in all_inputs() {
        let value = written(&data);
        for (key, at) in [("between", 2), ("files", 2), ("areas", 4)] {
            for row in rows(&value, key) {
                assert_eq!(row[at], row[at + 1] + row[at + 2] + row[at + 3], "{row:?}");
            }
        }
    }
}

#[test]
fn a_line_ends_at_the_present_thing_and_never_at_an_outline() {
    for data in [renamed(), one_address_twice()] {
        let value = written(&data);
        let things = things(&value);
        assert!(things.iter().any(|(_, present)| !present), "an outline");
        for row in rows(&value, "between") {
            assert!(things[row[0] as usize].1, "{row:?}");
            assert!(things[row[1] as usize].1, "{row:?}");
        }
        for row in rows(&value, "unfollowed") {
            assert!(things[row[0] as usize].1, "{row:?}");
        }
    }
    // The line from the old address `b.py:build` has no present end and is left out.
    let value = written(&renamed());
    assert_eq!(value["buildings"][5]["address"], "b.py:build");
    assert_eq!(value["buildings"][5]["drawn"], "was");
    assert_eq!(rows(&value, "between").len(), 8);
    assert_eq!(value["lines"]["left_out"], 1);
    assert_eq!(rows(&value, "unfollowed"), [[8, 1]]);
    // At one address drawn twice, the line ends at the present thing, number 1.
    let value = written(&one_address_twice());
    assert_eq!(value["buildings"][0]["drawn"], "present");
    assert_eq!(value["buildings"][1]["address"], "a.py:f");
    assert_eq!(value["buildings"][1]["drawn"], "removed");
    assert_eq!(rows(&value, "between"), [[0, 1, 1, 1, 0, 0, 0, 0]]);
    assert_eq!(rows(&value, "unfollowed"), [[1, 2]]);
}

#[test]
fn with_a_path_only_lines_with_both_ends_drawn_are_given() {
    let mut data = areas();
    data.within = Some("app".to_string());
    let value = written(&data);
    assert_eq!(value["lines"]["between"], json!([]));
    assert_eq!(value["lines"]["files"], json!([]));
    assert_eq!(value["lines"]["areas"], json!([]));
    assert_eq!(value["lines"]["left_out"], 8);
}

fn through(address: &str, direct: bool, before: &str) -> User {
    User {
        address: address.to_string(),
        direct,
        through: Some(before.to_string()),
    }
}

#[test]
fn the_one_before_is_null_when_it_is_not_drawn() {
    let defs = vec![
        module("src/a.py", 1),
        def("src/a.py:f", Some("src/a.py"), 10),
        def("src/a.py:g", Some("src/a.py"), 10),
        def("src/a.py:h", Some("src/a.py"), 10),
        def("src/a.py:i", Some("src/a.py"), 10),
        module("other/b.py", 1),
        def("other/b.py:k", Some("other/b.py"), 10),
    ];
    let mut data = input(
        defs.clone(),
        defs,
        vec![item("src/a.py:f", "body_changed", None)],
    );
    data.within = Some("src".to_string());
    // `i` has no definition before it.
    let mut last = through("src/a.py:i", false, "src/a.py:g");
    last.through = None;
    data.reach = Some(Reach {
        basis: "meaning".to_string(),
        causes: vec![(
            "src/a.py:f".to_string(),
            vec![
                through("src/a.py:g", true, "src/a.py:f"),
                through("other/b.py:k", true, "src/a.py:f"),
                through("src/a.py:h", false, "other/b.py:k"),
                last,
            ],
        )],
        ..Reach::default()
    });
    let value = written(&data);
    let cause = &value["reach"]["causes"][0];
    assert_eq!(
        cause["definitions"],
        json!(["src/a.py:g", "src/a.py:h", "src/a.py:i"])
    );
    assert_eq!(cause["through"], json!(["src/a.py:f", null, null]));
}

#[test]
fn no_lines_is_null() {
    let defs = kinds_defs("a.py", "b.py", "make");
    let value = written(&input(defs.clone(), defs, vec![]));
    assert!(value.as_object().unwrap().contains_key("lines"));
    assert!(value["lines"].is_null());
}
