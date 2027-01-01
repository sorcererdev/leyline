//! One parse of a Rust file: which leaves are names (renamed, and numbered in the
//! skeleton), and module names.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{
    Budget, Hash, Idents, ParsedFile, Ready, Renames, analyze, module_names, parse_file,
};

fn rs() -> &'static Ready {
    testing::ready("rust")
}

fn parsed(src: &str) -> ParsedFile<'_> {
    parse_file(rs(), src.as_bytes(), Budget::unlimited()).unwrap()
}

fn index_of(p: &ParsedFile, name: &str) -> usize {
    p.defs()
        .defs
        .iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?}"))
}

fn shape(src: &str, name: &str) -> Hash {
    let p = parsed(src);
    p.defs().defs[index_of(&p, name)].shape
}

fn skeleton(src: &str, name: &str) -> Hash {
    let p = parsed(src);
    p.defs().defs[index_of(&p, name)].skeleton
}

fn names(pairs: &[(&str, &str)]) -> Renames {
    Renames {
        names: pairs
            .iter()
            .map(|&(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        modules: Vec::new(),
    }
}

fn shape_under(src: &str, name: &str, renames: &Renames) -> Hash {
    let p = parsed(src);
    p.shape_under(index_of(&p, name), renames).unwrap().unwrap()
}

/// Each kind of name a rename can reach: a value, a type, a field or method after a
/// `.`, a field in an initializer, a field bound by its own name in a pattern, a
/// primitive type, a macro's metavariable, a lifetime's and a label's identifier.
#[test]
fn a_rename_reaches_every_kind_of_name() {
    let rows: &[(&str, &str, &str, &str, &str)] = &[
        (
            "f",
            "fn f() { fact(3); }\n",
            "fn f() { factorial(3); }\n",
            "fact",
            "factorial",
        ),
        (
            "f",
            "fn f(p: Point) {}\n",
            "fn f(p: Spot) {}\n",
            "Point",
            "Spot",
        ),
        ("f", "fn f() { p.x; }\n", "fn f() { p.y; }\n", "x", "y"),
        (
            "f",
            "fn f() { p.run(); }\n",
            "fn f() { p.go(); }\n",
            "run",
            "go",
        ),
        (
            "f",
            "fn f() { S { x: 1 }; }\n",
            "fn f() { S { y: 1 }; }\n",
            "x",
            "y",
        ),
        (
            "f",
            "fn f() { let S { x, .. } = s; }\n",
            "fn f() { let S { y, .. } = s; }\n",
            "x",
            "y",
        ),
        ("f", "fn f(a: u8) {}\n", "fn f(a: u16) {}\n", "u8", "u16"),
        (
            "m",
            "macro_rules! m { ($x:expr) => { $x }; }\n",
            "macro_rules! m { ($y:expr) => { $y }; }\n",
            "$x",
            "$y",
        ),
        (
            "f",
            "fn f<'a>(x: &'a u8) {}\n",
            "fn f<'b>(x: &'b u8) {}\n",
            "a",
            "b",
        ),
        (
            "f",
            "fn f() { 'outer: loop { break 'outer; } }\n",
            "fn f() { 'inner: loop { break 'inner; } }\n",
            "outer",
            "inner",
        ),
    ];
    for &(name, old, new, from, to) in rows {
        let renames = names(&[(from, to)]);
        assert_ne!(shape(old, name), shape(new, name), "{old:?}");
        assert_eq!(
            shape_under(old, name, &renames),
            shape(new, name),
            "{old:?}"
        );
        assert_eq!(skeleton(old, name), skeleton(new, name), "{old:?}");
    }
}

/// Keywords are not names: `self`, `crate` and `super` stay as written in the skeleton.
/// `Self` is the grammar's `type_identifier` (or `identifier` before `::`), so it is
/// numbered as a name: a known limit (see SOURCES); its shape is its text.
#[test]
fn keywords_are_not_names() {
    let pairs = [
        ("fn f() { self.g(); }\n", "fn f() { this.g(); }\n"),
        ("fn f() { crate::g(); }\n", "fn f() { super::g(); }\n"),
        ("fn f() { crate::g(); }\n", "fn f() { a::g(); }\n"),
    ];
    for (a, b) in pairs {
        let name = analyze(rs(), a.as_bytes())
            .defs
            .last()
            .unwrap()
            .name
            .clone();
        assert_ne!(skeleton(a, &name), skeleton(b, &name), "{a:?}");
    }
    let (a, b) = ("fn f() -> Self {}\n", "fn f() -> Me {}\n");
    assert_eq!(skeleton(a, "f"), skeleton(b, "f"));
    assert_ne!(shape(a, "f"), shape(b, "f"));
}

#[test]
fn identifiers_are_in_skeleton_order() {
    let p = parsed("fn add(a: Num, b: u8) -> Num { b.into() + a }\n");
    let i = index_of(&p, "add");
    assert_eq!(
        p.identifiers(i).unwrap().unwrap(),
        ["a", "Num", "b", "u8", "into"]
    );
    let skeleton = p.normalized_text(i, Idents::Indexed).unwrap().unwrap();
    assert!(
        skeleton.contains("$5") && !skeleton.contains("$6"),
        "{skeleton}"
    );
}

#[test]
fn renames_do_not_touch_the_own_name_or_strings() {
    let src = "fn fact() -> &'static str { \"fact\" }\n";
    let p = parsed(src);
    let i = index_of(&p, "fact");
    let text = p.normalized_text(i, Idents::Keep).unwrap().unwrap();
    assert!(
        text.contains("(string_literal ~\"\\\"fact\\\"\")"),
        "{text}"
    );
    assert!(text.contains("\"fn\" $self"), "{text}");
    assert_eq!(
        p.shape_under(i, &names(&[("fact", "g")])),
        Ok(Some(p.defs().defs[i].shape))
    );
}

#[test]
fn rust_module_names() {
    assert_eq!(
        module_names(rs().language(), "src/shop/till.rs"),
        ["src::shop::till", "shop::till", "till"]
    );
    assert_eq!(
        module_names(rs().language(), "src/shop/mod.rs"),
        ["src::shop", "shop"]
    );
    assert_eq!(module_names(rs().language(), "src/lib.rs"), ["src"]);
}
