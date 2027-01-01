//! Rust's normalisation: comments and layout only. Formatting differences hash the same,
//! real changes do not. Each row is a definition name and source, then another name and
//! source.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Hash, Idents, Ready, analyze, normalized_text};

fn rs() -> &'static Ready {
    testing::ready("rust")
}

/// The `shape` of definition `name` in `src`, and its normalised text.
fn shape(name: &str, src: &str) -> (Hash, String) {
    let file = analyze(rs(), src.as_bytes());
    let i = file
        .defs
        .iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?} in {src:?}"));
    let text = normalized_text(rs(), src.as_bytes(), i, Idents::Keep).unwrap();
    (file.defs[i].shape, text)
}

// (name in the first source, first source, name in the second source, second source)
const EQUAL: &[(&str, &str, &str, &str)] = &[
    // A comment of each form added inside a function body: the two plain forms, and
    // the four doc forms (outer and inner, line and block), which are dropped as
    // Python's docstrings are.
    (
        "f",
        "fn f() {\n    let x = 1;\n    g(x);\n}\n",
        "f",
        "fn f() {\n    // c\n    let x = 1;\n    g(x);\n}\n",
    ),
    (
        "f",
        "fn f() {\n    let x = 1;\n    g(x);\n}\n",
        "f",
        "fn f() {\n    let x = /* c */ 1;\n    g(x);\n}\n",
    ),
    (
        "f",
        "fn f() {\n    let x = 1;\n    g(x);\n}\n",
        "f",
        "fn f() {\n    /// c\n    let x = 1;\n    g(x);\n}\n",
    ),
    (
        "f",
        "fn f() {\n    let x = 1;\n    g(x);\n}\n",
        "f",
        "fn f() {\n    /** c */\n    let x = 1;\n    g(x);\n}\n",
    ),
    (
        "f",
        "fn f() {\n    let x = 1;\n    g(x);\n}\n",
        "f",
        "fn f() {\n    //! c\n    let x = 1;\n    g(x);\n}\n",
    ),
    (
        "f",
        "fn f() {\n    let x = 1;\n    g(x);\n}\n",
        "f",
        "fn f() {\n    /*! c */\n    let x = 1;\n    g(x);\n}\n",
    ),
    // Moved, and removed with its words changed.
    (
        "f",
        "fn f() {\n    // c\n    let x = 1;\n    g(x);\n}\n",
        "f",
        "fn f() {\n    let x = 1;\n    g(x); // c\n}\n",
    ),
    (
        "f",
        "fn f() {\n    /* old */\n    let x = 1;\n    g(x);\n}\n",
        "f",
        "fn f() {\n    let x = 1;\n    g(/* new */ x);\n}\n",
    ),
    // Between items: the module holds a hole for each, and nothing of the comments.
    (
        "",
        "fn a() {}\nfn b() {}\n",
        "",
        "//! The module.\n/*! More. */\nfn a() {}\n// c\n/* c */\n/// Doc.\n/** Doc. */\nfn b() {}\n",
    ),
    // An item's own doc comment, changed or removed.
    (
        "f",
        "/// Old.\nfn f() {}\n",
        "f",
        "/** New. */\nfn f() {}\n",
    ),
    ("S", "/// Old.\nstruct S;\n", "S", "struct S;\n"),
    // Inside an impl block, between its members and after the last.
    (
        "impl Foo",
        "impl Foo {\n    fn a() {}\n    fn b() {}\n}\n",
        "impl Foo",
        "impl Foo {\n    //! Inner.\n    /// Doc.\n    fn a() {}\n    // between\n    /** Doc. */\n    fn b() {}\n    /* end */\n}\n",
    ),
    // A method's doc comment.
    (
        "impl Foo.a",
        "impl Foo {\n    fn a() {}\n}\n",
        "impl Foo.a",
        "impl Foo {\n    /// Doc.\n    fn a() {}\n}\n",
    ),
    // Between an attribute and its item, which it still joins.
    (
        "f",
        "#[inline]\nfn f() {}\n",
        "f",
        "#[inline]\n// c\nfn f() {}\n",
    ),
    (
        "f",
        "#[inline]\nfn f() {}\n",
        "f",
        "#[inline]\n/// c\n/* c */\nfn f() {}\n",
    ),
    (
        "S",
        "#[derive(Debug)]\nstruct S;\n",
        "S",
        "/** c */\n#[derive(Debug)]\n/// c\nstruct S;\n",
    ),
    // Inside a signature.
    (
        "f",
        "fn f(a: u8, b: u8) -> u8 {\n    a\n}\n",
        "f",
        "fn f(a: u8 /* first */, b: u8) -> u8 // out\n{\n    a\n}\n",
    ),
    // Indentation, with spaces or tabs, or none.
    (
        "f",
        "fn f() {\n    g();\n    if a {\n        h();\n    }\n}\n",
        "f",
        "fn f() {\ng();\nif a {\n\th();\n}\n}\n",
    ),
    // Line breaks inside an expression, an argument list and a signature, without a
    // trailing comma (a trailing comma is a token, and rustfmt's adds one: see SOURCES).
    (
        "f",
        "fn f() -> u8 {\n    a + b * c\n}\n",
        "f",
        "fn f() -> u8 {\n    a\n        + b\n            * c\n}\n",
    ),
    (
        "f",
        "fn f() {\n    g(a, b, c);\n}\n",
        "f",
        "fn f() {\n    g(\n        a,\n        b,\n        c\n    );\n}\n",
    ),
    (
        "f",
        "fn f(a: u8, b: u8) -> u8 {\n    a\n}\n",
        "f",
        "fn f(\n    a: u8,\n    b: u8\n) -> u8\n{\n    a\n}\n",
    ),
    (
        "impl Foo<T>",
        "impl<T: Clone> Foo<T> where T: Copy {}\n",
        "impl Foo<T>",
        "impl<T: Clone> Foo<T>\nwhere\n    T: Copy\n{\n}\n",
    ),
    // Blank lines.
    (
        "f",
        "fn f() {\n    g();\n    h();\n}\n",
        "f",
        "fn f() {\n\n    g();\n\n\n    h();\n\n}\n",
    ),
    (
        "",
        "fn a() {}\nfn b() {}\n",
        "",
        "\n\nfn a() {}\n\n\n\nfn b() {}\n\n",
    ),
    // Spacing around an operator, and on one line or several.
    ("f", "fn f() { a + b }\n", "f", "fn f() {\n    a+b\n}\n"),
    // The tokens of a macro call are nodes, so the whitespace between them is layout
    // as it is anywhere else: no rule makes this so. (A macro can still see spacing,
    // through `stringify!` or a span's source text: see SOURCES.)
    (
        "f",
        "fn f() {\n    let v = vec![1, 2];\n}\n",
        "f",
        "fn f() {\n    let v = vec![1,2];\n}\n",
    ),
    (
        "f",
        "fn f() {\n    println!(\"a {}\", x);\n}\n",
        "f",
        "fn f() {\n    println!(\n        \"a {}\", // the format\n        x\n    );\n}\n",
    ),
];

