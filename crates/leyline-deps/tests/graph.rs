//! The reference graph of a tree: each name of each definition classified against what
//! an index made by `FakeIndex` says, over small Python sources.

mod common;

use std::ops::Range;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{DefId, Graph, Place, Positions, Use, What, graph};

use common::{parse_read, positions_of, python, rules, tree_files};

/// The graph of the files of `tree` whose paths are in `read`, in that order, with what
/// `fake` says about the whole of `tree`.
fn graph_of(tree: &[(&str, &str)], fake: &FakeIndex, read: &[&str]) -> Graph {
    graph_with(tree, &positions_of(&fake.index(), tree), read)
}

/// The graph of the files of `tree` whose paths are in `read`, by `positions`.
fn graph_with(tree: &[(&str, &str)], positions: &Positions, read: &[&str]) -> Graph {
    let parsed = parse_read(tree, read);
    graph(&tree_files(&parsed), positions, rules()).expect("unlimited")
}

/// The graph of all of `tree`.
fn graph_all(tree: &[(&str, &str)], fake: &FakeIndex) -> Graph {
    let read: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    graph_of(tree, fake, &read)
}

fn id(g: &Graph, address: &str) -> DefId {
    g.id(address)
        .unwrap_or_else(|| panic!("no definition {address}"))
}

fn addresses(g: &Graph, ids: &[DefId]) -> Vec<String> {
    ids.iter()
        .map(|&d| g.defs[d as usize].address.clone())
        .collect()
}

fn uses(g: &Graph, from: &str) -> Vec<String> {
    addresses(g, &g.uses[id(g, from) as usize])
}

fn used_by(g: &Graph, to: &str) -> Vec<String> {
    addresses(g, &g.used_by[id(g, to) as usize])
}

/// The use of the `n`th (1-based) written name of `from` whose text is `text`.
fn use_at(g: &Graph, tree: &[(&str, &str)], from: &str, text: &str, n: usize) -> Use {
    let path = sorcerer_leyline_lang::parse_address(from).0;
    let (_, source) = tree.iter().find(|(p, _)| *p == path).expect("a file");
    g.names[id(g, from) as usize]
        .written
        .iter()
        .filter(|(range, _)| &source[range.clone()] == text)
        .nth(n - 1)
        .unwrap_or_else(|| panic!("no name {text} #{n} in {from}"))
        .1
        .clone()
}

/// The targets of a `Use::Defs`, by address.
fn targets(g: &Graph, u: &Use) -> Vec<String> {
    match u {
        Use::Defs(ids) => addresses(g, ids),
        other => panic!("not a reference to definitions: {other:?}"),
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_call_is_an_edge_both_ways() {
    let tree = [("a.py", "def f():\n    pass\n\ndef g():\n    f()\n")];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "f", 2), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(uses(&g, "a.py:g"), strings(&["a.py:f"]));
    assert_eq!(used_by(&g, "a.py:f"), strings(&["a.py:g"]));
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:g", "f", 1)),
        strings(&["a.py:f"])
    );
    assert!(uses(&g, "a.py:f").is_empty());
    assert!(uses(&g, "a.py").is_empty());
}

