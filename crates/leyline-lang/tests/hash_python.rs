use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Definition, Hash, Idents, Ready, analyze, normalized_text};

fn py() -> &'static Ready {
    testing::ready("python")
}

fn index_of(defs: &[Definition], name: &str) -> usize {
    defs.iter()
        .position(|d| d.name == name)
        .unwrap_or_else(|| panic!("no definition named {name:?}"))
}

fn definition(src: &[u8], name: &str) -> Definition {
    let f = analyze(py(), src);
    let i = index_of(&f.defs, name);
    f.defs[i].clone()
}

fn shape(src: &str, name: &str) -> Hash {
    shape_bytes(src.as_bytes(), name)
}

fn shape_bytes(src: &[u8], name: &str) -> Hash {
    definition(src, name).shape
}

fn skeleton(src: &str, name: &str) -> Hash {
    definition(src.as_bytes(), name).skeleton
}

fn text(src: &str, name: &str, idents: Idents) -> String {
    let i = index_of(&analyze(py(), src.as_bytes()).defs, name);
    normalized_text(py(), src.as_bytes(), i, idents).unwrap()
}

const ADD: &str = "def add(a, b):\n    return a + b  # sum\n";

#[test]
fn text_hides_the_own_name_and_comments() {
    let t = text(ADD, "add", Idents::Keep);
    assert!(t.contains("$self") && !t.contains("\"add\"") && !t.contains("sum"));
    assert!(t.contains("(identifier =\"a\")") && t.contains("\"+\""));
    insta::assert_snapshot!(t);
}

#[test]
fn indexed_text_numbers_identifiers_by_first_use() {
    let t = text(ADD, "add", Idents::Indexed);
    assert!(t.contains("$1") && t.contains("$2") && !t.contains("\"a\"") && !t.contains("$3"));
}

#[test]
fn shape_ignores_name_comments_and_layout() {
    let base = shape(ADD, "add");
    assert_eq!(base, shape("def plus(a, b):\n    return a + b\n", "plus"));
    assert_eq!(
        base,
        shape("def add(a, b):\n\n    # why\n    return a + b\n", "add")
    );
    assert_eq!(base, shape("def add( a,b ) :\n        return a+b\n", "add"));
}

#[test]
fn shape_sees_real_changes() {
    let base = shape(ADD, "add");
    assert_ne!(base, shape("def add(a, b):\n    return a - b\n", "add"));
    assert_ne!(base, shape("def add(a, b):\n    return b + a\n", "add"));
    assert_ne!(base, shape("def add(x, y):\n    return x + y\n", "add"));
}

#[test]
fn skeleton_ignores_consistent_renaming_only() {
    let base = skeleton(ADD, "add");
    assert_eq!(base, skeleton("def add(x, y):\n    return x + y\n", "add"));
    assert_ne!(base, skeleton("def add(a, b):\n    return a + a\n", "add"));
    assert_ne!(base, skeleton("def add(a, b):\n    return a - b\n", "add"));
}

#[test]
fn shape_and_skeleton_never_coincide() {
    assert_ne!(shape("X = 1\n", "X"), skeleton("X = 1\n", "X"));
}

const SHOP: &str =
    "import os\n\nclass Shop:\n    rate = 2\n\n    def open(self):\n        return 1\n";

#[test]
fn a_change_belongs_to_the_innermost_definition() {
    let edited = SHOP.replace("return 1", "return 2");
    assert_ne!(shape(SHOP, "Shop.open"), shape(&edited, "Shop.open"));
    assert_eq!(shape(SHOP, "Shop"), shape(&edited, "Shop"));
    assert_eq!(shape(SHOP, ""), shape(&edited, ""));
}

#[test]
fn a_container_sees_its_own_statements_and_member_count() {
    assert_ne!(
        shape(SHOP, "Shop"),
        shape(&SHOP.replace("rate = 2", "rate = 3"), "Shop")
    );
    assert_eq!(
        shape(SHOP, "Shop"),
        shape(&SHOP.replace("def open", "def unlock"), "Shop")
    );
    let more = format!("{SHOP}\n    def close(self):\n        return 0\n");
    assert_ne!(shape(SHOP, "Shop"), shape(&more, "Shop"));
    assert_ne!(
        shape(SHOP, ""),
        shape(&SHOP.replace("import os", "import sys"), "")
    );
}

// Review Focus 3, 5, 4, 1
#[test]
fn crlf_and_lf_hash_the_same() {
    let lf = "def f():\n    return '''a\nb'''\n";
    assert_eq!(shape(lf, "f"), shape(&lf.replace('\n', "\r\n"), "f"));
}