const DIFFERENT: &[(&str, &str, &str, &str)] = &[
    // An operator, a literal, a called name.
    (
        "f",
        "fn f() -> u8 { a + b }\n",
        "f",
        "fn f() -> u8 { a - b }\n",
    ),
    (
        "f",
        "fn f() -> u8 { a + b }\n",
        "f",
        "fn f() -> u8 { b + a }\n",
    ),
    ("f", "fn f() -> u8 { 1 }\n", "f", "fn f() -> u8 { 2 }\n"),
    ("f", "fn f() { g(); }\n", "f", "fn f() { h(); }\n"),
    ("f", "fn f() { x.g(); }\n", "f", "fn f() { x.h(); }\n"),
    // Keywords.
    ("f", "pub fn f() {}\n", "f", "fn f() {}\n"),
    (
        "f",
        "fn f() { let mut x = 1; }\n",
        "f",
        "fn f() { let x = 1; }\n",
    ),
    ("f", "unsafe fn f() {}\n", "f", "fn f() {}\n"),
    ("f", "async fn f() {}\n", "f", "fn f() {}\n"),
    ("f", "const fn f() {}\n", "f", "fn f() {}\n"),
    (
        "f",
        "fn f() { unsafe { g() } }\n",
        "f",
        "fn f() { { g() } }\n",
    ),
    ("f", "fn f() { g(&x); }\n", "f", "fn f() { g(&mut x); }\n"),
    ("f", "fn f(x: &u8) {}\n", "f", "fn f(x: &mut u8) {}\n"),
    ("f", "fn f() { g(&x); }\n", "f", "fn f() { g(*x); }\n"),
    (
        "f",
        "fn f() { let c = move || x; }\n",
        "f",
        "fn f() { let c = || x; }\n",
    ),
    (
        "f",
        "fn f() { let ref x = y; }\n",
        "f",
        "fn f() { let x = y; }\n",
    ),
    (
        "impl S.m",
        "impl S {\n    fn m(&self) {}\n}\n",
        "impl S.m",
        "impl S {\n    fn m(&mut self) {}\n}\n",
    ),
    (
        "impl S.m",
        "impl S {\n    fn m(&self) {}\n}\n",
        "impl S.m",
        "impl S {\n    fn m(self) {}\n}\n",
    ),
    (
        "f",
        "extern \"C\" fn f() {}\n",
        "f",
        "extern \"system\" fn f() {}\n",
    ),
    ("X", "const X: u8 = 1;\n", "X", "static X: u8 = 1;\n"),
    // A visibility.
    ("f", "pub(crate) fn f() {}\n", "f", "pub fn f() {}\n"),
    ("f", "pub(crate) fn f() {}\n", "f", "pub(super) fn f() {}\n"),
    // A bound or a `where` clause, on a function and on an impl; an impl's two names
    // differ only where its trait or type does, so its header is in its hash.
    ("f", "fn f<T: Clone>(x: T) {}\n", "f", "fn f<T>(x: T) {}\n"),
    (
        "f",
        "fn f<T: Clone>(x: T) {}\n",
        "f",
        "fn f<T: Copy>(x: T) {}\n",
    ),
    (
        "f",
        "fn f<T>(x: T) where T: Clone {}\n",
        "f",
        "fn f<T>(x: T) {}\n",
    ),
    (
        "f",
        "fn f<A, B>(a: A, b: B) {}\n",
        "f",
        "fn f<B, A>(a: A, b: B) {}\n",
    ),
    (
        "impl Foo<T>",
        "impl<T: Clone> Foo<T> {}\n",
        "impl Foo<T>",
        "impl<T> Foo<T> {}\n",
    ),
    (
        "impl Foo<T>",
        "impl<T> Foo<T> where T: Clone {}\n",
        "impl Foo<T>",
        "impl<T> Foo<T> {}\n",
    ),
    (
        "impl Send for Foo",
        "unsafe impl Send for Foo {}\n",
        "impl Send for Foo",
        "impl Send for Foo {}\n",
    ),
    // The trait of an impl.
    (
        "impl Display for Foo",
        "impl Display for Foo {}\n",
        "impl Debug for Foo",
        "impl Debug for Foo {}\n",
    ),
    // A lifetime.
    (
        "f",
        "fn f<'a>(x: &'a str, y: &'static str) {}\n",
        "f",
        "fn f<'a>(x: &'a str, y: &'a str) {}\n",
    ),
    (
        "f",
        "fn f<'a, 'b: 'a>(x: &'a str) {}\n",
        "f",
        "fn f<'a, 'b>(x: &'a str) {}\n",
    ),
    // An attribute.
    ("f", "#[inline]\nfn f() {}\n", "f", "fn f() {}\n"),
    (
        "f",
        "#[cfg(test)]\nfn f() {}\n",
        "f",
        "#[cfg(not(test))]\nfn f() {}\n",
    ),
    (
        "S",
        "#[derive(Debug)]\nstruct S;\n",
        "S",
        "#[derive(Clone)]\nstruct S;\n",
    ),
    (
        "S",
        "#[derive(Debug, Clone)]\nstruct S;\n",
        "S",
        "#[derive(Clone, Debug)]\nstruct S;\n",
    ),
    // A trailing comma that changes meaning: a one-item tuple, in a value and a type.
    ("f", "fn f() { g((a,)); }\n", "f", "fn f() { g((a)); }\n"),
    ("f", "fn f(x: (u8,)) {}\n", "f", "fn f(x: (u8)) {}\n"),
    // The `;` after a block's last expression changes the block's value.
    (
        "f",
        "fn f() -> u8 {\n    g()\n}\n",
        "f",
        "fn f() -> u8 {\n    g();\n}\n",
    ),
    // The contents of a string and of a raw string, whitespace included, and of a
    // char and a byte string. A string's lines, re-indented, are new contents.
    (
        "f",
        "fn f() { g(\"a b\"); }\n",
        "f",
        "fn f() { g(\"a  b\"); }\n",
    ),
    (
        "f",
        "fn f() { g(\"a\"); }\n",
        "f",
        "fn f() { g(\" a\"); }\n",
    ),
    ("f", "fn f() { g(\"\"); }\n", "f", "fn f() { g(\" \"); }\n"),
    (
        "f",
        "fn f() {\n    g(\"a\n    b\");\n}\n",
        "f",
        "fn f() {\n    g(\"a\nb\");\n}\n",
    ),
    (
        "f",
        "fn f() { g(r\"a b\"); }\n",
        "f",
        "fn f() { g(r\"a  b\"); }\n",
    ),
    (
        "f",
        "fn f() { g(r\"\"); }\n",
        "f",
        "fn f() { g(r\" \"); }\n",
    ),
    (
        "f",
        "fn f() {\n    g(r#\"a\n    b\"#);\n}\n",
        "f",
        "fn f() {\n    g(r#\"a\nb\"#);\n}\n",
    ),
    (
        "f",
        "fn f() { g(b\"a b\"); }\n",
        "f",
        "fn f() { g(b\"a  b\"); }\n",
    ),
    ("f", "fn f() { g(' '); }\n", "f", "fn f() { g('\t'); }\n"),
    ("f", "fn f() { g('a'); }\n", "f", "fn f() { g('b'); }\n"),
    // A comment's text inside a string is the string's.
    (
        "f",
        "fn f() { g(\"// c\"); }\n",
        "f",
        "fn f() { g(\"\"); }\n",
    ),
    (
        "f",
        "fn f() { g(\"/* c */\"); }\n",
        "f",
        "fn f() { g(\"\"); }\n",
    ),
    // A string's prefix: a byte string, a C string, a raw string, a raw byte string.
    (
        "f",
        "fn f() { g(b\"a\"); }\n",
        "f",
        "fn f() { g(\"a\"); }\n",
    ),
    (
        "f",
        "fn f() { g(c\"a\"); }\n",
        "f",
        "fn f() { g(\"a\"); }\n",
    ),
    (
        "f",
        "fn f() { g(c\"a\"); }\n",
        "f",
        "fn f() { g(b\"a\"); }\n",
    ),
    (
        "f",
        "fn f() { g(r\"a\\n\"); }\n",
        "f",
        "fn f() { g(\"a\\n\"); }\n",
    ),
    (
        "f",
        "fn f() { g(br\"a\"); }\n",
        "f",
        "fn f() { g(r\"a\"); }\n",
    ),
    ("f", "fn f() { g(b'a'); }\n", "f", "fn f() { g('a'); }\n"),
    // And inside a macro call.
    (
        "f",
        "fn f() { println!(b\"a\"); }\n",
        "f",
        "fn f() { println!(\"a\"); }\n",
    ),
    // A literal's spelling is its text: `0x10` and `16` are one value but differ, which
    // can only keep apart what is the same, never merge what is not.
    ("f", "fn f() -> u8 { 0x10 }\n", "f", "fn f() -> u8 { 16 }\n"),
    ("f", "fn f() { g(1u8); }\n", "f", "fn f() { g(1u16); }\n"),
    ("f", "fn f() { g(1.0); }\n", "f", "fn f() { g(1.0f32); }\n"),
    ("f", "fn f() { g(-1); }\n", "f", "fn f() { g(1); }\n"),
    ("f", "fn f() { g(true); }\n", "f", "fn f() { g(false); }\n"),
    // The tokens inside a macro call.
    (
        "f",
        "fn f() {\n    println!(\"a {}\", x);\n}\n",
        "f",
        "fn f() {\n    println!(\"b {}\", x);\n}\n",
    ),
    (
        "f",
        "fn f() { m!(a + b); }\n",
        "f",
        "fn f() { m!(a - b); }\n",
    ),
    ("f", "fn f() { m!(a b); }\n", "f", "fn f() { m!(b a); }\n"),
    (
        "f",
        "fn f() { m!(a, b); }\n",
        "f",
        "fn f() { m!(a, b,); }\n",
    ),
    ("f", "fn f() { m!(a); }\n", "f", "fn f() { m![a]; }\n"),
    // The order of a struct's fields, of an enum's variants, of a `match`'s arms and
    // of `use` lines, in a module and in a body.
    (
        "S",
        "struct S {\n    a: u8,\n    b: u16,\n}\n",
        "S",
        "struct S {\n    b: u16,\n    a: u8,\n}\n",
    ),
    ("E", "enum E { A, B }\n", "E", "enum E { B, A }\n"),
    (
        "f",
        "fn f(x: u8) -> u8 {\n    match x {\n        1 => a,\n        _ => b,\n    }\n}\n",
        "f",
        "fn f(x: u8) -> u8 {\n    match x {\n        _ => b,\n        1 => a,\n    }\n}\n",
    ),
    (
        "",
        "use a::x;\nuse b::y;\nfn f() {}\n",
        "",
        "use b::y;\nuse a::x;\nfn f() {}\n",
    ),
    (
        "f",
        "fn f() {\n    use a::x;\n    use b::y;\n}\n",
        "f",
        "fn f() {\n    use b::y;\n    use a::x;\n}\n",
    ),
    ("", "use a::{x, y};\n", "", "use a::{y, x};\n"),
    // Traps a careful reader of Rust would set.
    (
        "f",
        "fn f() { g(x as u8); }\n",
        "f",
        "fn f() { g(x as u16); }\n",
    ),
    ("f", "fn f() { g(a..b); }\n", "f", "fn f() { g(a..=b); }\n"),
    ("f", "fn f() { g(a..); }\n", "f", "fn f() { g(..a); }\n"),
    ("f", "fn f(x: &dyn T) {}\n", "f", "fn f(x: &impl T) {}\n"),
    ("f", "fn f(x: Box<u8>) {}\n", "f", "fn f(x: Box<u16>) {}\n"),
    ("f", "fn f() -> R { g()? }\n", "f", "fn f() -> R { g() }\n"),
    ("f", "fn f() { g().await; }\n", "f", "fn f() { g(); }\n"),
    ("f", "fn f() { g::<u8>(); }\n", "f", "fn f() { g(); }\n"),
    (
        "f",
        "fn f() { g::<u8>(); }\n",
        "f",
        "fn f() { g::<u16>(); }\n",
    ),
    (
        "f",
        "fn f() { 'a: loop { break 'a; } }\n",
        "f",
        "fn f() { 'a: loop { break; } }\n",
    ),
    (
        "f",
        "fn f() { 'a: loop { break; } }\n",
        "f",
        "fn f() { loop { break; } }\n",
    ),
    (
        "f",
        "fn f() { g(S { a }); }\n",
        "f",
        "fn f() { g(S { a: b }); }\n",
    ),
    (
        "f",
        "fn f() { g(S { a, ..d }); }\n",
        "f",
        "fn f() { g(S { a }); }\n",
    ),
    ("f", "fn f() { g(!x); }\n", "f", "fn f() { g(-x); }\n"),
    (
        "f",
        "fn f() { if a { b } else { c } }\n",
        "f",
        "fn f() { if a { c } else { b } }\n",
    ),
    (
        "f",
        "fn f() { let a = 1; let b = 2; }\n",
        "f",
        "fn f() { let b = 2; let a = 1; }\n",
    ),
    ("f", "fn f() { g(x.0); }\n", "f", "fn f() { g(x.1); }\n"),
    ("f", "fn f() { g(&&x); }\n", "f", "fn f() { g(&x); }\n"),
    ("f", "fn f() { g(a::b()); }\n", "f", "fn f() { g(b()); }\n"),
    (
        "f",
        "fn f() { g(crate::b()); }\n",
        "f",
        "fn f() { g(super::b()); }\n",
    ),
    // An inner attribute in a body, and an outer one on a statement.
    (
        "f",
        "fn f() {\n    #![allow(unused)]\n    g();\n}\n",
        "f",
        "fn f() {\n    g();\n}\n",
    ),
    (
        "f",
        "fn f() {\n    #[cfg(test)]\n    g();\n}\n",
        "f",
        "fn f() {\n    g();\n}\n",
    ),
    // `#[doc]` is an attribute, not a comment, and stays in the hash: see SOURCES.
    ("f", "#[doc = \"a\"]\nfn f() {}\n", "f", "fn f() {}\n"),
];