#[test]
fn the_referrer_is_the_innermost_definition() {
    let tree = [(
        "a.py",
        "def dec(x):\n    return x\n\nclass B:\n    pass\n\n@dec\ndef f():\n    pass\n\n\
         class C(B):\n    y = B\n\n    def m(self):\n        return B\n\nprint(B)\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("a.py", "dec", 2), "a.py:dec")
        .refer(At("a.py", "B", 2), "a.py:B")
        .refer(At("a.py", "B", 3), "a.py:B")
        .refer(At("a.py", "B", 4), "a.py:B")
        .refer(At("a.py", "B", 5), "a.py:B");
    let g = graph_all(&tree, &fake);
    assert_eq!(used_by(&g, "a.py:dec"), strings(&["a.py:f"]));
    assert_eq!(
        used_by(&g, "a.py:B"),
        strings(&["a.py", "a.py:C", "a.py:C.m"])
    );
    assert_eq!(uses(&g, "a.py:C"), strings(&["a.py:B"]));
    assert_eq!(uses(&g, "a.py"), strings(&["a.py:B"]));
    // The base class and the class-level statement are the class's; the method's
    // `return B` is the method's alone.
    let (_, source) = tree[0];
    let of = |address: &str| -> Vec<&str> {
        g.names[id(&g, address) as usize]
            .written
            .iter()
            .map(|(range, _)| &source[range.clone()])
            .collect()
    };
    assert_eq!(of("a.py:C"), ["B", "y", "B"]);
    assert_eq!(of("a.py:C.m"), ["self", "B"]);
}

#[test]
fn an_import_is_not_a_use() {
    let tree = [
        ("a.py", "def f():\n    pass\n"),
        ("b.py", "from a import f\n\ndef g():\n    f()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "a", 1), "a.py")
        .refer(At("b.py", "f", 1), "a.py:f")
        .refer(At("b.py", "f", 2), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert!(uses(&g, "b.py").is_empty());
    assert_eq!(use_at(&g, &tree, "b.py", "f", 1), Use::Binds);
    assert_eq!(use_at(&g, &tree, "b.py", "a", 1), Use::Binds);
    assert_eq!(uses(&g, "b.py:g"), strings(&["a.py:f"]));
    assert_eq!(used_by(&g, "a.py:f"), strings(&["b.py:g"]));
    assert!(used_by(&g, "a.py").is_empty());
}

#[test]
fn a_class_implies_init_and_new() {
    let tree = [(
        "a.py",
        "class C:\n    def __new__(cls):\n        pass\n\n    def __init__(self):\n        pass\n\n\
         \x20   def run(self):\n        pass\n\nclass D:\n    def run(self):\n        pass\n\n\
         def g():\n    C()\n    D()\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("a.py", "C", 2), "a.py:C")
        .refer(At("a.py", "D", 2), "a.py:D");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:g", "C", 1)),
        strings(&["a.py:C", "a.py:C.__init__", "a.py:C.__new__"])
    );
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:g", "D", 1)),
        strings(&["a.py:D"])
    );
    assert_eq!(
        uses(&g, "a.py:g"),
        strings(&["a.py:C", "a.py:C.__new__", "a.py:C.__init__", "a.py:D"])
    );
}

#[test]
fn a_module_is_a_container() {
    let tree = [
        ("a.py", "def f():\n    pass\n"),
        ("b.py", "import a\n\ndef g():\n    a.f()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "a", 1), "a.py")
        .refer(At("b.py", "a", 2), "a.py")
        .refer(At("b.py", "f", 1), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "b.py:g", "a", 1)),
        strings(&["a.py"])
    );
    assert_eq!(uses(&g, "b.py:g"), strings(&["a.py", "a.py:f"]));
    assert!(uses(&g, "b.py").is_empty());
}

#[test]
fn a_module_implies_its_direct_members_only() {
    let tree = [
        (
            "a.py",
            "def __init__():\n    pass\n\nclass K:\n    def __init__(self):\n        pass\n",
        ),
        ("b.py", "import a\n\ndef g():\n    a\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "a", 2), "a.py");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "b.py:g", "a", 1)),
        strings(&["a.py", "a.py:__init__"])
    );
}

#[test]
fn a_name_assigned_twice_is_two_targets() {
    let tree = [("a.py", "x = 1\nx = 2\n\ndef g():\n    return x\n")];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "x", 3), "a.py:x");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:g", "x", 1)),
        strings(&["a.py:x", "a.py:x#2"])
    );
    assert_eq!(uses(&g, "a.py:g"), strings(&["a.py:x", "a.py:x#2"]));
}

#[test]
fn an_overload_group_is_all_its_members() {
    let tree = [(
        "a.py",
        "from typing import overload\n\n@overload\ndef f(a: int): ...\n@overload\n\
         def f(a: str): ...\ndef f(a):\n    pass\n\ndef g():\n    f(1)\n",
    )];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "f", 4), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:g", "f", 1)),
        strings(&["a.py:f", "a.py:f#2", "a.py:f#3"])
    );
}

#[test]
fn not_a_definition_is_text() {
    let tree = [(
        "a.py",
        "def f(p):\n    return p\n\nclass C:\n    def __init__(self):\n        self.x = 1\n\n\
         \x20   def run(self):\n        return self.x\n\n\
         def g():\n    def inner():\n        pass\n    inner()\n    f(p=1)\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("a.py", "f", 2), "a.py:f")
        .other(At("a.py", "p", 3), At("a.py", "p", 1))
        .other(At("a.py", "x", 2), At("a.py", "x", 1))
        .other(At("a.py", "inner", 2), At("a.py", "inner", 1));
    let g = graph_all(&tree, &fake);
    assert_eq!(use_at(&g, &tree, "a.py:g", "p", 1), Use::Text);
    assert_eq!(use_at(&g, &tree, "a.py:C.run", "x", 1), Use::Text);
    assert_eq!(use_at(&g, &tree, "a.py:g", "inner", 2), Use::Text);
    assert_eq!(uses(&g, "a.py:g"), strings(&["a.py:f"]));
    assert!(uses(&g, "a.py:C.run").is_empty());
    assert!(uses(&g, "a.py:C.__init__").is_empty());
}

#[test]
fn nothing_at_the_leaf_is_unresolved() {
    let tree = [("a.py", "def g(a):\n    return a + h\n")];
    let fake = FakeIndex::new(python(), &tree)
        .local(At("a.py", "a", 1), 7)
        .local(At("a.py", "a", 2), 7);
    let g = graph_all(&tree, &fake);
    let names = &g.names[id(&g, "a.py:g") as usize];
    assert_eq!((names.names, names.unresolved), (3, 1));
    assert_eq!(use_at(&g, &tree, "a.py:g", "h", 1), Use::Unresolved);
    assert_eq!(g.totals(), (3, 1));
}

/// A name inside an import is never unresolved, so it is not counted (design 8.9): the
/// module below has `os`, `a`, `f` and `g` in imports, and `g` and `x` outside them.
#[test]
fn names_inside_imports_are_not_counted() {
    let tree = [
        ("a.py", "def f():\n    return 1\n"),
        ("b.py", "import os\nfrom a import f as g\n\ny = g(x)\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "g", 2), "a.py:f");
    let g = graph_all(&tree, &fake);
    // The module's names are those of its imports: none is counted.
    let module = &g.names[id(&g, "b.py") as usize];
    assert!(module.written.iter().any(|(_, u)| *u == Use::Binds));
    assert_eq!((module.names, module.unresolved), (0, 0));
    // `y` is a definition of its own: `g` and `x`, of which `x` is unresolved.
    let y = &g.names[id(&g, "b.py:y") as usize];
    assert_eq!((y.names, y.unresolved), (2, 1));
    assert_eq!(g.totals(), (2, 1));
}

#[test]
fn locals_are_numbered_by_first_occurrence_and_outside_is_kept() {
    let tree = [("a.py", "def g(a, b):\n    return b + a + b + len(a)\n")];
    let fake = FakeIndex::new(python(), &tree)
        .local(At("a.py", "a", 1), 9)
        .local(At("a.py", "b", 1), 4)
        .local(At("a.py", "b", 2), 4)
        .local(At("a.py", "a", 2), 9)
        .outside(At("a.py", "len", 1), "builtins/len().");
    let g = graph_all(&tree, &fake);
    let written: Vec<Use> = g.names[id(&g, "a.py:g") as usize]
        .written
        .iter()
        .map(|(_, u)| u.clone())
        .collect();
    let outside = Use::Outside("elsewhere builtins/len().".to_string());
    assert_eq!(
        written,
        vec![
            Use::Local(1),
            Use::Local(2),
            Use::Local(2),
            Use::Local(1),
            Use::Unresolved,
            outside,
            Use::Unresolved,
        ]
    );
    assert_eq!(
        g.outside[id(&g, "a.py:g") as usize],
        strings(&["elsewhere builtins/len()."])
    );
}

#[test]
fn a_hidden_leaf_keeps_its_edge() {
    let tree = [(
        "a.py",
        "def g():\n    pass\n\ndef f():\n    return f'{g()=}'\n",
    )];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "g", 2), "a.py:g");
    let g = graph_all(&tree, &fake);
    let names = &g.names[id(&g, "a.py:f") as usize];
    assert!(names.written.is_empty());
    assert_eq!(names.hidden.len(), 1);
    assert_eq!(targets(&g, &names.hidden[0]), strings(&["a.py:g"]));
    assert_eq!(uses(&g, "a.py:f"), strings(&["a.py:g"]));
    assert_eq!(used_by(&g, "a.py:g"), strings(&["a.py:f"]));
}

#[test]
fn a_reference_into_a_file_not_read_is_text() {
    let tree = [
        ("a.py", "def f():\n    pass\n\ndef h():\n    f()\n"),
        ("b.py", "from a import f\n\ndef g():\n    f()\n"),
    ];
    // In the file not read, a name on a leaf and one on no leaf: neither is counted.
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "f", 2), "a.py:f")
        .refer(At("a.py", "f", 1), "a.py:f")
        .refer(At("a.py", "f", 2), "a.py:f");
    let g = graph_of(&tree, &fake, &["b.py"]);
    assert_eq!(g.id("a.py:f"), None);
    assert_eq!(g.off_leaf, 0);
    assert_eq!(use_at(&g, &tree, "b.py:g", "f", 1), Use::Text);
    assert!(uses(&g, "b.py:g").is_empty());
}

#[test]
fn an_occurrence_on_no_leaf_is_counted() {
    let tree = [("a.py", "def f():\n    pass\n\ndef g():\n    f()\n")];
    // A reference on the own name of `f`, which is no name of any definition.
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("a.py", "f", 1), "a.py:f")
        .refer(At("a.py", "f", 2), "a.py:f");
    assert_eq!(positions_of(&fake.index(), &tree).off_leaf, 0);
    let g = graph_all(&tree, &fake);
    assert_eq!(g.off_leaf, 1);
    assert_eq!(uses(&g, "a.py:g"), strings(&["a.py:f"]));
    assert!(uses(&g, "a.py:f").is_empty());
}

/// The bytes of the `n`th (1-based) place `text` occurs in `source`, whatever its nodes.
fn nth(source: &str, text: &str, n: usize) -> Range<usize> {
    let (start, _) = source
        .match_indices(text)
        .nth(n - 1)
        .unwrap_or_else(|| panic!("no occurrence {n} of {text:?}"));
    start..start + text.len()
}