#[test]
fn empty_and_comment_only_files_hash_the_same() {
    assert_eq!(shape("", ""), shape("# nothing here\n", ""));
}

#[test]
fn deep_nesting_does_not_overflow_the_stack() {
    let src = format!("X = {}1{}\n", "[".repeat(20_000), "]".repeat(20_000));
    let handle = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || analyze(py(), src.as_bytes()).defs.len())
        .unwrap();
    assert_eq!(handle.join().unwrap(), 2);
}

#[test]
fn different_invalid_bytes_hash_differently() {
    assert_ne!(
        shape_bytes(b"X = '\xff'\n", "X"),
        shape_bytes(b"X = '\xfe'\n", "X")
    );
}

#[test]
fn hashes_are_not_left_at_zero() {
    assert_ne!(shape(ADD, "add"), Hash([0; 32]));
    assert_ne!(skeleton(ADD, "add"), Hash([0; 32]));
}

#[test]
fn whitespace_inside_string_content_is_kept() {
    assert_ne!(
        shape("def f():\n    return ' \\n'\n", "f"),
        shape("def f():\n    return '\\n'\n", "f")
    );
    assert_ne!(
        shape("def f():\n    return 'a  b\\n'\n", "f"),
        shape("def f():\n    return 'a b\\n'\n", "f")
    );
    assert_ne!(
        shape("def f():\n    return 'hello\\n'\n", "f"),
        shape("def f():\n    return 'bye\\n'\n", "f")
    );
}

#[test]
fn crlf_and_lf_hash_the_same_in_string_content_with_children() {
    let lf = "def f():\n    return '''a\\tb\nc'''\n";
    assert_eq!(shape(lf, "f"), shape(&lf.replace('\n', "\r\n"), "f"));
}

fn tree(src: &str, name: &str) -> Hash {
    definition(src.as_bytes(), name).tree
}

#[test]
fn tree_changes_when_a_member_changes() {
    let edited = SHOP.replace("return 1", "return 2");
    assert_ne!(tree(SHOP, "Shop"), tree(&edited, "Shop"));
    assert_eq!(shape(SHOP, "Shop"), shape(&edited, "Shop"));
}

#[test]
fn tree_is_equal_for_identical_classes() {
    let src = "class A:\n    def f(self):\n        return 1\n\nclass B:\n    def f(self):\n        return 1\n";
    assert_eq!(tree(src, "A"), tree(src, "B"));
}

#[test]
fn two_one_method_test_classes_differ_in_tree() {
    let src = "class A(T):\n    def test_a(self):\n        x()\n\nclass B(T):\n    def test_b(self):\n        y()\n";
    assert_eq!(shape(src, "A"), shape(src, "B"));
    assert_ne!(tree(src, "A"), tree(src, "B"));
}

#[test]
fn tree_sees_member_order() {
    let ab = "class C:\n    def a(self):\n        return 1\n\n    def b(self):\n        return 2\n";
    let ba = "class C:\n    def b(self):\n        return 2\n\n    def a(self):\n        return 1\n";
    assert_eq!(shape(ab, "C"), shape(ba, "C"));
    assert_ne!(tree(ab, "C"), tree(ba, "C"));
}

#[test]
fn a_leaf_definitions_tree_is_not_its_shape() {
    let d = definition(ADD.as_bytes(), "add");
    assert_ne!(d.tree, d.shape);
}

#[test]
fn size_counts_items() {
    let src = "def add(a, b):\n    return a + b\n";
    let t = text(src, "add", Idents::Keep);
    // Count the items in the text: every leaf `(kind =\"...\")` or `(kind ~\"...\")`, every
    // quoted anonymous token and every `$` placeholder, skipping what is inside strings.
    let mut items = 0;
    let mut chars = t.chars().peekable();
    let mut in_string = false;
    let mut prev = ' ';
    while let Some(c) = chars.next() {
        if in_string {
            match c {
                '\\' => {
                    chars.next();
                }
                '"' => in_string = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' if prev == '=' || prev == '~' => in_string = true,
            '"' => {
                // An anonymous token: a quoted kind.
                items += 1;
                in_string = true;
            }
            '$' => items += 1,
            _ => {}
        }
        prev = c;
    }
    // A leaf `(kind =\"text\")` has one quoted body, counted by its `=` or `~` prefix above.
    let leaves = t.matches(" =\"").count() + t.matches(" ~\"").count();
    let items = items + leaves;
    assert_eq!(
        definition(src.as_bytes(), "add").size as usize,
        items,
        "{t}"
    );
    assert!(items > 5);
}
