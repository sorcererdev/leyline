//! Helpers shared by the tests of this crate: small definitions, items and inputs.
#![allow(dead_code)]

use std::collections::BTreeMap;

use sorcerer_leyline_city::{Def, Input, Item, Sources, User};

/// A definition from its address, its parent and its size. A module has no parent.
pub fn def(address: &str, parent: Option<&str>, size: u32) -> Def {
    let path = address.split(':').next().unwrap().to_string();
    let own = match parent {
        None => String::new(),
        Some(_) => {
            let qualified = address.split_once(':').unwrap().1;
            qualified.rsplit('.').next().unwrap().to_string()
        }
    };
    let shape = format!(
        "{:064x}",
        address
            .bytes()
            .fold(7u64, |h, b| h.wrapping_mul(31).wrapping_add(u64::from(b)))
    );
    Def {
        address: address.to_string(),
        parent: parent.map(str::to_string),
        own,
        path,
        kind: if parent.is_none() {
            "module"
        } else {
            "function"
        }
        .to_string(),
        language: "py".to_string(),
        shape,
        size,
        start_byte: 0,
        end_byte: 0,
        start_line: 0,
        end_line: 0,
    }
}

/// A definition of `source` with its four places: its bytes begin at the first `first`
/// in `source` and end after the first `last` from there. `first` and `last` are the
/// texts its first and last line hold.
pub fn placed(address: &str, parent: Option<&str>, source: &str, first: &str, last: &str) -> Def {
    let start = source.find(first).unwrap();
    let end = start + source[start..].find(last).unwrap() + last.len();
    let line = |at: usize| 1 + source[..at].matches('\n').count() as u32;
    Def {
        start_byte: start as u32,
        end_byte: end as u32,
        start_line: line(start),
        end_line: line(end),
        ..def(address, parent, 10)
    }
}

/// A module whose bytes are the whole of `source`. Its last line is counted as the
/// engine counts it: a final line feed ends the last line and starts none.
pub fn whole(path: &str, source: &str) -> Def {
    let unterminated = usize::from(!source.ends_with('\n'));
    Def {
        start_byte: 0,
        end_byte: source.len() as u32,
        start_line: 1,
        end_line: (source.matches('\n').count() + unterminated).max(1) as u32,
        ..module(path, 10)
    }
}

pub fn item(address: &str, change: &str, from: Option<&str>) -> Item {
    Item {
        address: address.to_string(),
        from: from.map(str::to_string),
        kind: "function".to_string(),
        change: change.to_string(),
        guess: None,
    }
}

pub fn input(a: Vec<Def>, b: Vec<Def>, items: Vec<Item>) -> Input {
    Input {
        from: "A".to_string(),
        to: "B".to_string(),
        from_given: "a-name".to_string(),
        to_given: "b-name".to_string(),
        within: None,
        a,
        b,
        items,
        carried: Vec::new(),
        files: 0,
        files_not_read: 0,
        folder: None,
        reach: None,
        sources: None,
    }
}

pub fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(x, y)| (x.to_string(), y.to_string()))
        .collect()
}

pub fn module(path: &str, size: u32) -> Def {
    def(path, None, size)
}

pub fn renamed_directory() -> Input {
    let a = vec![module("old/x.py", 40), module("old/y.py", 40)];
    let b = vec![module("new/x.py", 40), module("new/y.py", 40)];
    let items = vec![
        item("new/x.py", "moved", Some("old/x.py")),
        item("new/y.py", "moved", Some("old/y.py")),
    ];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("old/x.py", "new/x.py"), ("old/y.py", "new/y.py")]);
    data
}

pub fn moved_file_with_a_class(member_at_b: &str, items: Vec<Item>, pair: (&str, &str)) -> Input {
    let a = vec![
        module("a.py", 1),
        def("a.py:C", Some("a.py"), 1),
        def("a.py:C.f", Some("a.py:C"), 40),
    ];
    let b = vec![
        module("b.py", 1),
        def("b.py:C", Some("b.py"), 1),
        def(member_at_b, Some("b.py:C"), 40),
    ];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("a.py", "b.py"), ("a.py:C", "b.py:C"), pair]);
    data
}