#[test]
fn every_hidden_name_has_its_range() {
    let tree = [(
        "a.py",
        "def dec(x):\n    return x\n\ndef g():\n    pass\n\n\
         @dec\ndef f():\n    return f'{g()=}'\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("a.py", "dec", 2), "a.py:dec")
        .refer(At("a.py", "g", 2), "a.py:g");
    let g = graph_all(&tree, &fake);
    let (_, source) = tree[0];
    for names in &g.names {
        assert_eq!(names.hidden_at.len(), names.hidden.len());
        for range in &names.hidden_at {
            let text = &source[range.clone()];
            assert!(!text.is_empty());
            assert!(text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
        }
    }
    // The `g` inside the f-string is a name of `f` the walk does not write.
    let f = &g.names[id(&g, "a.py:f") as usize];
    assert_eq!(f.hidden_at, vec![nth(source, "g", 2)]);
    assert_eq!(targets(&g, &f.hidden[0]), strings(&["a.py:g"]));
}

#[test]
fn a_name_turned_away_is_recorded() {
    let tree = [
        ("a.py", "class Request:\n    pass\n"),
        ("b.py", "import a\n\ndef g():\n    return a.Response(zed)\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "a", 2), "a.py")
        .refer(At("b.py", "Response", 1), "a.py:Request");
    let g = graph_all(&tree, &fake);
    let (_, source) = tree[1];
    let names = &g.names[id(&g, "b.py:g") as usize];
    assert_eq!(use_at(&g, &tree, "b.py:g", "zed", 1), Use::Unresolved);
    assert_eq!((names.unresolved, names.distrusted), (2, 1));
    // `zed`, of which the index says nothing, is unresolved but not turned away; the
    // definition turned away is recorded with the name.
    let request = id(&g, "a.py:Request");
    assert_eq!(
        names.turned_away,
        vec![(nth(source, "Response", 1), vec![request])]
    );
    assert_eq!(g.distrusted, 1);
}

#[test]
fn a_module_s_symbol_is_recorded_whatever_it_became() {
    let tree = [
        ("mod.py", "def f():\n    pass\n"),
        (
            "b.py",
            "import mod\nimport os\n\ndef g():\n    return mod.f() + os.sep\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "mod", 2), "mod.py")
        .outside_module(At("b.py", "os", 2), "os");
    let g = graph_all(&tree, &fake);
    let (_, source) = tree[1];
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "b.py:g", "mod", 1)),
        strings(&["mod.py"])
    );
    assert!(matches!(
        use_at(&g, &tree, "b.py:g", "os", 1),
        Use::Outside(_)
    ));
    let names = &g.names[id(&g, "b.py:g") as usize];
    assert_eq!(
        names.module_symbols,
        vec![nth(source, "mod", 2), nth(source, "os", 2)]
    );
}

#[test]
fn an_occurrence_on_no_name_is_listed() {
    let tree = [
        ("a.py", "def f():\n    pass\n\ndef g():\n    f()\n"),
        ("b.py", "def h():\n    pass\n"),
    ];
    // A reference on the own name of `f`, which is no name of any definition.
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("a.py", "f", 1), "a.py:f")
        .refer(At("a.py", "f", 2), "a.py:f");
    let g = graph_of(&tree, &fake, &["b.py", "a.py"]);
    let (_, source) = tree[0];
    let start = source.find("f()").expect("in the source");
    // `a.py` is the second of the files given.
    assert_eq!(g.on_no_name, vec![(1, start..start + 1)]);
    assert_eq!(g.off_leaf, 1);
}

#[test]
fn a_definition_that_refers_to_itself_uses_itself() {
    let tree = [("a.py", "def f(n):\n    return f(n)\n")];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "f", 2), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(uses(&g, "a.py:f"), strings(&["a.py:f"]));
    assert_eq!(used_by(&g, "a.py:f"), strings(&["a.py:f"]));
}

/// What the graph gives by the index of a file, by path instead: each definition, and
/// each occurrence on no name.
type ByPath = (Vec<(String, u32, String)>, Vec<(String, Range<usize>)>);

/// The graph with each definition's file, and the file of each occurrence on no name,
/// given by path, so that graphs of the same files in different orders compare equal.
fn by_path(g: &Graph, read: &[&str]) -> (ByPath, Graph) {
    let defs = g
        .defs
        .iter()
        .map(|d| {
            (
                read[d.file as usize].to_string(),
                d.index,
                d.address.clone(),
            )
        })
        .collect();
    let on_no_name = g
        .on_no_name
        .iter()
        .map(|(f, range)| (read[*f as usize].to_string(), range.clone()))
        .collect();
    let mut rest = g.clone();
    for d in &mut rest.defs {
        d.file = 0;
    }
    for (f, _) in &mut rest.on_no_name {
        *f = 0;
    }
    ((defs, on_no_name), rest)
}

#[test]
fn the_graph_is_the_same_in_any_file_order() {
    let tree = [
        (
            "a.py",
            "def f():\n    pass\n\nclass C:\n    def __init__(self):\n        pass\n",
        ),
        ("b.py", "from a import f, C\n\ndef g():\n    f()\n    C()\n"),
        ("c/d.py", "import b\n\nx = b.g()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "f", 2), "a.py:f")
        .refer(At("b.py", "C", 2), "a.py:C")
        .refer(At("c/d.py", "b", 2), "b.py")
        .refer(At("c/d.py", "g", 1), "b.py:g");
    let forward = ["a.py", "b.py", "c/d.py"];
    let backward = ["c/d.py", "b.py", "a.py"];
    let g1 = graph_of(&tree, &fake, &forward);
    let g2 = graph_of(&tree, &fake, &backward);
    assert_eq!(by_path(&g1, &forward), by_path(&g2, &backward));
    assert_eq!(g1.totals(), g2.totals());
    assert_eq!(uses(&g1, "c/d.py:x"), strings(&["b.py", "b.py:g"]));
    assert_eq!(
        uses(&g2, "b.py:g"),
        strings(&["a.py:f", "a.py:C", "a.py:C.__init__"])
    );
}

#[test]
fn a_redefined_implied_member_is_implied() {
    let tree = [(
        "a.py",
        "class C:\n    def __init__(self):\n        pass\n\n    def __init__(self, a):\n\
         \x20       pass\n\ndef g():\n    C()\n",
    )];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "C", 2), "a.py:C");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:g", "C", 1)),
        strings(&["a.py:C", "a.py:C.__init__", "a.py:C.__init__#2"])
    );
    assert_eq!(used_by(&g, "a.py:C.__init__#2"), strings(&["a.py:g"]));
}

#[test]
fn an_implied_member_among_the_targets_is_listed_once() {
    let tree = [(
        "a.py",
        "class C:\n    def __init__(self):\n        pass\n\ndef g():\n    C()\n",
    )];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "C", 2), "a.py:C");
    let mut positions = positions_of(&fake.index(), &tree);
    // The index defines the symbol at both own names, of the class and of its member.
    let (_, source) = tree[0];
    let own = |text: &str| {
        let start = source.find(text).expect("in the source") + text.len() - 8;
        start..start + 8
    };
    let places = vec![
        Place {
            path: "a.py".to_string(),
            range: 6..7,
        },
        Place {
            path: "a.py".to_string(),
            range: own("def __init__"),
        },
    ];
    for name in &mut positions.files[0].names {
        name.what = What::Defined(places.clone());
    }
    let g = graph_with(&tree, &positions, &["a.py"]);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:g", "C", 1)),
        strings(&["a.py:C", "a.py:C.__init__"])
    );
}