#[test]
fn equal_rows_have_equal_shape() {
    let mut failures = Vec::new();
    for (na, a, nb, b) in EQUAL {
        let (ha, ta) = shape(na, a);
        let (hb, tb) = shape(nb, b);
        if ha != hb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(
        failures.is_empty(),
        "EQUAL rows differ:\n{}",
        failures.join("\n")
    );
}

#[test]
fn different_rows_have_different_shape() {
    let mut failures = Vec::new();
    for (na, a, nb, b) in DIFFERENT {
        let (ha, ta) = shape(na, a);
        let (hb, tb) = shape(nb, b);
        if ha == hb {
            failures.push(format!("{a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(
        failures.is_empty(),
        "DIFFERENT rows are equal:\n{}",
        failures.join("\n")
    );
}

/// The four doc forms are dropped where they are a definition's own nodes: inside a
/// function's body, and between the items of the module, whose text holds them.
#[test]
fn every_doc_comment_form_is_a_comment() {
    let body = "fn f() {\n    /// a\n    //! b\n    /** c */\n    /*! d */\n    let x = 1;\n}\n";
    let (with, t) = shape("f", body);
    assert!(!t.contains("comment"), "{t}");
    assert_eq!(with, shape("f", "fn f() {\n    let x = 1;\n}\n").0);
    let module = "//! a\n/*! b */\nfn f() {}\n/// c\n/** d */\nconst N: u8 = 1;\n";
    let (with, t) = shape("", module);
    assert!(!t.contains("comment"), "{t}");
    assert_eq!(with, shape("", "fn f() {}\nconst N: u8 = 1;\n").0);
}
