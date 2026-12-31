//! A language's data needs no grammar; a language ready to parse is had through the
//! port, once for the process, and is checked against its grammar when it is made.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Grammars, Language, Ready, all, analyze, by_name, for_path};

#[test]
fn a_language_has_its_data_without_a_grammar() {
    // Nothing here asks for a grammar: the data alone answers.
    let python: &'static Language = for_path("src/app/models.py").unwrap();
    assert_eq!(python.name, "python");
    assert_ne!(python.data_fingerprint(), [0; 32]);
    assert!(!python.test_paths().is_empty());
    assert!(python.deps_toml().is_some());
    let json = by_name("json").unwrap();
    assert!(json.test_paths().is_empty());
    assert_ne!(json.data_fingerprint(), python.data_fingerprint());
    assert_eq!(all().len(), 9);
}

/// What a language's files say is checked against its grammar when it is made ready:
/// the tags query compiles, the config's node kinds exist, the attach rules compile and
/// the likeness file's node kinds exist. A file that fails panics, naming the file.
#[test]
fn each_language_can_be_made_ready() {
    for language in all() {
        let ready = testing::grammars()
            .ready(language)
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(
            std::ptr::eq(ready.language(), language),
            "{}",
            language.name
        );
        assert_eq!(analyze(ready, b"").language, language.name);
    }
}

#[test]
fn eight_threads_get_one_ready_language() {
    let language = by_name("haskell").unwrap();
    let start = std::sync::Barrier::new(8);
    let got: Vec<usize> = std::thread::scope(|s| {
        let asks: Vec<_> = (0..8)
            .map(|_| {
                s.spawn(|| {
                    start.wait();
                    let ready = testing::grammars().ready(language).unwrap();
                    std::ptr::from_ref::<Ready>(ready) as usize
                })
            })
            .collect();
        asks.into_iter().map(|a| a.join().unwrap()).collect()
    });
    assert!(got.iter().all(|p| *p == got[0]), "{got:?}");
    assert_eq!(
        std::ptr::from_ref(testing::ready("haskell")) as usize,
        got[0]
    );
}

/// Stores on disk are keyed with the fingerprint: it is the one it was before a language
/// was split from its grammar, byte for byte.
#[test]
fn the_fingerprint_is_the_one_it_was() {
    let expected = [
        (
            "haskell",
            "b8237cfe23ce0c65dea98ff76dbd2a01f56f7040519910e008d828c64b959e46",
        ),
        (
            "javascript",
            "0fda48d33533a7dc73197f7bb60c00277abf3d4c0ae09c5dde7b6da6b892d5ea",
        ),
        (
            "json",
            "4ff705c325d899af8d026be9039661c3ef67c8db1c67916f4df4289296d978c9",
        ),
        (
            "markdown",
            "dad80884c39b163e2e1fb5db08bb57824f2799c6678065e7ba195ee941d97ec0",
        ),
        (
            "python",
            "f61c13f9c8acf696a2cb426aa064be68521c7f045203c1511b23164958e10572",
        ),
        (
            "rust",
            "5f678612daf10bafa914cc08be2516c2b700152cf9023819ef7c0c72bfe2fbcf",
        ),
        (
            "toml",
            "e93e7b4099504c1bed80b488b015746745f9a54554036b440b9358f379357a3c",
        ),
        (
            "tsx",
            "ded74f81e088513b63410b0e36dfd108ce92aa23565d322f0d82b1f00bbf28dc",
        ),
        (
            "typescript",
            "98276ac01a1038f13cc615dca6546b474dc8db75e258e93fec0179aa82746c86",
        ),
    ];
    let got: Vec<(&str, String)> = all()
        .iter()
        .map(|l| {
            let fingerprint = l.data_fingerprint();
            let hex = fingerprint.iter().map(|b| format!("{b:02x}"));
            (l.name, hex.collect())
        })
        .collect();
    let expected: Vec<(&str, String)> = expected
        .iter()
        .map(|(n, h)| (*n, (*h).to_string()))
        .collect();
    assert_eq!(got, expected);
}

/// While crates not yet moved take a language ready as its data and then parse with it,
/// a language made for a test parses as itself, however many times it is turned from
/// data to ready and back: never as the registered language of the same name.
#[cfg(not(feature = "strict"))]
#[test]
fn a_test_language_taken_as_data_parses_as_itself() {
    const CONFIG: &str = include_str!("../../../languages/python/language.toml");
    const TAGS: &str = include_str!("../../../languages/python/tags.scm");
    let source = b"def total(items):\n    return 0\n";
    let tags = TAGS.replace("@definition.function", "@definition.routine");
    let made = sorcerer_leyline_lang::for_test("python", testing::ready("python"), CONFIG, &tags);
    let kind = |ready: &Ready| {
        let defs = analyze(ready, source).defs;
        let total = defs.iter().find(|d| d.name == "total").unwrap();
        total.kind.clone()
    };
    assert_eq!(kind(&made), "routine");
    let data: &Language = made.language();
    let back: &Ready = data;
    assert_eq!(kind(back), "routine");
    let data_again: &Language = back.language();
    let back_again: &Ready = data_again;
    assert_eq!(kind(back_again), "routine");
    let before = made.queries_compiled();
    let parsed = sorcerer_leyline_lang::parse_file(
        back_again,
        source,
        sorcerer_leyline_lang::Budget::unlimited(),
    )
    .unwrap();
    parsed.captured("(identifier) @name", "name").unwrap();
    assert_eq!(made.queries_compiled(), before + 1, "one cache of queries");
    let registered: &Ready = by_name("python").unwrap();
    assert_eq!(kind(registered), "function");
}