#[test]
fn a_local_in_an_import_takes_no_number() {
    let tree = [("a.py", "def g():\n    import os\n    return os.sep + b\n")];
    let fake = FakeIndex::new(python(), &tree)
        .local(At("a.py", "os", 1), 5)
        .local(At("a.py", "os", 2), 5)
        .local(At("a.py", "b", 1), 3);
    let g = graph_all(&tree, &fake);
    let written: Vec<Use> = g.names[id(&g, "a.py:g") as usize]
        .written
        .iter()
        .map(|(_, u)| u.clone())
        .collect();
    assert_eq!(
        written,
        vec![Use::Binds, Use::Local(1), Use::Unresolved, Use::Local(2)]
    );
}

/// Two classes, and a module that refers to one of them through the name of the module.
const REQUEST_RESPONSE: &str = "class Request:\n    pass\n\nclass Response:\n    pass\n";

#[test]
fn a_reference_by_another_name_is_not_trusted() {
    // `a` defines no `Response`, so looking the name up in the module finds nothing:
    // the index's answer is the only one, and it is turned away.
    let tree = [
        ("a.py", "class Request:\n    pass\n"),
        ("b.py", "import a\n\ndef g():\n    return a.Response()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "a", 2), "a.py")
        .refer(At("b.py", "Response", 1), "a.py:Request");
    let g = graph_all(&tree, &fake);
    assert_eq!(use_at(&g, &tree, "b.py:g", "Response", 1), Use::Unresolved);
    assert_eq!(uses(&g, "b.py:g"), strings(&["a.py"]));
    assert!(used_by(&g, "a.py:Request").is_empty());
    let names = &g.names[id(&g, "b.py:g") as usize];
    assert_eq!((names.names, names.unresolved, names.distrusted), (2, 1, 1));
    assert_eq!(g.distrusted, 1);
    // The module's `a` of `import a` is inside an import: not counted.
    assert_eq!(g.totals(), (2, 1));
}

#[test]
fn the_same_name_is_trusted() {
    let tree = [
        ("a.py", REQUEST_RESPONSE),
        ("b.py", "import a\n\ndef g():\n    return a.Response()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "a", 2), "a.py")
        .refer(At("b.py", "Response", 1), "a.py:Response");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "b.py:g", "Response", 1)),
        strings(&["a.py:Response"])
    );
    assert_eq!(g.distrusted, 0);
    assert_eq!(g.names[id(&g, "b.py:g") as usize].distrusted, 0);
}

#[test]
fn an_ordinal_does_not_make_another_name() {
    let tree = [(
        "a.py",
        "def f():\n    return 1\n\ndef f():\n    return 2\n\ndef g():\n    return f()\n",
    )];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "f", 3), "a.py:f#2");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:g", "f", 1)),
        strings(&["a.py:f", "a.py:f#2"])
    );
    assert_eq!(g.distrusted, 0);
}

#[test]
fn an_alias_is_trusted() {
    let tree = [
        ("a.py", "def f():\n    pass\n"),
        ("b.py", "from a import f as g\n\ndef h():\n    g()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "g", 2), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "b.py:h", "g", 1)),
        strings(&["a.py:f"])
    );
    assert_eq!(g.distrusted, 0);
}

#[test]
fn a_bare_import_of_another_name_is_not_an_alias() {
    let tree = [
        ("a.py", REQUEST_RESPONSE),
        (
            "b.py",
            "from a import Response\n\ndef g():\n    return Response()\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "Response", 2), "a.py:Request");
    let g = graph_all(&tree, &fake);
    assert_eq!(use_at(&g, &tree, "b.py:g", "Response", 1), Use::Unresolved);
    assert!(uses(&g, "b.py:g").is_empty());
    assert_eq!(g.distrusted, 1);
}

#[test]
fn a_module_is_trusted_under_any_name() {
    let tree = [
        ("a.py", "def f():\n    pass\n"),
        ("b.py", "import a as b\n\ndef g():\n    b.f()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "b", 2), "a.py")
        .refer(At("b.py", "f", 1), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "b.py:g", "b", 1)),
        strings(&["a.py"])
    );
    assert_eq!(uses(&g, "b.py:g"), strings(&["a.py", "a.py:f"]));
    assert_eq!(g.distrusted, 0);
}

#[test]
fn of_two_targets_the_one_with_the_name_is_kept() {
    let source = "class Request:\n    pass\n\nclass Response:\n    pass\n\ndef g():\n    return Response()\n";
    let tree = [("a.py", source)];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "Response", 2), "a.py:Response");
    let mut positions = positions_of(&fake.index(), &tree);
    // The index defines the symbol at the own names of both classes.
    let own = |name: &str| {
        let start = source
            .find(&format!("class {name}"))
            .expect("in the source")
            + 6;
        Place {
            path: "a.py".to_string(),
            range: start..start + name.len(),
        }
    };
    let places = vec![own("Request"), own("Response")];
    for name in &mut positions.files[0].names {
        name.what = What::Defined(places.clone());
    }
    let g = graph_with(&tree, &positions, &["a.py"]);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:g", "Response", 1)),
        strings(&["a.py:Response"])
    );
    assert_eq!(g.distrusted, 0);
}

#[test]
fn a_member_is_compared_by_its_own_name() {
    let tree = [(
        "a.py",
        "class C:\n    def run(self):\n        pass\n\n    def stop(self):\n        pass\n\n\
         \x20   def go(self):\n        self.run()\n",
    )];
    let to = |address: &str| {
        let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "run", 2), address);
        graph_all(&tree, &fake)
    };
    let g = to("a.py:C.run");
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "a.py:C.go", "run", 1)),
        strings(&["a.py:C.run"])
    );
    let g = to("a.py:C.stop");
    assert_eq!(use_at(&g, &tree, "a.py:C.go", "run", 1), Use::Unresolved);
    assert!(uses(&g, "a.py:C.go").is_empty());
    assert_eq!(g.distrusted, 1);
}

#[test]
fn a_turned_away_container_brings_no_member() {
    let tree = [(
        "a.py",
        "class C:\n    def __init__(self):\n        pass\n\nclass D:\n    pass\n\n\
         def g():\n    return D()\n",
    )];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "D", 2), "a.py:C");
    let g = graph_all(&tree, &fake);
    assert_eq!(use_at(&g, &tree, "a.py:g", "D", 1), Use::Unresolved);
    assert!(uses(&g, "a.py:g").is_empty());
}

