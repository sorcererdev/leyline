//! Haskell's definitions, found by the generic extractor from the data files alone.

use montjoie_lang::{Definition, FileDefs, Language, analyze};

fn hs() -> &'static Language {
    montjoie_lang::by_name("haskell").unwrap()
}

fn def<'a>(f: &'a FileDefs, name: &str) -> &'a Definition {
    f.defs
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?}"))
}

const SRC: &str = r#"module Shop.Till (ring, Till(..)) where

import Data.List (sort)

-- | Ring up a sale.
ring :: Int -> Int -> Int
ring 0 _ = 0
ring price qty = total
  where
    total = price * qty

data Till = Till { drawer :: Int }

class Priced a where
  price :: a -> Int
  price _ = 0

instance Priced Till where
  price = drawer

(<+>) :: Int -> Int -> Int
a <+> b = a + b
"#;

#[test]
fn finds_haskell_definitions() {
    let f = analyze(hs(), SRC.as_bytes());
    assert_eq!(f.language, "haskell");
    let got: Vec<(&str, &str, Option<&str>)> = f
        .defs
        .iter()
        .map(|d| {
            (
                d.name.as_str(),
                d.kind.as_str(),
                d.parent.map(|p| f.defs[p as usize].name.as_str()),
            )
        })
        .collect();
    assert_eq!(
        got,
        [
            ("", "module", None),
            ("ring", "function", Some("")),
            ("Till", "type", Some("")),
            ("Priced", "class", Some("")),
            ("Priced.price", "function", Some("Priced")),
            ("Priced Till", "instance", Some("")),
            ("Priced Till.price", "function", Some("Priced Till")),
            ("<+>", "function", Some("")),
        ]
    );
    assert!(f.defs.iter().all(|d| !d.partial));
}

#[test]
fn a_signature_and_its_equations_are_one_definition() {
    let f = analyze(hs(), SRC.as_bytes());
    let ring = def(&f, "ring");
    assert_eq!((ring.start_line, ring.end_line), (6, 10));
    let op = def(&f, "<+>");
    assert_eq!((op.start_line, op.end_line), (21, 22));
}

#[test]
fn a_backtick_equation_joins_its_signature() {
    let src = "plus :: Int -> Int -> Int\na `plus` b = a + b\n\nnext :: Int\nnext = 1\n";
    let f = analyze(hs(), src.as_bytes());
    let names: Vec<&str> = f.defs.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["", "plus", "next"]);
    let plus = def(&f, "plus");
    assert_eq!(
        (plus.kind.as_str(), plus.start_line, plus.end_line),
        ("function", 1, 2)
    );
}

#[test]
fn where_bindings_are_not_definitions() {
    let f = analyze(hs(), SRC.as_bytes());
    assert!(
        f.defs
            .iter()
            .all(|d| d.name != "total" && !d.name.ends_with(".total")),
        "{:?}",
        f.defs.iter().map(|d| &d.name).collect::<Vec<_>>()
    );
}

#[test]
fn the_corpus_parses_without_errors() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/corpus/haskell");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    files.sort();
    for file in files {
        let f = analyze(hs(), &std::fs::read(&file).unwrap());
        assert!(
            f.defs.iter().all(|d| !d.partial),
            "{}: {:?}",
            file.display(),
            f.defs
                .iter()
                .filter(|d| d.partial)
                .map(|d| &d.name)
                .collect::<Vec<_>>()
        );
        assert!(
            f.defs.iter().all(|d| !d.name.contains('#')),
            "{}",
            file.display()
        );
    }
}
