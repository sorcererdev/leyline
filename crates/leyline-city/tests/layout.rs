//! The layout of two revisions: which things are drawn and where every rectangle goes.
//! Every expected rectangle below was worked out by hand from the rules.

use sorcerer_leyline_city::{At, Def, Drawn, Input, Item, Placed, Thing, layout};

/// A definition from its address, its parent and its size. A module has no parent.
fn def(address: &str, parent: Option<&str>, size: u32) -> Def {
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
    }
}

fn item(address: &str, change: &str, from: Option<&str>) -> Item {
    Item {
        address: address.to_string(),
        from: from.map(str::to_string),
        kind: "function".to_string(),
        change: change.to_string(),
        guess: None,
    }
}

fn input(a: Vec<Def>, b: Vec<Def>, items: Vec<Item>) -> Input {
    Input {
        from: "A".to_string(),
        to: "B".to_string(),
        within: None,
        a,
        b,
        items,
        carried: Vec::new(),
        files: 0,
        files_not_read: 0,
        folder: None,
        reach: None,
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(x, y)| (x.to_string(), y.to_string()))
        .collect()
}

fn inside(inner: At, outer: At, border: u32) -> bool {
    inner[0] >= outer[0] + border
        && inner[1] >= outer[1] + border
        && inner[0] + inner[2] + border <= outer[0] + outer[2]
        && inner[1] + inner[3] + border <= outer[1] + outer[3]
}

fn apart(p: At, q: At) -> bool {
    p[0] + p[2] <= q[0] || q[0] + q[2] <= p[0] || p[1] + p[3] <= q[1] || q[1] + q[3] <= p[1]
}

/// What a rectangle of the result is.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Root,
    District,
    Block,
    Lot,
    Plain,
}

/// Lays out, checks what holds for every result, and returns it.
fn check(input: &Input) -> Placed {
    let placed = layout(input);
    assert_eq!(placed, layout(input), "two calls differ");

    let mut all: Vec<(String, Role, At)> = Vec::new();
    for (path, at) in &placed.districts {
        let role = if path.is_empty() {
            Role::Root
        } else {
            Role::District
        };
        all.push((path.clone(), role, *at));
    }
    for t in &placed.blocks {
        assert!(!t.lot, "a block is not a lot: {}", t.address);
        all.push((t.address.clone(), Role::Block, t.at));
    }
    for t in &placed.buildings {
        all.push((
            t.address.clone(),
            if t.lot { Role::Lot } else { Role::Plain },
            t.at,
        ));
    }
    assert_eq!(placed.districts[0].0, "", "the root comes first");
    assert_eq!(
        placed.districts[0].1[..2],
        [0, 0],
        "the root is at the origin"
    );
    assert_eq!(placed.districts[0].1[2..], placed.size, "size is the root");
    let border = |role: Role| match role {
        Role::Root => 0,
        Role::District => 2,
        Role::Block | Role::Lot => 1,
        Role::Plain => u32::MAX,
    };
    for (i, (name, role, p)) in all.iter().enumerate() {
        assert!(
            p[0] + p[2] <= placed.size[0] && p[1] + p[3] <= placed.size[1],
            "{name} lies outside the map"
        );
        let mut holds = false;
        for (j, (other, orole, q)) in all.iter().enumerate() {
            if i == j {
                continue;
            }
            if apart(*p, *q) {
                continue;
            }
            if *role == Role::Root || *orole == Role::Root {
                // The root is the map: everything lies in it, whatever its size.
                continue;
            }
            if inside(*q, *p, 0) {
                // `q` lies within `p`: `p` stands around it.
                holds = true;
                assert!(
                    *role != Role::Plain && inside(*q, *p, border(*role)),
                    "{other} is not inside {name} by its border"
                );
            } else {
                assert!(
                    inside(*p, *q, 0),
                    "{name} and {other} overlap without one holding the other"
                );
            }
        }
        if *role == Role::Lot {
            assert!(holds, "{name} is a lot and holds nothing");
        }
        if *role == Role::Plain {
            assert!(!holds, "{name} is not a lot and holds something");
        }
    }
    placed
}

