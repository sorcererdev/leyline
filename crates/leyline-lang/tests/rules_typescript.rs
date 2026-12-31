//! TypeScript's, TSX's and JavaScript's normalisation: comments and layout only, as for
//! Rust. Formatting differences of layout hash the same, real changes do not. Each row
//! is a language, a definition name and source, then another name and source.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Hash, Idents, analyze, normalized_text};

/// The `shape` of definition `name` in `src` of `language`, and its normalised text.
fn shape(language: &str, name: &str, src: &str) -> (Hash, String) {
    let lang = testing::ready(language);
    let file = analyze(lang, src.as_bytes());
    assert!(
        file.defs.iter().all(|d| !d.partial),
        "{language}: a parse error in {src:?}"
    );
    let i = file
        .defs
        .iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?} in {src:?}"));
    let text = normalized_text(lang, src.as_bytes(), i, Idents::Keep).unwrap();
    (file.defs[i].shape, text)
}

type Row = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
);

// (language, name in the first source, first source, name in the second, second source)
const EQUAL: &[Row] = &[
    // A comment of each form added inside a function body: line, block and JSDoc.
    (
        "typescript",
        "f",
        "function f() {\n  const x = 1;\n  g(x);\n}\n",
        "f",
        "function f() {\n  // c\n  const x = 1;\n  g(x);\n}\n",
    ),
    (
        "typescript",
        "f",
        "function f() {\n  const x = 1;\n  g(x);\n}\n",
        "f",
        "function f() {\n  const x = /* c */ 1;\n  g(x);\n}\n",
    ),
    (
        "typescript",
        "f",
        "function f() {\n  const x = 1;\n  g(x);\n}\n",
        "f",
        "function f() {\n  /** c */\n  const x = 1;\n  g(x);\n}\n",
    ),
    // A comment that leads a definition is in its span, not its hash; nor the module's.
    (
        "typescript",
        "f",
        "export function f() {}\n",
        "f",
        "/** Does f. */\nexport function f() {}\n",
    ),
    (
        "typescript",
        "",
        "export function f() {}\n",
        "",
        "/** Does f. */\nexport function f() {}\n",
    ),
    // Layout: indentation, line breaks between tokens, spaces.
    (
        "typescript",
        "f",
        "function f(a: number, b: number): number { return a + b }\n",
        "f",
        "function f(\n    a: number,\n    b: number\n): number {\n    return a + b\n}\n",
    ),
    (
        "typescript",
        "Order",
        "interface Order { id: string; total: number }\n",
        "Order",
        "interface Order {\n  id: string;\n  total: number\n}\n",
    ),
    (
        "javascript",
        "f",
        "const f = (a) => a.map((b) => b * 2);\n",
        "f",
        "const f = (a) =>\n  a.map((b) =>\n    b * 2);\n",
    ),
    // A comment inside JSX's braces is dropped; the braces stay.
    (
        "tsx",
        "C",
        "const C = () => <div>{x}</div>;\n",
        "C",
        "const C = () => <div>{/* c */ x}</div>;\n",
    ),
    // JSX attributes on other lines.
    (
        "tsx",
        "C",
        "const C = () => <a href=\"/x\" className=\"y\">z</a>;\n",
        "C",
        "const C = () =>\n  <a\n    href=\"/x\"\n    className=\"y\"\n  >z</a>;\n",
    ),
];