#[test]
fn two_names_imported_side_by_side_are_not_an_alias() {
    let tree = [
        ("a.py", REQUEST_RESPONSE),
        (
            "b.py",
            "from a import Request, Response\n\ndef g():\n    return Response()\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "Response", 2), "a.py:Request");
    let g = graph_all(&tree, &fake);
    assert_eq!(use_at(&g, &tree, "b.py:g", "Response", 1), Use::Unresolved);
    assert!(uses(&g, "b.py:g").is_empty());
    assert_eq!(g.distrusted, 1);
}

#[test]
fn an_alias_in_another_statement_does_not_help() {
    let tree = [
        ("a.py", "def f():\n    pass\n\ndef k():\n    pass\n"),
        (
            "b.py",
            "from a import f as g\nfrom a import k\n\ndef h():\n    k()\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "k", 2), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(use_at(&g, &tree, "b.py:h", "k", 1), Use::Unresolved);
    assert!(uses(&g, "b.py:h").is_empty());
    assert_eq!(g.distrusted, 1);
}

#[test]
fn a_local_alias_is_trusted() {
    let tree = [
        ("a.py", "def f():\n    pass\n"),
        ("b.py", "def h():\n    from a import f as g\n    g()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "g", 2), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        // The first `g` of `h` is the one its import binds.
        targets(&g, &use_at(&g, &tree, "b.py:h", "g", 2)),
        strings(&["a.py:f"])
    );
    assert_eq!(uses(&g, "b.py:h"), strings(&["a.py:f"]));
    assert_eq!(g.distrusted, 0);
}

#[test]
fn an_alias_is_trusted_both_ways() {
    // `f` said to be the definition named `g`: the pair is the same, whichever side the
    // leaf is.
    let tree = [
        ("a.py", "def g():\n    pass\n"),
        ("b.py", "from a import f as g\n\ndef h():\n    f()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "f", 2), "a.py:g");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "b.py:h", "f", 1)),
        strings(&["a.py:g"])
    );
    assert_eq!(g.distrusted, 0);
}

/// The probe package of the star re-exports design (section 2): `pkg` star-imports
/// `_a`, `_b` and the sub-package `sub` (which star-imports `deep`), and imports
/// `explicit` from `_c` by name. Each star-imported module is named in its statement.
const PROBE: [(&str, &str); 7] = [
    (
        "pkg/__init__.py",
        "from ._a import *\nfrom ._b import *\nfrom .sub import *\nfrom ._c import explicit\n",
    ),
    (
        "pkg/_a.py",
        "def alpha():\n    return 1\n\n\ndef beta():\n    return 2\n\n\n\
         class Gamma:\n    def run(self):\n        return 3\n",
    ),
    (
        "pkg/_b.py",
        "def delta():\n    return 4\n\n\ndef epsilon():\n    return 5\n",
    ),
    ("pkg/_c.py", "def explicit():\n    return 6\n"),
    ("pkg/sub/__init__.py", "from .deep import *\n"),
    (
        "pkg/sub/deep.py",
        "def zeta():\n    return 7\n\n\ndef eta():\n    return 8\n",
    ),
    (
        "pkg/_d.py",
        "from ._a import *\nfrom ._c import explicit as shown\n\n\n\
         def own():\n    return beta() + shown()\n",
    ),
];

/// The probe package and `user`, with what the index says inside the package.
fn probe<'a>(user: &[(&'a str, &'a str)]) -> (Vec<(&'a str, &'a str)>, FakeIndex) {
    let mut tree: Vec<(&str, &str)> = PROBE.to_vec();
    tree.extend_from_slice(user);
    let fake = FakeIndex::new(python(), &tree)
        .refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
        .refer_text("pkg/__init__.py", "._b", 1, "pkg/_b.py")
        .refer_text("pkg/__init__.py", ".sub", 1, "pkg/sub/__init__.py")
        .refer_text("pkg/__init__.py", "._c", 1, "pkg/_c.py")
        .refer(At("pkg/__init__.py", "explicit", 1), "pkg/_c.py:explicit")
        .refer_text("pkg/sub/__init__.py", ".deep", 1, "pkg/sub/deep.py")
        .refer_text("pkg/_d.py", "._a", 1, "pkg/_a.py")
        .refer_text("pkg/_d.py", "._c", 1, "pkg/_c.py")
        .refer_text("pkg/_d.py", "explicit as shown", 1, "pkg/_c.py:explicit");
    (tree, fake)
}

/// The rows of the design's section 2, each as the index gives it.
mod the_probe_rows {
    use super::*;

    /// A user file writing `pkg.<name>` for each name, in `t`, the index saying the
    /// `n`th name is `said[n]`.
    fn attributes(written: &[(&str, &str)]) -> (String, Graph) {
        let body: Vec<String> = written.iter().map(|(n, _)| format!("pkg.{n}()")).collect();
        let user = format!("import pkg\n\n\ndef t():\n    {}\n", body.join("\n    "));
        let (tree, mut fake) = probe(&[("u.py", &user)]);
        for (k, &(name, said)) in written.iter().enumerate() {
            fake = fake.refer(At("u.py", "pkg", k + 2), "pkg/__init__.py");
            fake = fake.refer(At("u.py", name, 1), said);
        }
        let g = graph_all(&tree, &fake);
        (user, g)
    }

    #[test]
    fn the_first_definition_of_its_module_is_itself() {
        let (user, g) = attributes(&[
            ("alpha", "pkg/_a.py:alpha"),
            ("delta", "pkg/_b.py:delta"),
            ("zeta", "pkg/sub/deep.py:zeta"),
        ]);
        let tree = [("u.py", user.as_str())];
        for (name, to) in [
            ("alpha", "pkg/_a.py:alpha"),
            ("delta", "pkg/_b.py:delta"),
            ("zeta", "pkg/sub/deep.py:zeta"),
        ] {
            assert_eq!(
                targets(&g, &use_at(&g, &tree, "u.py:t", name, 1)),
                strings(&[to])
            );
        }
        // The `pkg` in front of each is the module.
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "pkg", 1)),
            strings(&["pkg/__init__.py"])
        );
        assert_eq!(g.names[id(&g, "u.py:t") as usize].recovered, 0);
        assert_eq!(g.recovered, 0);
    }

    #[test]
    fn another_name_of_the_first_module_is_its_own() {
        let (user, g) = attributes(&[("beta", "pkg/_a.py:alpha"), ("Gamma", "pkg/_a.py:alpha")]);
        let tree = [("u.py", user.as_str())];
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
            strings(&["pkg/_a.py:beta"])
        );
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "Gamma", 1)),
            strings(&["pkg/_a.py:Gamma"])
        );
        let names = &g.names[id(&g, "u.py:t") as usize];
        assert_eq!(
            (
                names.recovered,
                names.recovered_bare,
                names.unresolved,
                names.distrusted
            ),
            (2, 0, 0, 0)
        );
        assert_eq!((g.recovered, g.distrusted), (2, 0));
    }

    #[test]
    fn another_name_of_the_second_module_is_its_own() {
        let (user, g) = attributes(&[("epsilon", "pkg/_b.py:delta")]);
        let tree = [("u.py", user.as_str())];
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "epsilon", 1)),
            strings(&["pkg/_b.py:epsilon"])
        );
        assert_eq!((g.recovered, g.distrusted), (1, 0));
    }

    #[test]
    fn a_name_through_the_sub_package_is_its_own() {
        let (user, g) = attributes(&[("eta", "pkg/sub/deep.py:zeta")]);
        let tree = [("u.py", user.as_str())];
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "eta", 1)),
            strings(&["pkg/sub/deep.py:eta"])
        );
        assert_eq!((g.recovered, g.distrusted), (1, 0));
    }

    #[test]
    fn a_name_imported_by_name_is_itself() {
        let (user, g) = attributes(&[("explicit", "pkg/_c.py:explicit")]);
        let tree = [("u.py", user.as_str())];
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "explicit", 1)),
            strings(&["pkg/_c.py:explicit"])
        );
        assert_eq!(g.recovered, 0);
    }

    #[test]
    fn names_imported_from_the_package_by_name_are_themselves() {
        let user = "from pkg import beta, Gamma, epsilon, eta\n\n\n\
                    def t():\n    beta()\n    Gamma()\n    epsilon()\n    eta()\n";
        let (tree, mut fake) = probe(&[("u.py", user)]);
        fake = fake.refer(At("u.py", "pkg", 1), "pkg/__init__.py");
        for (name, to) in [
            ("beta", "pkg/_a.py:beta"),
            ("Gamma", "pkg/_a.py:Gamma"),
            ("epsilon", "pkg/_b.py:epsilon"),
            ("eta", "pkg/sub/deep.py:eta"),
        ] {
            fake = fake
                .refer(At("u.py", name, 1), to)
                .refer(At("u.py", name, 2), to);
        }
        let g = graph_all(&tree, &fake);
        assert_eq!(
            uses(&g, "u.py:t"),
            strings(&[
                "pkg/_a.py:beta",
                "pkg/_a.py:Gamma",
                "pkg/_b.py:epsilon",
                "pkg/sub/deep.py:eta"
            ])
        );
        assert_eq!(g.recovered, 0);
    }

    /// A user file whose first lines are `imports`, then `t` calling each of `calls`,
    /// the index saying the `n`th call is the module `said[n]`, and each star-imported
    /// module named in its statement as `modules` says.
    fn bare(imports: &str, modules: &[(&str, &str)], calls: &[(&str, &str)]) -> (String, Graph) {
        let body: Vec<String> = calls.iter().map(|(n, _)| format!("{n}()")).collect();
        let user = format!("{imports}\n\n\ndef t():\n    {}\n", body.join("\n    "));
        let (tree, mut fake) = probe(&[("u.py", &user)]);
        for &(text, module) in modules {
            fake = fake.refer_text("u.py", text, 1, module);
        }
        for &(name, said) in calls {
            fake = fake.refer(At("u.py", name, 1), said);
        }
        let g = graph_all(&tree, &fake);
        (user, g)
    }

    #[test]
    fn a_bare_name_after_a_star_import_of_the_package_is_its_own() {
        let (user, g) = bare(
            "from pkg import *",
            &[("pkg", "pkg/__init__.py")],
            &[("beta", "pkg/__init__.py")],
        );
        let tree = [("u.py", user.as_str())];
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
            strings(&["pkg/_a.py:beta"])
        );
        let names = &g.names[id(&g, "u.py:t") as usize];
        assert_eq!((names.recovered, names.recovered_bare), (1, 1));
        assert_eq!((g.recovered, g.recovered_bare), (1, 1));
        // No edge to the module.
        assert_eq!(uses(&g, "u.py:t"), strings(&["pkg/_a.py:beta"]));
    }

    #[test]
    fn a_bare_name_after_a_star_import_of_a_module_is_its_own() {
        let (user, g) = bare(
            "from pkg._a import *",
            &[("pkg._a", "pkg/_a.py")],
            &[("beta", "pkg/_a.py")],
        );
        let tree = [("u.py", user.as_str())];
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
            strings(&["pkg/_a.py:beta"])
        );
        assert_eq!((g.recovered, g.recovered_bare), (1, 1));
    }

    #[test]
    fn bare_names_after_two_star_imports_are_their_own() {
        let (user, g) = bare(
            "from pkg._a import *\nfrom pkg._b import *",
            &[("pkg._a", "pkg/_a.py"), ("pkg._b", "pkg/_b.py")],
            &[("beta", "pkg/_a.py"), ("epsilon", "pkg/_b.py")],
        );
        let tree = [("u.py", user.as_str())];
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
            strings(&["pkg/_a.py:beta"])
        );
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "epsilon", 1)),
            strings(&["pkg/_b.py:epsilon"])
        );
        assert_eq!((g.recovered, g.recovered_bare), (2, 2));
        assert_eq!(
            uses(&g, "u.py:t"),
            strings(&["pkg/_a.py:beta", "pkg/_b.py:epsilon"])
        );
    }

    #[test]
    fn a_method_through_a_typed_local_is_itself() {
        let user = "import pkg\n\n\ndef t():\n    g = pkg.Gamma()\n    g.run()\n";
        let (tree, fake) = probe(&[("u.py", user)]);
        let fake = fake
            .refer(At("u.py", "pkg", 2), "pkg/__init__.py")
            .refer(At("u.py", "Gamma", 1), "pkg/_a.py:Gamma")
            .local(At("u.py", "g", 1), 1)
            .local(At("u.py", "g", 2), 1)
            .refer(At("u.py", "run", 1), "pkg/_a.py:Gamma.run");
        let g = graph_all(&tree, &fake);
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "u.py:t", "run", 1)),
            strings(&["pkg/_a.py:Gamma.run"])
        );
        assert_eq!(g.recovered, 0);
    }

    #[test]
    fn an_alias_is_itself() {
        let (tree, fake) = probe(&[]);
        let fake = fake
            .refer(At("pkg/_d.py", "shown", 2), "pkg/_c.py:explicit")
            .refer(At("pkg/_d.py", "beta", 1), "pkg/_a.py:beta");
        let g = graph_all(&tree, &fake);
        assert_eq!(
            targets(&g, &use_at(&g, &tree, "pkg/_d.py:own", "shown", 1)),
            strings(&["pkg/_c.py:explicit"])
        );
        assert_eq!(g.recovered, 0);
    }
}

