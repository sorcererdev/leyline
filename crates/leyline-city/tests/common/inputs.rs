//! Items and whole inputs built by hand, and the fixtures of `tests/layout.rs`.

use sorcerer_leyline_city::{Def, Input, Item, User};

use super::defs::{def, module};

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
        lines: None,
    }
}

pub fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(x, y)| (x.to_string(), y.to_string()))
        .collect()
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
    all.extend(changed_and_removed());
    all.extend(renamed());
    all.extend(one_address_twice());
    all.extend(across_the_edge());
    all
}

/// The fixtures of a change and of what was removed: a thing, a definition, a file.
fn changed_and_removed() -> Vec<(&'static str, Input)> {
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

    all
}

/// The fixtures of what was renamed or moved: a definition, a file, a directory, members.
fn renamed() -> Vec<(&'static str, Input)> {
    let mut all = Vec::new();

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

    all
}

/// The fixtures of two things at one address and of a removed member.
fn one_address_twice() -> Vec<(&'static str, Input)> {
    let mut all = Vec::new();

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

    all
}

/// The fixtures of a move across the edge of `within` and of kind and shape.
fn across_the_edge() -> Vec<(&'static str, Input)> {
    let mut all = Vec::new();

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

pub fn user(address: &str, direct: bool) -> User {
    User {
        address: address.to_string(),
        direct,
        through: None,
    }
}
