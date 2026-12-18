//! TOML's, JSON's and Markdown's parts, found by the generic extractor from the data
//! files alone: a TOML table or top-level key, a JSON top-level key, a Markdown section
//! (a heading and everything up to the next heading of the same or a higher level).
//! The fixtures are the example shop's `backend/config/default.toml`,
//! `backend/fixtures/orders.json` and `docs/refunds.md`, byte for byte (the last has no
//! newline at its end).

use sorcerer_leyline_lang::{FileDefs, Language, analyze};

const TOML: &str = include_str!("fixtures/data/default.toml");
const JSON: &str = include_str!("fixtures/data/orders.json");

fn lang(name: &str) -> &'static Language {
    sorcerer_leyline_lang::by_name(name).unwrap_or_else(|| panic!("no language {name}"))
}

/// The file's definitions, checked: the module first and nothing partial.
fn parts(lang: &Language, src: &str) -> FileDefs {
    let f = analyze(lang, src.as_bytes());
    assert_eq!(f.defs[0].kind, "module");
    assert!(
        f.defs.iter().all(|d| !d.partial),
        "{}: a parse error in {src:?}",
        lang.name
    );
    f
}

/// Each part after the module as `(name, kind, start line, end line)`.
fn rows(f: &FileDefs) -> Vec<(String, String, u32, u32)> {
    f.defs
        .iter()
        .skip(1)
        .map(|d| (d.name.clone(), d.kind.clone(), d.start_line, d.end_line))
        .collect()
}

fn owned(v: &[(&str, &str, u32, u32)]) -> Vec<(String, String, u32, u32)> {
    v.iter()
        .map(|&(n, k, s, e)| (n.to_string(), k.to_string(), s, e))
        .collect()
}

/// The text of the part named `name`.
fn text<'s>(f: &FileDefs, src: &'s str, name: &str) -> &'s str {
    let d = f
        .defs
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no part {name} in {f:?}"));
    &src[d.start_byte as usize..d.end_byte as usize]
}

#[test]
fn toml_tables_and_top_keys() {
    let f = parts(lang("toml"), TOML);
    assert_eq!(
        rows(&f),
        owned(&[
            ("name", "key", 1, 1),
            ("server", "table", 3, 5),
            ("server.limits", "table", 6, 8),
            ("restock", "table", 9, 12),
            ("email", "table", 13, 15),
        ])
    );
    // A table ends where the next header begins: `[server]` holds none of
    // `[server.limits]`'s lines, and its key `port` is in it, not a part of its own.
    assert_eq!(text(&f, TOML, "server"), "[server]\nport = 4000\n\n");
    assert_eq!(text(&f, TOML, "name"), "name = \"shop\"");
    assert!(f.defs.iter().skip(1).all(|d| d.parent == Some(0)));
}

#[test]
fn json_top_level_keys() {
    let f = parts(lang("json"), JSON);
    assert_eq!(
        rows(&f),
        owned(&[
            ("orders", "key", 2, 27),
            ("customers", "key", 28, 31),
            ("currency", "key", 32, 32),
        ])
    );
    // The comma after a value belongs to the object, not to the part before it.
    for name in ["orders", "customers"] {
        let d = f.defs.iter().find(|d| d.name == name).unwrap();
        assert_eq!(&JSON[d.end_byte as usize..d.end_byte as usize + 1], ",");
        assert!(text(&f, JSON, name).ends_with(']'), "{name}");
    }
    assert_eq!(text(&f, JSON, "currency"), "\"currency\": \"EUR\"");
}

/// An edit inside one part changes that part's hash and no other part's.
fn only_changed(lang: &Language, before: &str, after: &str) -> Vec<String> {
    let (a, b) = (parts(lang, before), parts(lang, after));
    assert_eq!(rows(&a).len(), rows(&b).len());
    a.defs
        .iter()
        .zip(&b.defs)
        .skip(1)
        .filter(|(x, y)| x.shape != y.shape)
        .map(|(x, _)| x.name.clone())
        .collect()
}

#[test]
fn toml_an_edit_changes_only_its_part() {
    let after = TOML.replace("rate = 0.15", "rate = 0.2");
    assert_eq!(only_changed(lang("toml"), TOML, &after), ["restock"]);
    let layout = TOML.replace("rate = 0.15", "rate   =   0.15");
    assert!(only_changed(lang("toml"), TOML, &layout).is_empty());
    assert_eq!(path_language("backend/config/default.toml"), Some("toml"));
}

#[test]
fn json_an_edit_changes_only_its_part() {
    let after = JSON.replace("\"EUR\"", "\"USD\"");
    assert_eq!(only_changed(lang("json"), JSON, &after), ["currency"]);
    let layout = JSON.replace("\"currency\": \"EUR\"", "\"currency\":\"EUR\"");
    assert!(only_changed(lang("json"), JSON, &layout).is_empty());
    assert_eq!(path_language("backend/fixtures/orders.json"), Some("json"));
}

fn path_language(path: &str) -> Option<&'static str> {
    sorcerer_leyline_lang::for_path(path).map(|l| l.name)
}
