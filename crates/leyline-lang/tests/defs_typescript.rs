//! TypeScript's, TSX's and JavaScript's definitions, found by the generic extractor from
//! the data files alone: each row is a snippet and the exact `(name, kind, parent)` list
//! of its definitions after the module.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{FileDefs, Ready, analyze};

fn lang(name: &str) -> &'static Ready {
    testing::ready(name)
}

fn ts() -> &'static Ready {
    lang("typescript")
}

/// Each definition after the module as `(name, kind, parent's name)`; a member of the
/// module has the parent `""`. Panics if the module is not first or any definition is
/// partial.
fn rows(lang: &Ready, src: &str) -> Vec<(String, String, String)> {
    let f = analyze(lang, src.as_bytes());
    assert_eq!(f.defs[0].kind, "module");
    assert!(
        f.defs.iter().all(|d| !d.partial),
        "{}: a parse error in {src:?}",
        lang.language().name
    );
    f.defs
        .iter()
        .skip(1)
        .map(|d| {
            let parent = d.parent.map(|p| f.defs[p as usize].name.clone());
            (d.name.clone(), d.kind.clone(), parent.unwrap_or_default())
        })
        .collect()
}

fn owned(v: &[(&str, &str, &str)]) -> Vec<(String, String, String)> {
    v.iter()
        .map(|&(n, k, p)| (n.to_string(), k.to_string(), p.to_string()))
        .collect()
}

fn def<'f>(f: &'f FileDefs, name: &str) -> &'f sorcerer_leyline_lang::Definition {
    f.defs
        .iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition {name} in {f:?}"))
}

#[test]
fn function_declaration() {
    assert_eq!(
        rows(ts(), "export function net(a: number) { return a }\n"),
        owned(&[("net", "function", "")])
    );
}

#[test]
fn arrow_bound_to_const() {
    let src = "export const RefundSummary = async ({ id }: P) => { return null }\n";
    assert_eq!(rows(ts(), src), owned(&[("RefundSummary", "function", "")]));
}

#[test]
fn default_export_named() {
    assert_eq!(
        rows(ts(), "export default function Page() {}\n"),
        owned(&[("Page", "function", "")])
    );
}

#[test]
fn default_export_anonymous() {
    assert_eq!(
        rows(ts(), "export default function () {}\n"),
        owned(&[("default", "function", "")])
    );
}

#[test]
fn inside_default_export_object() {
    assert_eq!(
        rows(ts(), "export default { routes() {}, name: \"x\" }\n"),
        owned(&[
            ("default", "object", ""),
            ("default.routes", "method", "default"),
        ])
    );
}

#[test]
fn overloads_are_one_definition() {
    let src = "\
export function formatMoney(cents: number): string;
export function formatMoney(cents: number, currency: string): string;
export function formatMoney(cents: number, currency = \"USD\"): string {
  return `${currency} ${cents / 100}`;
}
";
    assert_eq!(rows(ts(), src), owned(&[("formatMoney", "function", "")]));
    let f = analyze(ts(), src.as_bytes());
    let d = def(&f, "formatMoney");
    assert_eq!((d.start_line, d.end_line), (1, 5));
}

#[test]
fn class_members() {
    assert_eq!(
        rows(ts(), "class A { x = 1; m() {} static s() {} }\n"),
        owned(&[
            ("A", "class", ""),
            ("A.x", "field", "A"),
            ("A.m", "method", "A"),
            ("A.s", "method", "A"),
        ])
    );
}

#[test]
fn types() {
    let src = "interface Order {}\ntype K = \"a\"\nenum E { A }\n";
    assert_eq!(
        rows(ts(), src),
        owned(&[
            ("Order", "interface", ""),
            ("K", "type", ""),
            ("E", "enum", ""),
        ])
    );
}

#[test]
fn top_level_const() {
    assert_eq!(
        rows(ts(), "const API = \"/api\"\n"),
        owned(&[("API", "variable", "")])
    );
}