/// Every input of `tests/layout.rs` that carries items naming things drawn, each with
/// a label. (The one whose items name nothing is left out: nothing is drawn for them.)
pub fn fixtures() -> Vec<(&'static str, Input)> {
    let mut all = Vec::new();

    let defs = vec![
        module("a.py", 1),
        def("a.py:f", Some("a.py"), 10),
        def("a.py:g", Some("a.py"), 10),
    ];
    let items = vec![
        item("a.py:f", "body_changed", None),
        item("a.py", "body_changed", None),
    ];
    all.push(("a thing with a change", input(defs.clone(), defs, items)));

    let a = vec![module("a.py", 1), def("a.py:f", Some("a.py"), 100)];
    let b = vec![module("a.py", 1)];
    all.push((
        "a removed definition",
        input(a, b, vec![item("a.py:f", "removed", None)]),
    ));

    let a = vec![module("old.py", 1), def("old.py:f", Some("old.py"), 10)];
    let items = vec![
        item("old.py", "removed", None),
        item("old.py:f", "removed", None),
    ];
    all.push(("a removed file", input(a, vec![], items)));

    let a = vec![module("a.py", 1), def("a.py:f", Some("a.py"), 400)];
    let b = vec![module("a.py", 1), def("a.py:g", Some("a.py"), 40)];
    let mut data = input(a, b, vec![item("a.py:g", "moved", Some("a.py:f"))]);
    data.carried = pairs(&[("a.py:f", "a.py:g")]);
    all.push(("a renamed definition", data));

    let a = vec![
        module("a.py", 1),
        def("a.py:f", Some("a.py"), 10),
        def("a.py:g", Some("a.py"), 10),
    ];
    let b = vec![
        module("b.py", 1),
        def("b.py:f", Some("b.py"), 10),
        def("b.py:g", Some("b.py"), 10),
    ];
    let mut data = input(a, b, vec![item("b.py", "moved", Some("a.py"))]);
    data.carried = pairs(&[("a.py", "b.py"), ("a.py:f", "b.py:f"), ("a.py:g", "b.py:g")]);
    all.push(("a renamed file", data));

    all.push(("a renamed directory", renamed_directory()));

    let items = vec![
        item("b.py", "moved", Some("a.py")),
        item("b.py:C.g", "moved", Some("a.py:C.f")),
    ];
    all.push((
        "a method renamed in a moved file",
        moved_file_with_a_class("b.py:C.g", items, ("a.py:C.f", "b.py:C.g")),
    ));

    let items = vec![
        item("b.py", "moved", Some("a.py")),
        item("b.py:C.f", "body_changed", Some("a.py:C.f")),
    ];
    all.push((
        "a member changed in a moved file",
        moved_file_with_a_class("b.py:C.f", items, ("a.py:C.f", "b.py:C.f")),
    ));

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
    all.push(("two things at one address", data));

    let a = vec![
        module("a.py", 1),
        def("a.py:C", Some("a.py"), 1),
        def("a.py:C.old", Some("a.py:C"), 10),
    ];
    let b = vec![module("a.py", 1), def("a.py:C", Some("a.py"), 1)];
    all.push((
        "a removed member",
        input(a, b, vec![item("a.py:C.old", "removed", None)]),
    ));

    let a = vec![
        module("tests/t.py", 1),
        def("tests/t.py:f", Some("tests/t.py"), 10),
        def("tests/t.py:g", Some("tests/t.py"), 10),
    ];
    let b = vec![
        module("src/a.py", 1),
        def("src/a.py:f", Some("src/a.py"), 10),
        module("tests/t.py", 1),
        def("tests/t.py:g", Some("tests/t.py"), 10),
    ];
    let items = vec![item("src/a.py:f", "moved", Some("tests/t.py:f"))];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("tests/t.py:f", "src/a.py:f")]);
    data.within = Some("src".to_string());
    all.push(("a move across the edge of within", data));

    let mut old = def("a.py:f", Some("a.py"), 10);
    old.kind = "method".to_string();
    let a = vec![module("a.py", 1), old, def("a.py:h", Some("a.py"), 10)];
    let b = vec![
        module("a.py", 1),
        def("a.py:g", Some("a.py"), 10),
        def("a.py:h", Some("a.py"), 10),
    ];
    let items = vec![
        item("a.py:g", "moved", Some("a.py:f")),
        item("a.py:h", "removed", None),
    ];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("a.py:f", "a.py:g")]);
    all.push(("kind and shape", data));

    all
}

pub const SHOP: &str = "import os

class Shop:
    def open(self):
        return 1

    def close(self):
        return 2
";

/// The definitions of a file whose text is `SHOP` or one like it: the module, `Shop`,
/// `Shop.open` and `Shop.close`. `first` is the text of `Shop`'s first line and `body`
/// the text of the last line of `Shop.open`.
pub fn shop(path: &str, source: &str, first: &str, body: &str) -> Vec<Def> {
    let class = format!("{path}:Shop");
    vec![
        placed(
            path,
            None,
            source,
            source.lines().next().unwrap(),
            "return 2",
        ),
        placed(&class, Some(path), source, first, "return 2"),
        placed(
            &format!("{class}.open"),
            Some(&class),
            source,
            "def open(self):",
            body,
        ),
        placed(
            &format!("{class}.close"),
            Some(&class),
            source,
            "def close(self):",
            "return 2",
        ),
    ]
}

pub fn files(list: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    list.iter()
        .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
        .collect()
}

pub fn sources(a: &[(&str, &str)], b: &[(&str, &str)]) -> Sources {
    Sources {
        a: files(a),
        b: files(b),
    }
}

pub fn with_sources(mut data: Input, given: Sources) -> Input {
    data.sources = Some(given);
    data
}

/// Each of `paths` with no bytes, at both ends.
pub fn empty_sources(paths: &[&str]) -> Sources {
    let empty = || {
        paths
            .iter()
            .map(|path| (path.to_string(), Vec::new()))
            .collect()
    };
    Sources {
        a: empty(),
        b: empty(),
    }
}

/// A file `a.txt` whose text is `text` at `B`, its module added.
pub fn one_file(text: &str) -> Input {
    let data = input(
        vec![],
        vec![whole("a.txt", text)],
        vec![item("a.txt", "added", None)],
    );
    with_sources(data, sources(&[], &[("a.txt", text)]))
}

/// `count` lines, `line 0` to `line {count - 1}`, each ended by a line feed; a line whose
/// index is in `changed` is written otherwise.
pub fn numbered(count: usize, changed: &[usize]) -> String {
    (0..count)
        .map(|i| match changed.contains(&i) {
            true => format!("changed {i}\n"),
            false => format!("line {i}\n"),
        })
        .collect()
}

pub fn user(address: &str, direct: bool) -> User {
    User {
        address: address.to_string(),
        direct,
    }
}