fn block<'a>(placed: &'a Placed, address: &str, drawn: Drawn) -> &'a Thing {
    placed
        .blocks
        .iter()
        .find(|t| t.address == address && t.drawn == drawn)
        .unwrap_or_else(|| panic!("no block {address} {drawn:?}: {placed:#?}"))
}

fn building<'a>(placed: &'a Placed, address: &str, drawn: Drawn) -> &'a Thing {
    placed
        .buildings
        .iter()
        .find(|t| t.address == address && t.drawn == drawn)
        .unwrap_or_else(|| panic!("no building {address} {drawn:?}: {placed:#?}"))
}

fn module(path: &str, size: u32) -> Def {
    def(path, None, size)
}

#[test]
fn three_buildings_in_one_file() {
    let defs = vec![
        module("a.py", 1),
        def("a.py:f", Some("a.py"), 10),
        def("a.py:g", Some("a.py"), 100),
        def("a.py:h", Some("a.py"), 20),
    ];
    let placed = check(&input(defs.clone(), defs, vec![]));
    assert_eq!(placed.size, [7, 8]);
    assert_eq!(placed.blocks.len(), 1);
    assert_eq!(placed.blocks[0].at, [0, 0, 7, 8]);
    assert_eq!(placed.buildings.len(), 3);
    assert_eq!(placed.buildings[0].address, "a.py:f");
    assert_eq!(placed.buildings[0].at, [1, 1, 1, 1]);
    assert_eq!(placed.buildings[1].address, "a.py:g");
    assert_eq!(placed.buildings[1].at, [3, 1, 3, 3]);
    assert_eq!(placed.buildings[2].address, "a.py:h");
    assert_eq!(placed.buildings[2].at, [1, 5, 2, 2]);
    for t in placed.blocks.iter().chain(&placed.buildings) {
        assert_eq!(t.drawn, Drawn::Present);
        assert_eq!(t.change, None);
        assert_eq!(t.now, None);
    }
}

#[test]
fn the_steps_of_a_footprint() {
    let steps = [
        (1, 1),
        (16, 1),
        (17, 2),
        (64, 2),
        (65, 3),
        (144, 3),
        (145, 4),
        (100_000, 12),
    ];
    for (size, side) in steps {
        let defs = vec![module("a.py", 1), def("a.py:f", Some("a.py"), size)];
        let placed = check(&input(defs.clone(), defs, vec![]));
        assert_eq!(placed.buildings[0].at, [1, 1, side, side], "size {size}");
        assert_eq!(
            placed.blocks[0].at,
            [0, 0, side + 2, side + 2],
            "size {size}"
        );
    }
}

#[test]
fn a_class_is_a_lot_around_its_members() {
    let defs = vec![
        module("a.py", 1),
        def("a.py:C", Some("a.py"), 1),
        def("a.py:C.m", Some("a.py:C"), 16),
        def("a.py:C.n", Some("a.py:C"), 17),
    ];
    let placed = check(&input(defs.clone(), defs, vec![]));
    let class = building(&placed, "a.py:C", Drawn::Present);
    assert!(class.lot);
    // m is 1x1 and n is 2x2, side by side (target 4): 4x2 inside a border of 1.
    assert_eq!(class.at, [1, 1, 6, 4]);
    assert_eq!(
        building(&placed, "a.py:C.m", Drawn::Present).at,
        [2, 2, 1, 1]
    );
    assert_eq!(
        building(&placed, "a.py:C.n", Drawn::Present).at,
        [4, 2, 2, 2]
    );
    assert!(!building(&placed, "a.py:C.m", Drawn::Present).lot);
    assert_eq!(placed.blocks[0].at, [0, 0, 8, 6]);

    let alone = vec![module("b.py", 1), def("b.py:D", Some("b.py"), 40)];
    let placed = check(&input(alone.clone(), alone, vec![]));
    let class = building(&placed, "b.py:D", Drawn::Present);
    assert!(!class.lot);
    assert_eq!(class.at, [1, 1, 2, 2]);
}