#[test]
fn jsx_component_tsx() {
    let src = "\
export const Card = ({ title }: { title: string }) => {
  return <div className=\"card\">{title}</div>;
};
";
    assert_eq!(
        sorcerer_leyline_lang::for_path("app/card.tsx").map(|l| l.name),
        Some("tsx")
    );
    assert_eq!(rows(lang("tsx"), src), owned(&[("Card", "function", "")]));
}

#[test]
fn comment_joins_definition() {
    let src = "const a = 1;\n\n/** doc */\nexport function f() {}\n";
    let f = analyze(ts(), src.as_bytes());
    let d = def(&f, "f");
    assert_eq!((d.start_line, d.end_line), (3, 4));
    assert_eq!(
        &src[d.start_byte as usize..d.end_byte as usize],
        "/** doc */\nexport function f() {}"
    );
}

#[test]
fn javascript_module() {
    let src = "module.exports = function handler() {};\n\nexport function g() {}\n";
    assert_eq!(
        sorcerer_leyline_lang::for_path("lib/handler.js").map(|l| l.name),
        Some("javascript")
    );
    assert_eq!(
        rows(lang("javascript"), src),
        owned(&[("handler", "function", ""), ("g", "function", "")])
    );
}

// Beyond the rows of the brief: the other choices of the data files.

#[test]
fn paths_map_to_the_three_languages() {
    let lang = |p| sorcerer_leyline_lang::for_path(p).map(|l| l.name);
    for p in ["a.ts", "src/a.mts", "src/a.cts", "types/next-env.d.ts"] {
        assert_eq!(lang(p), Some("typescript"), "{p}");
    }
    assert_eq!(lang("app/page.tsx"), Some("tsx"));
    for p in ["a.js", "a.mjs", "a.cjs", "components/a.jsx"] {
        assert_eq!(lang(p), Some("javascript"), "{p}");
    }
    assert_eq!(lang("node_modules/react/index.js"), None);
    assert_eq!(lang("a/node_modules/b/c.d.ts"), None);
}

#[test]
fn a_decorator_starts_its_member() {
    let src = "class A {\n  @Get()\n  m() {}\n}\n";
    let f = analyze(ts(), src.as_bytes());
    let m = def(&f, "A.m");
    assert_eq!((m.start_line, m.end_line), (2, 3));
}

#[test]
fn method_overloads_and_accessors_are_one_method() {
    let src = "class A {\n  m(a: string): void;\n  m(a: number): void;\n  m(a: any) {}\n  get v() { return 1 }\n  set v(x) {}\n}\n";
    assert_eq!(
        rows(ts(), src),
        owned(&[
            ("A", "class", ""),
            ("A.m", "method", "A"),
            ("A.v", "method", "A")
        ])
    );
}

#[test]
fn namespaces_and_declarations_hold_members() {
    let src = "namespace N { export const a = 1 }\ndeclare module \"x\" { function y(): void }\ndeclare function z(): void;\n";
    assert_eq!(
        rows(ts(), src),
        owned(&[
            ("N", "namespace", ""),
            ("N.a", "variable", "N"),
            ("x", "namespace", ""),
            ("x.y", "function", "x"),
            ("z", "function", ""),
        ])
    );
}

#[test]
fn what_is_inside_a_function_or_an_interface_is_no_definition() {
    let src = "interface I { m(): void; p: string }\nfunction f() { const g = () => 1; class K {} }\nconst h = () => { function inner() {} };\n";
    assert_eq!(
        rows(ts(), src),
        owned(&[
            ("I", "interface", ""),
            ("f", "function", ""),
            ("h", "function", ""),
        ])
    );
}

#[test]
fn a_declaration_of_several_names_is_named_by_its_first() {
    // A known limit (SOURCES): `b` is in `a`'s definition.
    assert_eq!(
        rows(ts(), "export const a = 1, b = 2;\n"),
        owned(&[("a", "variable", "")])
    );
    // A destructuring pattern names nothing.
    assert_eq!(rows(ts(), "const { a, b } = x;\n"), owned(&[]));
}