#[test]
fn a_trusted_answer_is_untouched() {
    // The package defines its own `beta` after the star import; the index says the
    // name is `_a`'s `beta`, which the engine trusts: the lookup is not asked.
    let tree = [
        (
            "pkg/__init__.py",
            "from ._a import *\n\n\ndef beta():\n    pass\n",
        ),
        ("pkg/_a.py", "def beta():\n    pass\n"),
        ("u.py", "import pkg\n\n\ndef t():\n    pkg.beta()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
        .refer(At("u.py", "pkg", 2), "pkg/__init__.py")
        .refer(At("u.py", "beta", 1), "pkg/_a.py:beta");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
        strings(&["pkg/_a.py:beta"])
    );
    assert_eq!(g.recovered, 0);
}

#[test]
fn a_module_is_not_rewritten() {
    let tree = [
        ("a.py", "def a():\n    pass\n\n\ndef f():\n    pass\n"),
        (
            "b.py",
            "from a import *\nimport a\n\n\ndef g():\n    a.f()\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("b.py", "a", 1), "a.py")
        .refer(At("b.py", "a", 2), "a.py")
        .refer(At("b.py", "a", 3), "a.py")
        .refer(At("b.py", "f", 1), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "b.py:g", "a", 1)),
        strings(&["a.py"])
    );
    assert_eq!(uses(&g, "b.py:g"), strings(&["a.py", "a.py:f"]));
    assert_eq!(g.recovered, 0);
}

/// A user file that star-imports the probe package, has `extra` at its top, and calls
/// `beta()` in `t`, which the index says is the package's module.
fn bare_beta(extra: &str) -> (String, Graph) {
    let user = format!("from pkg import *\n{extra}\n\ndef t():\n    beta()\n");
    let (tree, fake) = probe(&[("u.py", &user)]);
    let n = user.matches("beta").count();
    let fake = fake
        .refer(At("u.py", "pkg", 1), "pkg/__init__.py")
        .refer(At("u.py", "beta", n), "pkg/__init__.py");
    let g = graph_all(&tree, &fake);
    (user, g)
}

#[test]
fn a_bare_name_bound_by_an_import_is_not_rewritten() {
    // An import in another definition binds the text: no import of the file may.
    let (user, g) = bare_beta("\ndef s():\n    from pkg import beta\n");
    let tree = [("u.py", user.as_str())];
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
        strings(&["pkg/__init__.py"])
    );
    assert_eq!((g.recovered, g.recovered_bare), (0, 0));
    // Without that import, the same name is rewritten.
    let (user, g) = bare_beta("");
    let tree = [("u.py", user.as_str())];
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
        strings(&["pkg/_a.py:beta"])
    );
}

