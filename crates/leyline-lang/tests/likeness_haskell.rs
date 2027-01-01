//! Haskell's frame: the same but for names and values. Each row is a definition name
//! and source, then another name and source.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{
    Budget, Hash, LikenessText, Ready, analyze, likeness_text, parse_file,
};

fn hs() -> &'static Ready {
    testing::ready("haskell")
}

/// The frame hash of definition `name` in `src`, and its frame text.
fn frame(name: &str, src: &str) -> (Hash, String) {
    let i = analyze(hs(), src.as_bytes())
        .defs
        .iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?} in {src:?}"));
    let p = parse_file(hs(), src.as_bytes(), Budget::unlimited()).unwrap();
    let hash = p.likeness(i, 5).unwrap().unwrap().frame;
    let text = likeness_text(hs(), src.as_bytes(), i, LikenessText::Frame).unwrap();
    (hash, text)
}

// (name in the first source, first source, name in the second source, second source)
const FRAME_EQUAL: &[(&str, &str, &str, &str)] = &[
    (
        "ring",
        "ring :: Int -> Int\nring n = n + 1\n",
        "charge",
        "charge :: Int -> Int\ncharge m = m + 1\n",
    ),
    (
        "f",
        "f :: String\nf = \"a\"\n",
        "f",
        "f :: String\nf = \"bc\\n\"\n",
    ),
    ("f", "f :: Int\nf = 1\n", "f", "f :: Int\nf = 22\n"),
];

// An operator is an identifier, numbered by its first occurrence: `a + b` and `a - b`
// have one skeleton. Changing the second `+` of `a + b + 1` makes a new number.
const FRAME_DIFFERENT: &[(&str, &str, &str, &str)] =
    &[("f", "f a b = a + b + 1\n", "f", "f a b = a + b - 1\n")];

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
fn an_integer_and_a_float_are_different_marks() {
    assert_ne!(frame("f", "f = 1\n").0, frame("f", "f = 1.0\n").0);
    assert_ne!(frame("f", "f = 'a'\n").0, frame("f", "f = \"a\"\n").0);
}