#[test]
fn other_default_exports() {
    assert_eq!(
        rows(ts(), "export default class {}\n"),
        owned(&[("default", "class", "")])
    );
    assert_eq!(
        rows(ts(), "export default async () => {}\n"),
        owned(&[("default", "function", "")])
    );
    assert_eq!(
        rows(
            lang("javascript"),
            "export default class Shop { open() {} }\n"
        ),
        owned(&[("Shop", "class", ""), ("Shop.open", "method", "Shop")])
    );
}

#[test]
fn a_typescript_file_with_jsx_is_partial_where_tsx_is_not() {
    let src = "export const C = () => <div>hi</div>;\n";
    assert!(analyze(ts(), src.as_bytes()).defs[0].partial);
    assert!(!analyze(lang("tsx"), src.as_bytes()).defs[0].partial);
}

#[test]
fn javascript_classes_and_jsx() {
    let src = "/** A card. */\nexport function Card({ title }) {\n  return <div>{title}</div>;\n}\nclass Till { total = 0; ring(n) { this.total += n } }\n";
    let f = analyze(lang("javascript"), src.as_bytes());
    assert_eq!(def(&f, "Card").start_line, 1);
    assert_eq!(
        rows(lang("javascript"), src),
        owned(&[
            ("Card", "function", ""),
            ("Till", "class", ""),
            ("Till.total", "field", "Till"),
            ("Till.ring", "method", "Till"),
        ])
    );
}

#[test]
fn a_javascript_decorator_is_inside_its_member() {
    let src = "class A {\n  @bound\n  m() {}\n}\n";
    let f = analyze(lang("javascript"), src.as_bytes());
    assert!(!f.defs[0].partial);
    assert_eq!(def(&f, "A.m").start_line, 2);
}

#[test]
fn declare_global_holds_members_of_the_module() {
    let src = "declare global {\n  interface Window { shop: string }\n}\n";
    assert_eq!(rows(ts(), src), owned(&[("Window", "interface", "")]));
}

#[test]
fn ambient_overloads_are_one_definition() {
    let src = "declare function a(x: string): void;\ndeclare function a(x: number): void;\n";
    for l in [ts(), lang("tsx")] {
        assert_eq!(
            rows(l, src),
            owned(&[("a", "function", "")]),
            "{}",
            l.language().name
        );
    }
    let f = analyze(ts(), src.as_bytes());
    let d = def(&f, "a");
    assert_eq!((d.start_line, d.end_line), (1, 2));
}

#[test]
fn an_ambient_declaration_starts_at_declare_with_its_comment() {
    let src = "const z = 1;\n\n/** a doc */\ndeclare function a(): void;\n/** c doc */\ndeclare const c: number;\nexport declare function e(): void;\n";
    for l in [ts(), lang("tsx")] {
        let f = analyze(l, src.as_bytes());
        let text = |n: &str| {
            let d = def(&f, n);
            &src[d.start_byte as usize..d.end_byte as usize]
        };
        assert_eq!(
            text("a"),
            "/** a doc */\ndeclare function a(): void;",
            "{}",
            l.language().name
        );
        assert_eq!(
            text("c"),
            "/** c doc */\ndeclare const c: number;",
            "{}",
            l.language().name
        );
        assert_eq!(
            text("e"),
            "export declare function e(): void;",
            "{}",
            l.language().name
        );
    }
}

#[test]
fn declared_modules_namespaces_and_classes_hold_members() {
    let src = "declare module \"x\" {\n  function y(): void;\n  function y(a: number): void;\n}\ndeclare namespace N { const n: number }\ndeclare class K { m(): void }\ndeclare global {\n  interface Window { shop: string }\n}\n";
    assert_eq!(
        rows(ts(), src),
        owned(&[
            ("x", "namespace", ""),
            ("x.y", "function", "x"),
            ("N", "namespace", ""),
            ("N.n", "variable", "N"),
            ("K", "class", ""),
            ("K.m", "method", "K"),
            ("Window", "interface", ""),
        ])
    );
    let f = analyze(ts(), src.as_bytes());
    assert_eq!(def(&f, "x").start_byte, 0);
}