#[test]
fn a_bare_name_the_file_defines_is_not_rewritten() {
    let (user, g) = bare_beta("\ndef beta():\n    pass\n");
    let tree = [("u.py", user.as_str())];
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
        strings(&["pkg/__init__.py"])
    );
    assert_eq!((g.recovered, g.recovered_bare), (0, 0));
}

#[test]
fn a_name_after_a_module_with_nothing_at_it_is_looked_up() {
    let user = "import pkg\n\n\ndef t():\n    pkg.beta()\n";
    let (tree, fake) = probe(&[("u.py", user)]);
    let fake = fake.refer(At("u.py", "pkg", 2), "pkg/__init__.py");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
        strings(&["pkg/_a.py:beta"])
    );
    let names = &g.names[id(&g, "u.py:t") as usize];
    assert_eq!(
        (
            names.names,
            names.unresolved,
            names.distrusted,
            names.recovered
        ),
        (2, 0, 0, 1)
    );
}

#[test]
fn not_directly_after_the_separator() {
    let user = "import pkg\n\n\ndef t():\n    pkg . beta()\n    (pkg.\n        beta())\n";
    let (tree, fake) = probe(&[("u.py", user)]);
    let fake = fake
        .refer(At("u.py", "pkg", 2), "pkg/__init__.py")
        .refer(At("u.py", "pkg", 3), "pkg/__init__.py")
        .refer(At("u.py", "beta", 1), "pkg/_a.py:alpha")
        .refer(At("u.py", "beta", 2), "pkg/_a.py:alpha");
    let g = graph_all(&tree, &fake);
    assert_eq!(use_at(&g, &tree, "u.py:t", "beta", 1), Use::Unresolved);
    assert_eq!(use_at(&g, &tree, "u.py:t", "beta", 2), Use::Unresolved);
    let names = &g.names[id(&g, "u.py:t") as usize];
    assert_eq!((names.recovered, names.distrusted), (0, 2));
}

#[test]
fn a_hidden_name_is_looked_up() {
    let user = "import pkg\n\n\ndef t():\n    return f'{pkg.beta()=}'\n";
    let (tree, fake) = probe(&[("u.py", user)]);
    let fake = fake
        .refer(At("u.py", "pkg", 2), "pkg/__init__.py")
        .refer(At("u.py", "beta", 1), "pkg/_a.py:alpha");
    let g = graph_all(&tree, &fake);
    let names = &g.names[id(&g, "u.py:t") as usize];
    assert!(names.written.is_empty());
    assert_eq!(names.hidden.len(), 2);
    assert_eq!(targets(&g, &names.hidden[1]), strings(&["pkg/_a.py:beta"]));
    assert_eq!((names.recovered, names.distrusted), (1, 0));
}

#[test]
fn recovered_uses_are_those_no_other_name_gives() {
    let user = "import pkg\n\n\ndef t():\n    from pkg import beta\n    pkg.beta()\n    beta()\n    pkg.Gamma()\n";
    let (tree, fake) = probe(&[("u.py", user)]);
    let fake = fake
        .refer(At("u.py", "pkg", 2), "pkg/__init__.py")
        .refer(At("u.py", "pkg", 3), "pkg/__init__.py")
        .refer(At("u.py", "pkg", 4), "pkg/__init__.py")
        .refer(At("u.py", "beta", 2), "pkg/_a.py:alpha")
        .refer(At("u.py", "beta", 3), "pkg/_a.py:beta")
        .refer(At("u.py", "Gamma", 1), "pkg/_a.py:alpha");
    let g = graph_all(&tree, &fake);
    let t = id(&g, "u.py:t") as usize;
    assert_eq!(g.names[t].recovered, 2);
    assert_eq!(
        uses(&g, "u.py:t"),
        strings(&["pkg/__init__.py", "pkg/_a.py:beta", "pkg/_a.py:Gamma"])
    );
    assert_eq!(
        addresses(&g, &g.recovered_uses[t]),
        strings(&["pkg/_a.py:Gamma"])
    );
    assert!(
        g.recovered_uses
            .iter()
            .enumerate()
            .all(|(d, r)| r.iter().all(|x| g.uses[d].contains(x)))
    );
}

#[test]
fn a_recovered_class_brings_its_implied_members_among_the_recovered_uses() {
    // `t` reaches `K` only through a recovered name; `s` also through a trusted one.
    let tree = [
        ("pkg/__init__.py", "from ._a import *\n"),
        (
            "pkg/_a.py",
            "class K:\n    def __init__(self):\n        pass\n",
        ),
        (
            "u.py",
            "import pkg\n\n\ndef t():\n    pkg.K()\n\n\n\
             def s():\n    from pkg._a import K\n    pkg.K()\n    K()\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
        .refer(At("u.py", "pkg", 2), "pkg/__init__.py")
        .refer(At("u.py", "pkg", 4), "pkg/__init__.py")
        .refer(At("u.py", "K", 4), "pkg/_a.py:K");
    let g = graph_all(&tree, &fake);
    let (t, s) = (id(&g, "u.py:t") as usize, id(&g, "u.py:s") as usize);
    assert_eq!((g.names[t].recovered, g.names[s].recovered), (1, 1));
    assert_eq!(
        addresses(&g, &g.recovered_uses[t]),
        strings(&["pkg/_a.py:K", "pkg/_a.py:K.__init__"])
    );
    assert_eq!(
        uses(&g, "u.py:s"),
        strings(&["pkg/__init__.py", "pkg/_a.py:K", "pkg/_a.py:K.__init__"])
    );
    assert!(g.recovered_uses[s].is_empty());
}

#[test]
fn the_graph_is_the_same_in_any_file_order_with_recovered_names() {
    let user = "from pkg import *\nimport pkg\n\n\ndef t():\n    pkg.beta()\n    epsilon()\n";
    let (tree, fake) = probe(&[("u.py", user)]);
    let fake = fake
        .refer(At("u.py", "pkg", 1), "pkg/__init__.py")
        .refer(At("u.py", "pkg", 2), "pkg/__init__.py")
        .refer(At("u.py", "pkg", 3), "pkg/__init__.py")
        .refer(At("u.py", "beta", 1), "pkg/_a.py:alpha")
        .refer(At("u.py", "epsilon", 1), "pkg/__init__.py");
    let forward: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    let mut backward = forward.clone();
    backward.reverse();
    let g1 = graph_of(&tree, &fake, &forward);
    let g2 = graph_of(&tree, &fake, &backward);
    assert_eq!(by_path(&g1, &forward), by_path(&g2, &backward));
    assert_eq!((g1.recovered, g1.recovered_bare), (2, 1));
}

/// A package `p3` that star-imports `_a`, which defines `beta`; and a user file that
/// star-imports `p3`, has `extra` at its top, and calls `beta()` in `t`. The index says
/// every `beta` of the user file is the package's module, the binding sites included.
fn rebound_beta(extra: &str) -> (String, Graph) {
    let user = format!("from p3 import *\n{extra}\n\ndef t():\n    beta()\n");
    let tree = [
        ("p3/__init__.py", "from ._a import *\n"),
        ("p3/_a.py", "def beta():\n    pass\n"),
        ("u.py", user.as_str()),
    ];
    let mut fake = FakeIndex::new(python(), &tree)
        .refer_text("p3/__init__.py", "._a", 1, "p3/_a.py")
        .refer(At("u.py", "p3", 1), "p3/__init__.py");
    for n in 1..=user.matches("beta").count() {
        fake = fake.refer(At("u.py", "beta", n), "p3/__init__.py");
    }
    let g = graph_all(&tree, &fake);
    (user, g)
}

/// The call `beta()` in `t` after `extra` is the module the index gave, not rewritten.
fn assert_beta_not_rewritten(extra: &str) {
    let (user, g) = rebound_beta(extra);
    let tree = [("u.py", user.as_str())];
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
        strings(&["p3/__init__.py"]),
        "after {extra:?}"
    );
    assert_eq!((g.recovered, g.recovered_bare), (0, 0), "after {extra:?}");
    assert_eq!(uses(&g, "u.py:t"), strings(&["p3/__init__.py"]));
}

#[test]
fn a_bare_name_the_file_binds_in_a_for_loop_is_not_rewritten() {
    assert_beta_not_rewritten("for beta in [1, 2]:\n    pass\n");
}

#[test]
fn a_bare_name_the_file_binds_in_a_with_is_not_rewritten() {
    assert_beta_not_rewritten("with open(\"x\") as beta:\n    pass\n");
}

#[test]
fn a_bare_name_the_file_assigns_in_a_tuple_is_not_rewritten() {
    assert_beta_not_rewritten("beta, other = 1, 2\n");
}

#[test]
fn a_bare_name_the_file_assigns_in_an_except_is_not_rewritten() {
    assert_beta_not_rewritten("try:\n    import json\nexcept ImportError:\n    beta = None\n");
}

#[test]
fn a_bare_name_the_file_defines_inside_an_if_is_not_rewritten() {
    assert_beta_not_rewritten("import sys\nif sys.argv:\n\n    def beta():\n        pass\n");
}

#[test]
fn a_bare_name_the_file_uses_at_its_top_level_is_not_rewritten() {
    assert_beta_not_rewritten("beta()\n");
}

#[test]
fn a_bare_name_the_file_does_not_rebind_is_rewritten() {
    // The same files with nothing at the top: the name is rewritten.
    let (user, g) = rebound_beta("");
    let tree = [("u.py", user.as_str())];
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "u.py:t", "beta", 1)),
        strings(&["p3/_a.py:beta"])
    );
    assert_eq!((g.recovered, g.recovered_bare), (1, 1));
}

