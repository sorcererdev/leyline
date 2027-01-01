//! Rust's definitions and their addresses, found by the generic extractor from the data
//! files alone.

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Ready, address, analyze, container_name, own_name, parse_address};

const PATH: &str = "src/shop.rs";

fn rs() -> &'static Ready {
    testing::ready("rust")
}

/// Each definition of `src` as its address in `src/shop.rs` and its kind.
fn listed(src: &str) -> Vec<(String, String)> {
    let f = analyze(rs(), src.as_bytes());
    f.defs
        .into_iter()
        .map(|d| (address(PATH, &d.name), d.kind))
        .collect()
}

/// `(name, kind)` rows as the addresses `listed` gives: the module's address is the
/// path, any other's is `path:name`.
fn rows(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|&(name, kind)| (address(PATH, name), kind.to_string()))
        .collect()
}

#[test]
fn every_kind_of_item_is_a_definition() {
    let src = "\
fn free() {}
struct Point { x: i32 }
enum Colour { Red }
union Bits { a: u32, b: f32 }
trait Shape {}
type Meters = f64;
const LIMIT: u32 = 1;
static GREETING: &str = \"hi\";
macro_rules! twice { ($e:expr) => { $e; $e }; }
mod inner {}
impl Point {}
";
    let f = analyze(rs(), src.as_bytes());
    assert_eq!(f.language, "rust");
    assert!(f.defs.iter().all(|d| !d.partial));
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("free", "function"),
            ("Point", "struct"),
            ("Colour", "enum"),
            ("Bits", "union"),
            ("Shape", "trait"),
            ("Meters", "type"),
            ("LIMIT", "constant"),
            ("GREETING", "static"),
            ("twice", "macro"),
            ("inner", "module"),
            ("impl Point", "impl"),
        ])
    );
}

#[test]
fn an_impl_is_named_by_its_header() {
    let src = "\
impl Foo {}
impl<T> Foo<T> {}
impl Display for Foo {
    fn fmt(&self, f: &mut Formatter) -> Result { Ok(()) }
}
impl<T: Clone> From<Bar<T>> for Foo<T> where T: Copy {}
unsafe impl Send for Foo {}
impl<'a> Versions<'a> {}
impl Versions<'_> {}
impl !Sync for Foo {}
";
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("impl Foo", "impl"),
            ("impl Foo<T>", "impl"),
            ("impl Display for Foo", "impl"),
            ("impl Display for Foo.fmt", "function"),
            ("impl From<Bar<T>> for Foo<T>", "impl"),
            ("impl Send for Foo", "impl"),
            ("impl Versions<'a>", "impl"),
            ("impl Versions<'_>", "impl"),
            // A negative implementation (unstable) keeps its `!`, as its own part.
            ("impl ! Sync for Foo", "impl"),
        ])
    );
}

/// The name joins the header's parts with single spaces, however they are laid out:
/// a line break or a run of spaces between two parts, or between two words of a part
/// (after a comma), is one space.
#[test]
fn breaks_between_an_impl_header_s_parts_are_not_its_name() {
    let src = "impl<K, V>\n    Into<Vec<(K,   V)>>\n    for\n    Map<K,\n V>\n{}\n";
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("impl Into<Vec<(K, V)>> for Map<K, V>", "impl")
        ])
    );
}

/// A known limit: a header rewrapped inside its brackets is another name. Whitespace is
/// collapsed, not removed, so a line break beside `<`, `>` or `(`, and rustfmt's trailing
/// comma, stay in the name. This is the header above as rustfmt wraps it.
#[test]
fn a_header_rewrapped_inside_its_brackets_is_another_name() {
    let src = "impl<K, V> Into<\n    Vec<(K, V)>,\n> for Map<K, V>\n{}\n";
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("impl Into< Vec<(K, V)>, > for Map<K, V>", "impl")
        ])
    );
}

/// A known limit: spacing inside an impl header's trait or type is part of its name.
/// `impl Foo<A,B>` and `impl Foo<A, B>` are two names with one shape.
#[test]
fn spacing_inside_an_impl_header_is_another_name() {
    let tight = analyze(rs(), b"impl Foo<A,B> {}\n");
    let spaced = analyze(rs(), b"impl Foo<A, B> {}\n");
    assert_eq!(tight.defs[1].name, "impl Foo<A,B>");
    assert_eq!(spaced.defs[1].name, "impl Foo<A, B>");
    assert_eq!(tight.defs[1].shape, spaced.defs[1].shape);
}

