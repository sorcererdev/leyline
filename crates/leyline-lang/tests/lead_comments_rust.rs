//! Rust: comments directly above a definition are in its span, and in no hash.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Definition, Ready, analyze};

fn rs() -> &'static Ready {
    testing::ready("rust")
}

/// The definition named `name` in `src`.
fn def(src: &str, name: &str) -> Definition {
    analyze(rs(), src.as_bytes())
        .defs
        .into_iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition {name} in {src:?}"))
}

#[test]
fn line_comments_above_fn_are_in_span() {
    let f = def("// one\n/// two\nfn f() {}\n", "f");
    assert_eq!(f.start_line, 1);
    assert_eq!(f.start_byte, 0);
}

#[test]
fn comment_after_blank_line_is_not() {
    let f = def("// far\n\nfn f() {}\n", "f");
    assert_eq!(f.start_line, 3);
}

#[test]
fn comment_above_attribute_joins() {
    let f = def("// c\n#[test]\nfn f() {}\n", "f");
    assert_eq!(f.start_line, 1);
}

#[test]
fn comment_is_in_no_hash() {
    let bare = def("fn f() {}\n", "f");
    let led = def("// one\nfn f() {}\n", "f");
    assert_eq!(led.shape, bare.shape);
    assert_eq!(led.skeleton, bare.skeleton);
    assert_eq!(led.tree, bare.tree);
}

#[test]
fn trailing_comment_on_previous_line_not_taken() {
    let b = def("fn a() {} // x\nfn b() {}\n", "b");
    assert_eq!(b.start_line, 2);
}
