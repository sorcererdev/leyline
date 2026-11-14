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

/// Runs `f` on a thread with a 512 KiB stack; fails if it takes over 30 seconds.
fn on_small_stack_within_30s<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || tx.send(f()).unwrap())
        .unwrap();
    rx.recv_timeout(std::time::Duration::from_secs(30))
        .expect("finishes within 30 seconds on a 512 KiB stack")
}

#[test]
fn deeply_nested_lets_are_analysed_quickly() {
    let nested = |n: usize| format!("f = {}1{}\n", "let a = ".repeat(n), " in a".repeat(n));
    let src = nested(5_000);
    let start = std::time::Instant::now();
    let defs = on_small_stack_within_30s(move || analyze(hs(), src.as_bytes()).defs);
    eprintln!("5,000 nested lets: {:?}", start.elapsed());
    // The grammar's layout scanner gives up beyond about 125 nested blocks, so this
    // much nesting is a parse error: the file is analysed, partially, and quickly.
    assert_eq!(defs[0].kind, "module");
    assert!(defs[0].partial);
    // Within the scanner's reach, the same shape parses and `f` is found.
    let names: Vec<(String, bool)> = analyze(hs(), nested(100).as_bytes())
        .defs
        .into_iter()
        .map(|d| (d.name, d.partial))
        .collect();
    assert_eq!(names, [(String::new(), false), ("f".to_string(), false)]);
}