/// Visibility and a function's qualifiers are not in its name.
#[test]
fn visibility_and_qualifiers_are_not_in_the_name() {
    let src = "\
pub(crate) struct Point;
pub(super) fn shared() {}
pub(crate) mod inner {
    pub(in crate::inner) fn deep() {}
}
async fn fetch() {}
const fn square(x: u32) -> u32 { x * x }
unsafe fn raw() {}
extern \"C\" fn callback() {}
pub async unsafe fn all_of_them() {}
";
    assert!(
        analyze(rs(), src.as_bytes())
            .defs
            .iter()
            .all(|d| !d.partial)
    );
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("Point", "struct"),
            ("shared", "function"),
            ("inner", "module"),
            ("inner.deep", "function"),
            ("fetch", "function"),
            ("square", "function"),
            ("raw", "function"),
            ("callback", "function"),
            ("all_of_them", "function"),
        ])
    );
}

/// The functions an `extern` block declares are not definitions: they are part of the
/// module.
#[test]
fn an_extern_block_s_functions_are_not_definitions() {
    let src =
        "extern \"C\" {\n    fn abs(x: i32) -> i32;\n    static errno: i32;\n}\nfn after() {}\n";
    assert!(
        analyze(rs(), src.as_bytes())
            .defs
            .iter()
            .all(|d| !d.partial)
    );
    assert_eq!(listed(src), rows(&[("", "module"), ("after", "function")]));
}

#[test]
fn an_impl_for_a_reference_a_tuple_a_trait_object_or_a_path() {
    let src = "\
impl<'a, T> Shape for &'a T {}
impl<A, B> Shape for (A, B) {}
impl dyn Shape {}
impl fmt::Display for a::b::Foo {
    fn fmt(&self) {}
}
";
    assert!(
        analyze(rs(), src.as_bytes())
            .defs
            .iter()
            .all(|d| !d.partial)
    );
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("impl Shape for &'a T", "impl"),
            ("impl Shape for (A, B)", "impl"),
            ("impl dyn Shape", "impl"),
            ("impl fmt::Display for a::b::Foo", "impl"),
            ("impl fmt::Display for a::b::Foo.fmt", "function"),
        ])
    );
}

/// `const _` (an unnamed constant, evaluated for its checks) is named `_`, and two of
/// them in one file are numbered as any two definitions of one name are.
#[test]
fn unnamed_constants_are_numbered() {
    let src = "const _: () = assert!(1 < 2);\nconst _: () = assert!(2 < 3);\n";
    assert_eq!(
        listed(src),
        rows(&[("", "module"), ("_", "constant"), ("_#2", "constant")])
    );
}

/// The header is in the block's hash: blocks that differ only in their generic
/// parameters, bounds, `where` clause or `unsafe` have one name and different hashes.
#[test]
fn the_whole_header_is_in_the_block_s_hash() {
    let block = |src: &str| {
        let f = analyze(rs(), src.as_bytes());
        let d = f.defs.into_iter().nth(1).unwrap();
        (d.name, d.shape)
    };
    let variants = [
        "impl<T> Foo<T> {}",
        "impl<T: Clone> Foo<T> {}",
        "impl<T> Foo<T> where T: Copy {}",
        "unsafe impl<T> Foo<T> {}",
    ];
    let got: Vec<_> = variants.iter().map(|s| block(s)).collect();
    assert!(got.iter().all(|(name, _)| name == "impl Foo<T>"), "{got:?}");
    for (i, a) in got.iter().enumerate() {
        for b in &got[i + 1..] {
            assert_ne!(a.1, b.1, "{a:?} {b:?}");
        }
    }
    // Two trait implementations for one type differ in their name and their hash.
    let (display, d) = block("impl Display for Foo {}");
    let (debug, g) = block("impl Debug for Foo {}");
    assert_ne!(display, debug);
    assert_ne!(d, g);
}

