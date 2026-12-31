//! TOML: a comment above a table header belongs to that table, not the one before it.
//! The grammar makes such a comment the last child of the previous table; the lead scan
//! hands it over. Comments stay in no hash.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Definition, Ready, analyze};

fn toml() -> &'static Ready {
    testing::ready("toml")
}

/// The definition named `name` in `src`.
fn def(src: &str, name: &str) -> Definition {
    analyze(toml(), src.as_bytes())
        .defs
        .into_iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition {name} in {src:?}"))
}

#[test]
fn comment_above_header_belongs_to_next_table() {
    let src = "[a]\nx = 1\n# about b\n[b]\ny = 2\n";
    let (a, b) = (def(src, "a"), def(src, "b"));
    assert_eq!(a.end_line, 2);
    assert_eq!(b.start_line, 3);
    // `a` ends at the end of `x = 1`; `b` starts at the comment.
    assert_eq!(a.end_byte as usize, "[a]\nx = 1".len());
    assert_eq!(b.start_byte as usize, "[a]\nx = 1\n".len());
}

#[test]
fn hashes_unchanged_by_the_comment() {
    let with = "[a]\nx = 1\n# about b\n[b]\ny = 2\n";
    let without = "[a]\nx = 1\n[b]\ny = 2\n";
    assert_eq!(def(with, "a").tree, def(without, "a").tree);
    assert_eq!(def(with, "b").tree, def(without, "b").tree);
}

#[test]
fn comment_after_blank_line_stays() {
    let src = "[a]\nx = 1\n# end of a\n\n[b]\ny = 2\n";
    assert_eq!(def(src, "a").end_line, 3);
    assert_eq!(def(src, "b").start_line, 5);
}

#[test]
fn top_level_key_then_table() {
    let t = def("k = 1\n# t\n[t]\n", "t");
    assert_eq!(t.start_line, 2);
}

#[test]
fn array_of_tables() {
    let src = "[[r]]\nx = 1\n# second\n[[r]]\nx = 2\n";
    assert_eq!(def(src, "r").end_line, 2);
    assert_eq!(def(src, "r#2").start_line, 3);
}

#[test]
fn comment_inside_table_not_moved() {
    let a = def("[a]\n# about x\nx = 1\n[b]\n", "a");
    assert_eq!(a.start_line, 1);
    assert_eq!(a.end_line, 3);
}