const DIFFERENT: &[Row] = &[
    // An operator, a literal, a called name.
    (
        "typescript",
        "f",
        "function f(a) { return a + 1 }\n",
        "f",
        "function f(a) { return a - 1 }\n",
    ),
    (
        "typescript",
        "f",
        "function f(a) { return a + 1 }\n",
        "f",
        "function f(a) { return a + 2 }\n",
    ),
    (
        "typescript",
        "f",
        "function f(a) { return g(a) }\n",
        "f",
        "function f(a) { return h(a) }\n",
    ),
    // `==` is not `===`; `a?.b` is not `a.b`.
    (
        "typescript",
        "f",
        "function f(a) { return a == 1 }\n",
        "f",
        "function f(a) { return a === 1 }\n",
    ),
    (
        "typescript",
        "f",
        "function f(a) { return a?.b }\n",
        "f",
        "function f(a) { return a.b }\n",
    ),
    // A type is code: another annotation, an `as`, a `readonly`.
    (
        "typescript",
        "f",
        "function f(a: number) {}\n",
        "f",
        "function f(a: string) {}\n",
    ),
    (
        "typescript",
        "f",
        "function f(a) { return a as B }\n",
        "f",
        "function f(a) { return a }\n",
    ),
    (
        "typescript",
        "Order",
        "interface Order { readonly id: string }\n",
        "Order",
        "interface Order { id: string }\n",
    ),
    // Whitespace inside a string or a template is its contents.
    (
        "typescript",
        "f",
        "function f() { return \"a b\" }\n",
        "f",
        "function f() { return \"a  b\" }\n",
    ),
    (
        "typescript",
        "f",
        "function f(x) { return `a ${x} b` }\n",
        "f",
        "function f(x) { return `a ${x}  b` }\n",
    ),
    // A line break after `return` ends the statement: `x` is not returned.
    (
        "javascript",
        "f",
        "function f() { return x }\n",
        "f",
        "function f() { return\nx }\n",
    ),
    // JSX text is content.
    (
        "tsx",
        "C",
        "const C = () => <p>a b</p>;\n",
        "C",
        "const C = () => <p>ab</p>;\n",
    ),
    // `async`, and a generator's `*`.
    (
        "typescript",
        "f",
        "async function f() {}\n",
        "f",
        "function f() {}\n",
    ),
    (
        "javascript",
        "f",
        "function* f() {}\n",
        "f",
        "function f() {}\n",
    ),
    // `let` is not `const`, and `export` is part of the definition.
    ("typescript", "a", "let a = 1;\n", "a", "const a = 1;\n"),
    (
        "typescript",
        "f",
        "export function f() {}\n",
        "f",
        "function f() {}\n",
    ),
    // A decorator is part of the member it decorates.
    (
        "typescript",
        "A.m",
        "class A {\n  @Get()\n  m() {}\n}\n",
        "A.m",
        "class A {\n  @Post()\n  m() {}\n}\n",
    ),
    // Formatter differences that no rule removes (SOURCES): the quotes of a string, an
    // optional semicolon, a trailing comma.
    (
        "typescript",
        "f",
        "function f() { return 'a' }\n",
        "f",
        "function f() { return \"a\" }\n",
    ),
    (
        "typescript",
        "f",
        "function f() { g(); }\n",
        "f",
        "function f() { g() }\n",
    ),
    (
        "typescript",
        "f",
        "function f() { g(a, b) }\n",
        "f",
        "function f() { g(a, b,) }\n",
    ),
    // ... and the parentheses a formatter puts around JSX of several lines.
    (
        "tsx",
        "C",
        "const C = () => <a href=\"/x\">z</a>;\n",
        "C",
        "const C = () => (\n  <a href=\"/x\">z</a>\n);\n",
    ),
];

#[test]
fn equal_rows_have_equal_shape() {
    let mut failures = Vec::new();
    for (lang, na, a, nb, b) in EQUAL {
        let (ha, ta) = shape(lang, na, a);
        let (hb, tb) = shape(lang, nb, b);
        if ha != hb {
            failures.push(format!("{lang}: {a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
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
    for (lang, na, a, nb, b) in DIFFERENT {
        let (ha, ta) = shape(lang, na, a);
        let (hb, tb) = shape(lang, nb, b);
        if ha == hb {
            failures.push(format!("{lang}: {a:?}\n  {ta}\n{b:?}\n  {tb}\n"));
        }
    }
    assert!(
        failures.is_empty(),
        "DIFFERENT rows are equal:\n{}",
        failures.join("\n")
    );
}

/// Every comment form is dropped, inside a body and between the module's definitions.
#[test]
fn every_comment_form_is_a_comment() {
    for lang in ["typescript", "tsx", "javascript"] {
        let body = "function f() {\n  // a\n  /* b */\n  /** c */\n  const x = 1;\n}\n";
        let (with, t) = shape(lang, "f", body);
        assert!(!t.contains("comment"), "{lang}: {t}");
        assert_eq!(
            with,
            shape(lang, "f", "function f() {\n  const x = 1;\n}\n").0
        );
        let module = "// a\nfunction f() {}\n\n/* b */\n\nconst N = 1;\n";
        let (with, t) = shape(lang, "", module);
        assert!(!t.contains("comment"), "{lang}: {t}");
        assert_eq!(with, shape(lang, "", "function f() {}\nconst N = 1;\n").0);
    }
}