#[test]
fn two_blocks_of_one_name_are_numbered() {
    let src = "\
impl Foo {
    fn new() -> Foo { Foo }
}
impl Foo {
    fn new() -> Foo { Foo }
    fn old(&self) {}
}
";
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("impl Foo", "impl"),
            ("impl Foo.new", "function"),
            ("impl Foo#2", "impl"),
            ("impl Foo#2.new", "function"),
            ("impl Foo#2.old", "function"),
        ])
    );
}

#[test]
fn a_trait_and_an_inline_module_hold_their_members() {
    let src = "\
trait Shape {
    fn area(&self) -> f64;
    fn describe(&self) -> String { String::new() }
}
mod tests {
    fn helper() {}
    impl Foo {
        fn new() -> Foo { Foo }
    }
    mod deeper {
        fn leaf() {}
    }
}
";
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("Shape", "trait"),
            ("Shape.area", "function"),
            ("Shape.describe", "function"),
            ("tests", "module"),
            ("tests.helper", "function"),
            ("tests.impl Foo", "impl"),
            ("tests.impl Foo.new", "function"),
            ("tests.deeper", "module"),
            ("tests.deeper.leaf", "function"),
        ])
    );
}

#[test]
fn an_associated_constant_and_type_are_members() {
    let src = "\
trait Shape {
    type Output;
    const SIDES: u32;
}
impl Foo {
    const MAX: u32 = 9;
}
impl Shape for Foo {
    type Output = u8;
    const SIDES: u32 = 4;
}
";
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("Shape", "trait"),
            ("Shape.Output", "type"),
            ("Shape.SIDES", "constant"),
            ("impl Foo", "impl"),
            ("impl Foo.MAX", "constant"),
            ("impl Shape for Foo", "impl"),
            ("impl Shape for Foo.Output", "type"),
            ("impl Shape for Foo.SIDES", "constant"),
        ])
    );
}

#[test]
fn what_is_not_a_definition() {
    let src = "\
use std::fmt;
extern crate core;
mod declared;
fn outer() -> u8 {
    fn inner() {}
    struct Local;
    let add = |x: u8| x + 1;
    add(1)
}
enum Colour { Red, Rgb(u8, u8, u8), Named { name: String } }
struct Point { x: i32, y: i32 }
thread_local! { static DEPTH: u8 = 0; }
";
    let f = analyze(rs(), src.as_bytes());
    assert!(f.defs.iter().all(|d| !d.partial));
    assert_eq!(
        listed(src),
        rows(&[
            ("", "module"),
            ("outer", "function"),
            ("Colour", "enum"),
            ("Point", "struct"),
        ])
    );
}

#[test]
fn a_file_with_errors_and_an_empty_file_are_modules() {
    for src in ["", "// only a comment\n"] {
        assert_eq!(listed(src), rows(&[("", "module")]));
    }
    let f = analyze(rs(), b"fn ok() -> u8 { 1 }\n\nfn broken( {\n");
    assert_eq!(f.defs[0].kind, "module");
    assert!(f.defs[0].partial);
    let ok = f.defs.iter().find(|d| d.name == "ok").unwrap();
    assert!(!ok.partial);
}

/// A method of a trait implementation whose trait is written with a path is printed as
/// one address, and the address read back names it again.
#[test]
fn an_address_through_a_trait_path_is_one_address() {
    let src = "impl fmt::Display for Foo {\n    fn fmt(&self) {}\n}\n";
    let f = analyze(rs(), src.as_bytes());
    let index = f
        .defs
        .iter()
        .position(|d| d.name == "impl fmt::Display for Foo.fmt")
        .unwrap_or_else(|| panic!("{:?}", f.defs.iter().map(|d| &d.name).collect::<Vec<_>>()));
    let printed = address(PATH, &f.defs[index].name);
    assert_eq!(printed, "src/shop.rs:impl fmt::Display for Foo.fmt");
    let (path, name) = parse_address(&printed);
    assert_eq!(path, PATH);
    let found: Vec<usize> = (0..f.defs.len())
        .filter(|&i| f.defs[i].name == name)
        .collect();
    assert_eq!(found, [index]);
    assert_eq!(container_name(&f.defs, index), "impl fmt::Display for Foo");
    assert_eq!(own_name(&f.defs, index), "fmt");
}

