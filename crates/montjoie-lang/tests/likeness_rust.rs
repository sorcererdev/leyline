//! Rust's frame: the same but for names and values. Each row is a definition name and
//! source, then another name and source.
//!
//! The language is built here from its data files, `likeness.toml` included: the
//! registry's entry for Rust does not load a `likeness.toml` yet.

use std::sync::OnceLock;

use montjoie_lang::{
    Budget, Hash, Language, LikenessText, analyze, for_test, likeness_text, parse_file,
};

fn rs() -> &'static Language {
    static RS: OnceLock<Language> = OnceLock::new();
    RS.get_or_init(|| {
        for_test(
            "rust",
            "rust",
            include_str!("../../../languages/rust/language.toml"),
            include_str!("../../../languages/rust/tags.scm"),
        )
        .with_likeness(include_str!("../../../languages/rust/likeness.toml"))
    })
}

/// The frame hash of definition `name` in `src`, and its frame text.
fn frame(name: &str, src: &str) -> (Hash, String) {
    let i = analyze(rs(), src.as_bytes())
        .defs
        .iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?} in {src:?}"));
    let p = parse_file(rs(), src.as_bytes(), Budget::unlimited()).unwrap();
    let hash = p.likeness(i, 5).unwrap().unwrap().frame;
    let text = likeness_text(rs(), src.as_bytes(), i, LikenessText::Frame).unwrap();
    (hash, text)
}

// (name in the first source, first source, name in the second source, second source)
const FRAME_EQUAL: &[(&str, &str, &str, &str)] = &[
    // Names: values, types, fields, primitive types.
    (
        "ring",
        "fn ring(n: u32) -> u32 { n + 1 }\n",
        "charge",
        "fn charge(m: u32) -> u32 { m + 1 }\n",
    ),
    (
        "f",
        "fn f(p: Point) -> u8 { p.x }\n",
        "f",
        "fn f(q: Spot) -> u16 { q.y }\n",
    ),
    // Values of each kind.
    (
        "f",
        "fn f() -> u8 { 1 }\n",
        "f",
        "fn f() -> u8 { 0x22u8 }\n",
    ),
    (
        "f",
        "fn f() -> f64 { 1.5 }\n",
        "f",
        "fn f() -> f64 { 2e3 }\n",
    ),
    (
        "f",
        "fn f() -> char { 'a' }\n",
        "f",
        "fn f() -> char { b'\\n' }\n",
    ),
    (
        "f",
        "fn f() -> bool { true }\n",
        "f",
        "fn f() -> bool { false }\n",
    ),
    (
        "f",
        "fn f() -> &'static str { r\"a\" }\n",
        "f",
        "fn f() -> &'static str { r#\"b c\"# }\n",
    ),
    // A literal in a macro call's tokens.
    (
        "f",
        "fn f() -> Vec<u8> { vec![1, 2] }\n",
        "f",
        "fn f() -> Vec<u8> { vec![3, 4] }\n",
    ),
];

// An operator is not a name: changing one is a new frame. Nor is a literal of another
// kind the same value.
const FRAME_DIFFERENT: &[(&str, &str, &str, &str)] = &[
    (
        "f",
        "fn f() -> u8 { a + b + 1 }\n",
        "f",
        "fn f() -> u8 { a + b - 1 }\n",
    ),
    ("f", "fn f() -> u8 { 1 }\n", "f", "fn f() -> u8 { -1 }\n"),
    // A string is written as its source (see likeness.toml): its contents are in the
    // frame.
    (
        "f",
        "fn f() -> &'static str { \"a\" }\n",
        "f",
        "fn f() -> &'static str { \"bc\" }\n",
    ),
];

#[test]
fn frame_equal_rows_have_equal_frames() {
    let mut failures = Vec::new();
    for (na, a, nb, b) in FRAME_EQUAL {
        let (ha, ta) = frame(na, a);
        let (hb, tb) = frame(nb, b);
        if ha != hb || ta != tb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(failures.is_empty(), "rows differ:\n{}", failures.join("\n"));
}

#[test]
fn frame_different_rows_have_different_frames() {
    let mut failures = Vec::new();
    for (na, a, nb, b) in FRAME_DIFFERENT {
        let (ha, ta) = frame(na, a);
        let (hb, tb) = frame(nb, b);
        if ha == hb || ta == tb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(
        failures.is_empty(),
        "rows are equal:\n{}",
        failures.join("\n")
    );
}

#[test]
fn each_literal_kind_is_its_own_mark() {
    let f = |body: &str| frame("f", &format!("fn f() {{ g({body}); }}\n")).0;
    let marks = [f("1"), f("1.0"), f("'a'"), f("r\"a\""), f("true")];
    for (i, a) in marks.iter().enumerate() {
        for b in &marks[i + 1..] {
            assert_ne!(a, b);
        }
    }
}