#[test]
fn directories_first_then_files_by_name() {
    let defs = vec![
        module("b.py", 40),
        module("a/x.py", 40),
        module("a/y.py", 40),
        module("c/z.py", 40),
    ];
    let placed = check(&input(defs.clone(), defs, vec![]));
    assert_eq!(placed.size, [18, 20]);
    assert_eq!(
        placed.districts,
        vec![
            (String::new(), [0, 0, 18, 20]),
            ("a".to_string(), [0, 0, 8, 14]),
            ("c".to_string(), [10, 0, 8, 8]),
        ]
    );
    let at = |path: &str| block(&placed, path, Drawn::Present).at;
    assert_eq!(at("a/x.py"), [2, 2, 4, 4]);
    assert_eq!(at("a/y.py"), [2, 8, 4, 4]);
    assert_eq!(at("c/z.py"), [12, 2, 4, 4]);
    assert_eq!(at("b.py"), [0, 16, 4, 4]);
    let paths: Vec<&str> = placed.blocks.iter().map(|t| t.address.as_str()).collect();
    assert_eq!(paths, ["a/x.py", "a/y.py", "b.py", "c/z.py"]);
}

#[test]
fn a_file_with_only_its_module() {
    let defs = vec![module("a.py", 40)];
    let placed = check(&input(defs.clone(), defs, vec![]));
    assert_eq!(placed.size, [4, 4]);
    assert_eq!(placed.districts, vec![(String::new(), [0, 0, 4, 4])]);
    assert_eq!(placed.blocks.len(), 1);
    assert_eq!(placed.blocks[0].at, [0, 0, 4, 4]);
    assert!(placed.buildings.is_empty());
}

#[test]
fn an_item_gives_its_thing_its_change() {
    let defs = vec![
        module("a.py", 1),
        def("a.py:f", Some("a.py"), 10),
        def("a.py:g", Some("a.py"), 10),
    ];
    let items = vec![
        item("a.py:f", "body_changed", None),
        item("a.py", "body_changed", None),
    ];
    let placed = check(&input(defs.clone(), defs, items));
    assert_eq!(placed.blocks[0].change.as_deref(), Some("body_changed"));
    assert_eq!(
        building(&placed, "a.py:f", Drawn::Present)
            .change
            .as_deref(),
        Some("body_changed")
    );
    assert_eq!(building(&placed, "a.py:g", Drawn::Present).change, None);
    assert_eq!(placed.blocks[0].at, [0, 0, 5, 3]);
    assert_eq!(building(&placed, "a.py:g", Drawn::Present).at, [3, 1, 1, 1]);
}

#[test]
fn a_removed_definition_is_an_outline_where_it_stood() {
    let a = vec![module("a.py", 1), def("a.py:f", Some("a.py"), 100)];
    let b = vec![module("a.py", 1)];
    let placed = check(&input(a, b, vec![item("a.py:f", "removed", None)]));
    let gone = building(&placed, "a.py:f", Drawn::Removed);
    assert_eq!(gone.change.as_deref(), Some("removed"));
    assert_eq!(gone.at, [1, 1, 3, 3]);
    assert!(!gone.lot);
    let home = block(&placed, "a.py", Drawn::Present);
    assert_eq!(home.at, [0, 0, 5, 5]);
    assert_eq!(home.change, None);
    assert_eq!(placed.buildings.len(), 1);
}

#[test]
fn a_removed_file_keeps_its_place() {
    let a = vec![module("old.py", 1), def("old.py:f", Some("old.py"), 10)];
    let items = vec![
        item("old.py", "removed", None),
        item("old.py:f", "removed", None),
    ];
    let placed = check(&input(a, vec![], items));
    let home = block(&placed, "old.py", Drawn::Removed);
    assert_eq!(home.change.as_deref(), Some("removed"));
    assert_eq!(home.at, [0, 0, 3, 3]);
    let gone = building(&placed, "old.py:f", Drawn::Removed);
    assert_eq!(gone.at, [1, 1, 1, 1]);
    assert_eq!(placed.blocks.len(), 1);
    assert_eq!(placed.buildings.len(), 1);
    assert_eq!(placed.size, [3, 3]);
}