#[test]
fn files_and_tests_are_the_language_s() {
    let lang = |p| sorcerer_leyline_lang::for_path(p).map(|l| l.name);
    assert_eq!(lang("src/lib.rs"), Some("rust"));
    assert_eq!(lang("crates/a/src/main.rs"), Some("rust"));
    // Nothing is left out by name: the engine reads committed trees only, and a
    // directory named `target` can hold source.
    assert_eq!(lang("target/debug/build/out.rs"), Some("rust"));
    assert_eq!(lang("src/target/mod.rs"), Some("rust"));
    assert_eq!(rs().language().test_paths(), ["tests/", "benches/"]);
}

/// The definitions whose `shape` differs between `a` and `b`, which must have the same
/// definitions; the module is `""`.
fn moved(a: &str, b: &str) -> Vec<String> {
    let (a, b) = (
        analyze(rs(), a.as_bytes()).defs,
        analyze(rs(), b.as_bytes()).defs,
    );
    let names = |defs: &[sorcerer_leyline_lang::Definition]| -> Vec<String> {
        defs.iter().map(|d| d.name.clone()).collect()
    };
    assert_eq!(names(&a), names(&b));
    a.iter()
        .zip(&b)
        .filter(|(x, y)| x.shape != y.shape)
        .map(|(x, _)| x.name.clone())
        .collect()
}

/// Each definition of `src` with its first and last line.
fn spans(src: &str) -> Vec<(String, u32, u32)> {
    analyze(rs(), src.as_bytes())
        .defs
        .into_iter()
        .map(|d| (d.name, d.start_line, d.end_line))
        .collect()
}

fn owned(v: &[(&str, u32, u32)]) -> Vec<(String, u32, u32)> {
    v.iter().map(|&(n, a, b)| (n.to_string(), a, b)).collect()
}

/// The two conditions the samples are gated by, as the text of a `cfg` attribute: two
/// definitions of one name, gated differently.
const SLASH: &str = "feature = \"slash\"";
const BACKSLASH: &str = "feature = \"backslash\"";

#[test]
fn an_attribute_is_in_its_item_s_hash() {
    assert_eq!(
        moved(
            "#[cfg(feature = \"slash\")]\nfn f() {}\n",
            "#[cfg(feature = \"backslash\")]\nfn f() {}\n"
        ),
        ["f"]
    );
    assert_eq!(
        moved(
            "#[cfg(feature = \"slash\")] fn f() {}\n",
            "#[cfg(feature = \"backslash\")] fn f() {}\n"
        ),
        ["f"]
    );
}

#[test]
fn an_attribute_starts_its_item() {
    let src = "fn a() {}\n#[cfg(feature = \"slash\")]\n/// Doc.\n#[inline]\nfn f() {}\n";
    assert_eq!(spans(src), owned(&[("", 1, 5), ("a", 1, 1), ("f", 2, 5)]));
    // Both attributes join, the one past the doc comment and the one before it.
    let cold = "fn a() {}\n#[cfg(feature = \"slash\")]\n/// Doc.\n#[cold]\nfn f() {}\n";
    assert_eq!(moved(src, cold), ["f"]);
    let backslash = "fn a() {}\n#[cfg(feature = \"backslash\")]\n/// Doc.\n#[inline]\nfn f() {}\n";
    assert_eq!(moved(src, backslash), ["f"]);
}

#[test]
fn a_derive_is_in_the_type_s_hash() {
    assert_eq!(
        moved(
            "#[derive(Debug)]\nstruct S;\n",
            "#[derive(Clone)]\nstruct S;\n"
        ),
        ["S"]
    );
    assert_eq!(spans("#[derive(Debug)]\nstruct S;\n")[1].1, 1);
}