#[test]
fn a_bare_name_stops_at_the_first_star_import_that_exports_it() {
    // `p4` exports `utils` as its sub-module; the earlier `other4` as a function.
    let tree = [
        ("other4.py", "def utils():\n    pass\n"),
        ("p4/__init__.py", "from . import utils\n"),
        ("p4/utils.py", "def helper():\n    pass\n"),
        (
            "t4.py",
            "from other4 import *\nfrom p4 import *\n\n\ndef t():\n    return utils.helper()\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("t4.py", "other4", 1), "other4.py")
        .refer(At("t4.py", "p4", 1), "p4/__init__.py")
        // The index names a relative import's module without its levels.
        .module(At("p4/__init__.py", "utils", 1), "utils")
        .refer(At("t4.py", "utils", 1), "p4/utils.py")
        .refer(At("t4.py", "helper", 1), "p4/utils.py:helper");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "t4.py:t", "utils", 1)),
        strings(&["p4/utils.py"])
    );
    assert!(!uses(&g, "t4.py:t").contains(&"other4.py:utils".to_string()));
    assert_eq!((g.recovered, g.recovered_bare), (0, 0));
}

#[test]
fn a_name_after_the_separator_behind_a_call_is_not_bare() {
    let tree = [
        ("m.py", "def sub():\n    pass\n"),
        ("sub.py", "def x():\n    pass\n"),
        (
            "u.py",
            "from m import *\n\n\ndef f():\n    pass\n\n\ndef t():\n    return f().sub\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("u.py", "m", 1), "m.py")
        .refer(At("u.py", "f", 2), "u.py:f")
        .refer(At("u.py", "sub", 1), "sub.py");
    let g = graph_all(&tree, &fake);
    assert_eq!(
        targets(&g, &use_at(&g, &tree, "u.py:t", "sub", 1)),
        strings(&["sub.py"])
    );
    assert_eq!((g.recovered, g.recovered_bare), (0, 0));
}

/// A definition of the tree "Kinds" as its graph has it: its address, what it uses and
/// what uses it, by address, and its written names.
type KindsRow = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    Vec<(Range<usize>, Use)>,
);

/// The tree "Kinds" (`tests/kinds.rs`): what the names inside its import statement name
/// moves nothing else of its graph.
#[test]
fn binding_changes_no_use_and_no_meaning() {
    let a = "class Base:\n    def __init__(self):\n        pass\n\n\
             def f():\n    return 1\n";
    let b = "from a import Base, f\n\n\
             class Sub(Base):\n    def run(self):\n        f()\n        return f\n\n\
             def make():\n    g()\n    return Base()\n";
    let tree = [("a.py", a), ("b.py", b)];
    let fake = FakeIndex::new(python(), &tree)
        .module(At("b.py", "a", 1), "a")
        .refer(At("b.py", "Base", 1), "a.py:Base")
        .refer(At("b.py", "f", 1), "a.py:f")
        .refer(At("b.py", "Base", 2), "a.py:Base")
        .refer(At("b.py", "f", 2), "a.py:f")
        .refer(At("b.py", "f", 3), "a.py:f")
        .refer(At("b.py", "Base", 3), "a.py:Base")
        .local(At("a.py", "self", 1), 1)
        .local(At("b.py", "self", 1), 1);
    let g = graph_all(&tree, &fake);
    // Taken from the graph as it was built before the names inside import statements
    // were looked up, each checked against the tree by hand.
    let (base, init, f) = (
        id(&g, "a.py:Base"),
        id(&g, "a.py:Base.__init__"),
        id(&g, "a.py:f"),
    );
    let expected: [KindsRow; 8] = [
        ("a.py", &[], &[], vec![]),
        ("a.py:Base", &[], &["b.py:Sub", "b.py:make"], vec![]),
        (
            "a.py:Base.__init__",
            &[],
            &["b.py:Sub", "b.py:make"],
            vec![(29..33, Use::Local(1))],
        ),
        ("a.py:f", &[], &["b.py:Sub.run"], vec![]),
        (
            "b.py",
            &[],
            &[],
            vec![
                (5..6, Use::Binds),
                (14..18, Use::Binds),
                (20..21, Use::Binds),
            ],
        ),
        (
            "b.py:Sub",
            &["a.py:Base", "a.py:Base.__init__"],
            &[],
            vec![(33..37, Use::Defs(vec![base, init]))],
        ),
        (
            "b.py:Sub.run",
            &["a.py:f"],
            &[],
            vec![
                (52..56, Use::Local(1)),
                (67..68, Use::Defs(vec![f])),
                (86..87, Use::Defs(vec![f])),
            ],
        ),
        (
            "b.py:make",
            &["a.py:Base", "a.py:Base.__init__"],
            &[],
            vec![
                (105..106, Use::Unresolved),
                (120..124, Use::Defs(vec![base, init])),
            ],
        ),
    ];
    assert_eq!(g.defs.len(), expected.len());
    for (d, (address, to, from, written)) in expected.into_iter().enumerate() {
        assert_eq!(g.defs[d].address, address);
        assert_eq!(uses(&g, address), strings(to), "{address}");
        assert_eq!(used_by(&g, address), strings(from), "{address}");
        assert_eq!(g.names[d].written, written, "{address}");
    }
}
