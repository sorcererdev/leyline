//! The parts of data and prose files, found by the generic extractor from the data
//! files alone: a TOML table or top-level key, a JSON top-level key, a Markdown section
//! (a heading and everything up to the next heading of the same or a higher level).
//! The fixtures are the example shop's `backend/config/default.toml`,
//! `backend/fixtures/orders.json` and `docs/refunds.md`, byte for byte (the last has no
//! newline at its end).

use sorcerer_leyline_lang::{FileDefs, Language, analyze, own_name};

const TOML: &str = include_str!("fixtures/data/default.toml");
const JSON: &str = include_str!("fixtures/data/orders.json");
const MARKDOWN: &str = include_str!("fixtures/data/refunds.md");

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

/// A part's heading path: the own names of its containers and its own, joined by ` > `.
fn path(f: &FileDefs, index: usize) -> String {
    let mut names = vec![own_name(&f.defs, index).to_string()];
    let mut at = f.defs[index].parent;
    while let Some(p) = at.filter(|&p| p != 0) {
        names.push(own_name(&f.defs, p as usize).to_string());
        at = f.defs[p as usize].parent;
    }
    names.reverse();
    names.join(" > ")
}

#[test]
fn toml_tables_and_top_keys() {
    let f = parts(lang("toml"), TOML);
    assert_eq!(
        rows(&f),
        owned(&[
            ("name", "key", 1, 1),
            ("server", "table", 3, 4),
            ("server.limits", "table", 6, 7),
            ("restock", "table", 9, 11),
            ("email", "table", 13, 15),
        ])
    );
    // A table ends at its last content: `[server]` holds none of `[server.limits]`'s
    // lines nor the blank line between, and its key `port` is in it, not a part of its
    // own.
    assert_eq!(text(&f, TOML, "server"), "[server]\nport = 4000");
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

#[test]
fn markdown_sections() {
    let f = parts(lang("markdown"), MARKDOWN);
    assert_eq!(
        rows(&f),
        owned(&[
            ("Refund rules", "section", 1, 17),
            ("Refund rules.Restocking fee", "section", 3, 10),
            (
                "Refund rules.Restocking fee.Unopened orders",
                "section",
                7,
                10
            ),
            ("Refund rules.Refund window", "section", 11, 14),
            ("Refund rules.Emails", "section", 15, 17),
        ])
    );
    let paths: Vec<String> = (1..f.defs.len()).map(|i| path(&f, i)).collect();
    assert_eq!(
        paths,
        [
            "Refund rules",
            "Refund rules > Restocking fee",
            "Refund rules > Restocking fee > Unopened orders",
            "Refund rules > Refund window",
            "Refund rules > Emails",
        ]
    );
    // The last section ends at the end of the file, which has no newline.
    assert!(!MARKDOWN.ends_with('\n'));
    let last = f.defs.last().unwrap();
    assert_eq!(last.end_byte as usize, MARKDOWN.len());
    assert_eq!(f.defs[1].end_byte as usize, MARKDOWN.len());
    // A section ends where the next heading of its level or higher begins.
    assert!(text(&f, MARKDOWN, "Refund rules.Restocking fee").ends_with("waived.\n\n"));
}

#[test]
fn markdown_section_without_heading_text() {
    let src = "#\ntext\n";
    let f = parts(lang("markdown"), src);
    // With no heading text, a section is named by its marker.
    assert_eq!(rows(&f), owned(&[("#", "section", 1, 2)]));
}

#[test]
fn markdown_text_before_the_first_heading_is_the_modules() {
    let src = "intro\n\n## Two\n\nbody\n";
    let f = parts(lang("markdown"), src);
    assert_eq!(rows(&f), owned(&[("Two", "section", 3, 5)]));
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

#[test]
fn markdown_an_edit_changes_only_its_section() {
    let md = lang("markdown");
    let after = MARKDOWN.replace("30 days", "14 days");
    assert_eq!(
        only_changed(md, MARKDOWN, &after),
        ["Refund rules.Refund window"]
    );
    // A nested section is a hole in the one around it: only its own shape changes.
    let after = MARKDOWN.replace("shipping label", "return label");
    assert_eq!(
        only_changed(md, MARKDOWN, &after),
        ["Refund rules.Restocking fee.Unopened orders"]
    );
    assert_eq!(path_language("docs/refunds.md"), Some("markdown"));
}

fn path_language(path: &str) -> Option<&'static str> {
    sorcerer_leyline_lang::for_path(path).map(|l| l.name)
}