#[test]
fn a_renamed_definition_is_drawn_twice_and_joined() {
    // At A the definition is large; the outline takes the size it has now.
    let a = vec![module("a.py", 1), def("a.py:f", Some("a.py"), 400)];
    let b = vec![module("a.py", 1), def("a.py:g", Some("a.py"), 40)];
    let mut data = input(a, b, vec![item("a.py:g", "moved", Some("a.py:f"))]);
    data.carried = pairs(&[("a.py:f", "a.py:g")]);
    let placed = check(&data);
    let now = building(&placed, "a.py:g", Drawn::Present);
    assert_eq!(now.change.as_deref(), Some("moved"));
    assert_eq!(now.at, [4, 1, 2, 2]);
    let was = building(&placed, "a.py:f", Drawn::Was);
    assert_eq!(was.now.as_deref(), Some("a.py:g"));
    assert_eq!(was.change, None);
    assert_eq!(was.at, [1, 1, 2, 2]);
    assert_eq!(placed.blocks[0].at, [0, 0, 7, 4]);
    assert_eq!(placed.buildings.len(), 2);
}

#[test]
fn a_renamed_file_is_one_outlined_block() {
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
    let placed = check(&data);
    let was = block(&placed, "a.py", Drawn::Was);
    assert_eq!(was.now.as_deref(), Some("b.py"));
    let now = block(&placed, "b.py", Drawn::Present);
    assert_eq!(now.change.as_deref(), Some("moved"));
    // 5 wide and 3 high: two 1x1 buildings 1 apart, inside a border of 1.
    assert_eq!(now.at, [0, 5, 5, 3]);
    assert_eq!(was.at, [0, 0, 5, 3]);
    assert_eq!(placed.size, [5, 8]);
    assert_eq!(placed.buildings.len(), 2);
    assert!(placed.buildings.iter().all(|t| t.drawn == Drawn::Present));
}

