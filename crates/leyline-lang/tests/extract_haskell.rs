//! Haskell's definitions, found by the generic extractor from the data files alone.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Definition, FileDefs, Ready, analyze};

fn hs() -> &'static Ready {
    testing::ready("haskell")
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

fn lines(src: &str) -> Vec<(String, u32, u32)> {
    analyze(hs(), src.as_bytes())
        .defs
        .into_iter()
        .map(|d| (d.name, d.start_line, d.end_line))
        .collect()
}

fn owned(v: &[(&str, u32, u32)]) -> Vec<(String, u32, u32)> {
    v.iter().map(|&(n, a, b)| (n.to_string(), a, b)).collect()
}

#[test]
fn an_inline_pragma_between_signature_and_equations_keeps_one_definition() {
    let src = "f :: Int\n{-# INLINE f #-}\nf = 1\n";
    let f = analyze(hs(), src.as_bytes());
    let names: Vec<&str> = f.defs.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["", "f"]);
    let d = def(&f, "f");
    assert_eq!((d.start_line, d.end_line), (1, 3));
    // A comment does not break adjacency, nor a second pragma naming the same function.
    let src = "f :: Int\n-- note\n{-# INLINE f #-}\n{-# SPECIALISE f :: Int #-}\nf = 1\n";
    assert_eq!(lines(src), owned(&[("", 1, 5), ("f", 1, 5)]));
    // A pragma naming another function does.
    let src = "f :: Int\n{-# INLINE g #-}\nf = 1\n";
    assert_eq!(lines(src), owned(&[("", 1, 3), ("f", 1, 1), ("f#2", 3, 3)]));
}

#[test]
fn pragmas_before_and_after_attach() {
    let src = "{-# NOINLINE g #-}\ng :: Int\ng = 1\n\nh :: Int -> Int\nh x = x\n{-# SPECIALIZE h :: Int -> Int #-}\n";
    assert_eq!(lines(src), owned(&[("", 1, 7), ("g", 1, 3), ("h", 5, 7)]));
    // The grammar puts a pragma before the first declaration outside the declarations
    // (after the header, or at the top of the file), and one before an instance's first
    // method outside the instance's declarations: it still attaches.
    let src = "module M where\n{-# NOINLINE g #-}\ng = 1\ninstance C T where\n  {-# INLINE m #-}\n  m = 1\n";
    assert_eq!(
        lines(src),
        owned(&[("", 1, 6), ("g", 2, 3), ("C T", 4, 6), ("C T.m", 5, 6)])
    );
    // But not across a list of imports, which is not transparent.
    let src = "import A\n{-# NOINLINE g #-}\ng = 1\n";
    assert_eq!(lines(src), owned(&[("", 1, 3), ("g", 3, 3)]));
    // In a class, after a method's default binding.
    let src = "class C a where\n  m :: a\n  m = undefined\n  {-# INLINE m #-}\n";
    assert_eq!(lines(src), owned(&[("", 1, 4), ("C", 1, 4), ("C.m", 2, 4)]));
}

/// `f`'s signature, a pragma, and `f`'s equation: asserts the pragma joins `f` and
/// `f` is one definition over all three lines.
fn joins(name: &str, pragma: &str) {
    let src = format!("{name} :: Int\n{pragma}\n{name} = 1\n");
    assert_eq!(
        lines(&src),
        owned(&[("", 1, 3), (name.trim_matches(['(', ')']), 1, 3)]),
        "{src:?}"
    );
}

#[test]
fn inline_conlike_with_phase_control_on_an_operator_attaches() {
    let src = "(<+>) :: Int -> Int -> Int\n{-# INLINE CONLIKE [~1] (<+>) #-}\na <+> b = a + b\n";
    assert_eq!(lines(src), owned(&[("", 1, 3), ("<+>", 1, 3)]));
    joins("f", "{-# NOINLINE CONLIKE [1] f #-}");
}

#[test]
fn a_lowercase_pragma_keyword_attaches_and_names_stay_case_sensitive() {
    joins("f", "{-# inline f #-}");
    joins("f", "{-# Specialise f :: Int #-}");
    let src = "f :: Int\n{-# inline F #-}\nf = 1\n";
    assert_eq!(lines(src), owned(&[("", 1, 3), ("f", 1, 1), ("f#2", 3, 3)]));
}

#[test]
fn inlineable_attaches() {
    joins("f", "{-# INLINEABLE f #-}");
}

#[test]
fn notinline_attaches() {
    joins("f", "{-# NOTINLINE f #-}");
}

#[test]
fn a_pragma_with_no_space_before_its_close_attaches() {
    joins("f", "{-# INLINE f#-}");
}

#[test]
fn a_specialize_with_no_space_before_the_signature_attaches() {
    joins("f", "{-# SPECIALIZE f:: Int #-}");
}

#[test]
fn a_magic_hash_name_attaches() {
    joins("f#", "{-# INLINE f# #-}");
    joins("f#", "{-# INLINE f##-}");
}

#[test]
fn a_language_pragma_is_not_attached() {
    let src = "{-# LANGUAGE LambdaCase #-}\nmodule M where\nf :: Int\nf = 1\n";
    assert_eq!(lines(src), owned(&[("", 1, 4), ("f", 3, 4)]));
    let module = sorcerer_leyline_lang::normalized_text(
        hs(),
        src.as_bytes(),
        0,
        sorcerer_leyline_lang::Idents::Keep,
    )
    .unwrap();
    assert!(module.contains("LambdaCase"), "{module}");
    // Nor one the pattern does not take as naming a definition.
    let src = "data T = T\n{-# COMPLETE T #-}\n";
    assert_eq!(lines(src), owned(&[("", 1, 2), ("T", 1, 1)]));
}