#[test]
fn an_attribute_on_an_impl_an_inline_module_or_a_method_is_in_its_hash() {
    let block = |a: &str| format!("#[cfg({a})]\nimpl S {{\n    fn m() {{}}\n}}\n");
    assert_eq!(moved(&block(SLASH), &block(BACKSLASH)), ["impl S"]);
    assert_eq!(
        spans(&block(SLASH)),
        owned(&[("", 1, 4), ("impl S", 1, 4), ("impl S.m", 3, 3)])
    );
    let module = |a: &str| format!("#[cfg({a})]\nmod t {{\n    fn x() {{}}\n}}\n");
    assert_eq!(moved(&module("test"), &module(SLASH)), ["t"]);
    assert_eq!(spans(&module("test"))[1], ("t".to_string(), 1, 4));
    let method = |a: &str| format!("impl S {{\n    fn n() {{}}\n    #[{a}]\n    fn m() {{}}\n}}\n");
    assert_eq!(moved(&method("inline"), &method("cold")), ["impl S.m"]);
    assert_eq!(
        spans(&method("inline")),
        owned(&[
            ("", 1, 5),
            ("impl S", 1, 5),
            ("impl S.n", 2, 2),
            ("impl S.m", 3, 4)
        ])
    );
    let required = |a: &str| format!("trait T {{\n    #[{a}]\n    fn m();\n}}\n");
    assert_eq!(
        moved(&required("must_use"), &required("deprecated")),
        ["T.m"]
    );
    // At any depth.
    let deep = |a: &str| {
        format!("mod t {{\n    impl S {{\n        #[{a}]\n        fn m() {{}}\n    }}\n}}\n")
    };
    assert_eq!(moved(&deep("test"), &deep("inline")), ["t.impl S.m"]);
}

#[test]
fn cfg_variants_are_two_definitions() {
    let slash = "#[cfg(feature = \"slash\")]\nfn f() {}\n";
    let backslash = "#[cfg(feature = \"backslash\")]\nfn f() {}\n";
    let src = format!("{slash}{backslash}");
    assert_eq!(
        spans(&src),
        owned(&[("", 1, 4), ("f", 1, 2), ("f#2", 3, 4)])
    );
    let defs = analyze(rs(), src.as_bytes()).defs;
    let alone = |s: &str| analyze(rs(), s.as_bytes()).defs[1].shape;
    assert_eq!(defs[1].shape, alone(slash));
    assert_eq!(defs[2].shape, alone(backslash));
    assert_ne!(defs[1].shape, defs[2].shape);
}

#[test]
fn an_attribute_with_nothing_after_it_stays_in_the_module() {
    // Before a macro call, which breaks the join.
    let call = |a: &str| format!("#[{a}]\nm!();\nfn g() {{}}\n");
    assert_eq!(moved(&call("a"), &call("b")), [""]);
    assert_eq!(spans(&call("a"))[1], ("g".to_string(), 3, 3));
    // At the end of the file.
    let end = |a: &str| format!("fn g() {{}}\n#[{a}]\n");
    assert_eq!(moved(&end("a"), &end("b")), [""]);
    assert_eq!(spans(&end("a"))[1], ("g".to_string(), 1, 1));
    // An inner attribute is the module's.
    let inner = |a: &str| format!("#![allow({a})]\nfn g() {{}}\n");
    assert_eq!(moved(&inner("dead_code"), &inner("unused")), [""]);
    assert_eq!(spans(&inner("dead_code"))[1], ("g".to_string(), 2, 2));
}

/// An attribute before a `use` or a `mod foo;` is not carried past it to the function
/// after: that function holds only its own attribute.
#[test]
fn an_attribute_before_a_use_does_not_join_the_function_after() {
    let before_use =
        |a: &str, b: &str| format!("#[cfg({a})]\nuse a::b;\n#[{b}]\npub fn after_use() {{}}\n");
    assert_eq!(
        spans(&before_use(SLASH, "inline")),
        owned(&[("", 1, 4), ("after_use", 3, 4)])
    );
    assert_eq!(
        moved(
            &before_use(SLASH, "inline"),
            &before_use(BACKSLASH, "inline")
        ),
        [""]
    );
    assert_eq!(
        moved(&before_use(SLASH, "inline"), &before_use(SLASH, "cold")),
        ["after_use"]
    );
    let before_mod =
        |a: &str| format!("#[cfg({a})]\nmod foo;\n#[inline]\npub fn after_mod() {{}}\n");
    assert_eq!(
        spans(&before_mod(SLASH)),
        owned(&[("", 1, 4), ("after_mod", 3, 4)])
    );
    assert_eq!(moved(&before_mod(SLASH), &before_mod(BACKSLASH)), [""]);
}