fn renamed_directory() -> Input {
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

#[test]
fn a_renamed_directory_takes_its_area_twice() {
    let placed = check(&renamed_directory());
    assert_eq!(placed.size, [18, 14]);
    assert_eq!(
        placed.districts,
        vec![
            (String::new(), [0, 0, 18, 14]),
            ("new".to_string(), [0, 0, 8, 14]),
            ("old".to_string(), [10, 0, 8, 14]),
        ]
    );
    let was = block(&placed, "old/x.py", Drawn::Was);
    assert_eq!(was.now.as_deref(), Some("new/x.py"));
    assert_eq!(was.at, [12, 2, 4, 4]);
    assert_eq!(block(&placed, "old/y.py", Drawn::Was).at, [12, 8, 4, 4]);
    assert_eq!(block(&placed, "new/x.py", Drawn::Present).at, [2, 2, 4, 4]);
    assert_eq!(block(&placed, "new/y.py", Drawn::Present).at, [2, 8, 4, 4]);
}

fn moved_file_with_a_class(member_at_b: &str, items: Vec<Item>, pair: (&str, &str)) -> Input {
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

#[test]
fn a_method_renamed_in_a_file_that_moved() {
    let items = vec![
        item("b.py", "moved", Some("a.py")),
        item("b.py:C.g", "moved", Some("a.py:C.f")),
    ];
    let placed = check(&moved_file_with_a_class(
        "b.py:C.g",
        items,
        ("a.py:C.f", "b.py:C.g"),
    ));
    assert_eq!(placed.size, [6, 14]);
    let was = block(&placed, "a.py", Drawn::Was);
    assert_eq!(was.now.as_deref(), Some("b.py"));
    assert_eq!(was.at, [0, 0, 6, 6]);
    let carried = building(&placed, "a.py:C", Drawn::Carried);
    assert_eq!(carried.now.as_deref(), Some("b.py:C"));
    assert!(carried.lot);
    assert_eq!(carried.at, [1, 1, 4, 4]);
    let member = building(&placed, "a.py:C.f", Drawn::Was);
    assert_eq!(member.now.as_deref(), Some("b.py:C.g"));
    assert_eq!(member.at, [2, 2, 2, 2]);
    // The present side holds only what is there now.
    assert_eq!(block(&placed, "b.py", Drawn::Present).at, [0, 8, 6, 6]);
    assert_eq!(building(&placed, "b.py:C", Drawn::Present).at, [1, 9, 4, 4]);
    assert_eq!(
        building(&placed, "b.py:C.g", Drawn::Present).at,
        [2, 10, 2, 2]
    );
    assert_eq!(placed.buildings.len(), 4);
}

#[test]
fn a_member_changed_in_a_file_that_moved_has_no_outline() {
    let items = vec![
        item("b.py", "moved", Some("a.py")),
        item("b.py:C.f", "body_changed", Some("a.py:C.f")),
    ];
    let placed = check(&moved_file_with_a_class(
        "b.py:C.f",
        items,
        ("a.py:C.f", "b.py:C.f"),
    ));
    let member = building(&placed, "b.py:C.f", Drawn::Present);
    assert_eq!(member.change.as_deref(), Some("body_changed"));
    assert_eq!(member.at, [2, 10, 2, 2]);
    let outlined: Vec<&Thing> = placed
        .blocks
        .iter()
        .chain(&placed.buildings)
        .filter(|t| t.drawn != Drawn::Present)
        .collect();
    assert_eq!(outlined.len(), 1);
    assert_eq!(outlined[0].address, "a.py");
    assert_eq!(outlined[0].drawn, Drawn::Was);
    // Nothing inside it, so exactly the size of the block it is now.
    assert_eq!(outlined[0].at, [0, 0, 6, 6]);
    assert_eq!(placed.buildings.len(), 2);
}

#[test]
fn two_things_at_one_address() {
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
    let placed = check(&data);
    assert_eq!(placed.buildings.len(), 3);
    let order: Vec<(&str, Drawn)> = placed
        .buildings
        .iter()
        .map(|t| (t.address.as_str(), t.drawn))
        .collect();
    assert_eq!(
        order,
        [
            ("a.py:f", Drawn::Present),
            ("a.py:f", Drawn::Removed),
            ("a.py:g", Drawn::Was)
        ]
    );
    let present = &placed.buildings[0];
    assert_eq!(present.change.as_deref(), Some("moved"));
    assert_eq!(present.at, [1, 1, 1, 1]);
    let removed = &placed.buildings[1];
    assert_eq!(removed.change.as_deref(), Some("removed"));
    assert_eq!(removed.at, [3, 1, 3, 3]);
    let was = &placed.buildings[2];
    assert_eq!(was.now.as_deref(), Some("a.py:f"));
    assert_eq!(was.change, None);
    assert_eq!(was.at, [1, 5, 1, 1]);
    assert_eq!(placed.blocks[0].at, [0, 0, 7, 7]);
}

#[test]
fn a_removed_member_of_a_class_that_stays() {
    let a = vec![
        module("a.py", 1),
        def("a.py:C", Some("a.py"), 1),
        def("a.py:C.old", Some("a.py:C"), 10),
    ];
    let b = vec![module("a.py", 1), def("a.py:C", Some("a.py"), 1)];
    let placed = check(&input(a, b, vec![item("a.py:C.old", "removed", None)]));
    let class = building(&placed, "a.py:C", Drawn::Present);
    assert!(class.lot);
    assert_eq!(class.at, [1, 1, 3, 3]);
    let gone = building(&placed, "a.py:C.old", Drawn::Removed);
    assert_eq!(gone.at, [2, 2, 1, 1]);
    assert_eq!(placed.blocks[0].at, [0, 0, 5, 5]);
}

#[test]
fn within_keeps_the_files_under_the_path() {
    let defs = vec![
        module("src/a.py", 1),
        def("src/a.py:f", Some("src/a.py"), 10),
        module("tests/t.py", 1),
        def("tests/t.py:g", Some("tests/t.py"), 10),
    ];
    let mut data = input(defs.clone(), defs, vec![]);
    data.within = Some("src".to_string());
    let placed = check(&data);
    assert_eq!(placed.blocks.len(), 1);
    assert_eq!(placed.blocks[0].address, "src/a.py");
    assert_eq!(placed.blocks[0].at, [2, 2, 3, 3]);
    assert_eq!(placed.buildings.len(), 1);
    assert_eq!(placed.buildings[0].address, "src/a.py:f");
    assert_eq!(placed.buildings[0].at, [3, 3, 1, 1]);
    let names: Vec<&str> = placed.districts.iter().map(|d| d.0.as_str()).collect();
    assert_eq!(names, ["", "src"]);
    assert_eq!(placed.size, [7, 7]);
}

#[test]
fn a_move_across_the_edge_of_within() {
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
    let placed = check(&data);
    let now = building(&placed, "src/a.py:f", Drawn::Present);
    assert_eq!(now.change.as_deref(), Some("moved"));
    assert_eq!(now.at, [3, 3, 1, 1]);
    // The old place is drawn in its file, which is drawn present holding it alone.
    let edge = block(&placed, "tests/t.py", Drawn::Present);
    assert_eq!(edge.at, [2, 11, 3, 3]);
    let was = building(&placed, "tests/t.py:f", Drawn::Was);
    assert_eq!(was.now.as_deref(), Some("src/a.py:f"));
    assert_eq!(was.at, [3, 12, 1, 1]);
    assert_eq!(placed.buildings.len(), 2);
    assert_eq!(placed.blocks.len(), 2);
    assert_eq!(placed.size, [7, 16]);
}

#[test]
fn nothing_changed() {
    let defs = vec![
        module("a.py", 1),
        def("a.py:C", Some("a.py"), 1),
        def("a.py:C.m", Some("a.py:C"), 10),
        module("d/b.py", 40),
    ];
    let placed = check(&input(defs.clone(), defs, vec![]));
    assert_eq!(placed.blocks.len(), 2);
    assert_eq!(placed.buildings.len(), 2);
    for t in placed.blocks.iter().chain(&placed.buildings) {
        assert_eq!(t.drawn, Drawn::Present, "{}", t.address);
        assert_eq!(t.change, None, "{}", t.address);
        assert_eq!(t.now, None, "{}", t.address);
    }
}

#[test]
fn the_same_input_gives_the_same_bytes() {
    let data = renamed_directory();
    assert_eq!(
        format!("{:?}", layout(&data)),
        format!("{:?}", layout(&data))
    );
}

#[test]
fn nothing_drawn_is_the_root_alone() {
    let placed = check(&input(vec![], vec![], vec![]));
    assert_eq!(placed.size, [0, 0]);
    assert_eq!(placed.districts, vec![(String::new(), [0, 0, 0, 0])]);
    assert!(placed.blocks.is_empty());
    assert!(placed.buildings.is_empty());
}

#[test]
fn an_item_naming_nothing_draws_nothing() {
    let defs = vec![module("a.py", 1), def("a.py:f", Some("a.py"), 10)];
    let items = vec![
        item("a.py:ghost", "body_changed", None),
        item("a.py:ghost", "removed", None),
        item("a.py:f", "moved", Some("a.py:nowhere")),
    ];
    let placed = check(&input(defs.clone(), defs, items));
    assert_eq!(placed.buildings.len(), 1);
    assert_eq!(placed.buildings[0].change.as_deref(), Some("moved"));
}

#[test]
fn kind_and_shape_come_from_the_end_that_is_drawn() {
    let mut old = def("a.py:f", Some("a.py"), 10);
    old.kind = "method".to_string();
    old.shape = "a".repeat(64);
    let mut new = def("a.py:g", Some("a.py"), 10);
    new.kind = "function".to_string();
    new.shape = "b".repeat(64);
    let a = vec![module("a.py", 1), old, def("a.py:h", Some("a.py"), 10)];
    let b = vec![module("a.py", 1), new, def("a.py:h", Some("a.py"), 10)];
    let items = vec![
        item("a.py:g", "moved", Some("a.py:f")),
        item("a.py:h", "removed", None),
    ];
    let mut data = input(a, b, items);
    data.carried = pairs(&[("a.py:f", "a.py:g")]);
    let placed = check(&data);
    let was = building(&placed, "a.py:f", Drawn::Was);
    assert_eq!(
        (was.kind.as_str(), was.shape.as_str()),
        ("method", "a".repeat(64).as_str())
    );
    let now = building(&placed, "a.py:g", Drawn::Present);
    assert_eq!(
        (now.kind.as_str(), now.shape.as_str()),
        ("function", "b".repeat(64).as_str())
    );
}
