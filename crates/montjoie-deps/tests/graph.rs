//! The reference graph of a tree: each name of each definition classified against what
//! an index made by `FakeIndex` says, over small Python sources.

mod common;

use montjoie_deps::testing::{At, FakeIndex};
use montjoie_deps::{DefId, Graph, Place, Positions, Use, What, graph};

use common::{alias, binds, implied_members, parse_read, positions_of, python, tree_files};

/// The graph of the files of `tree` whose paths are in `read`, in that order, with what
/// `fake` says about the whole of `tree`.
fn graph_of(tree: &[(&str, &str)], fake: &FakeIndex, read: &[&str]) -> Graph {
    graph_with(tree, &positions_of(&fake.index(), tree), read)
}

/// The graph of the files of `tree` whose paths are in `read`, by `positions`.
fn graph_with(tree: &[(&str, &str)], positions: &Positions, read: &[&str]) -> Graph {
    let parsed = parse_read(tree, read);
    graph(
        &tree_files(&parsed),
        positions,
        &binds(),
        &alias(),
        &implied_members(),
    )
    .expect("unlimited")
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
    let path = montjoie_lang::parse_address(from).0;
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

#[test]
fn a_definition_that_refers_to_itself_uses_itself() {
    let tree = [("a.py", "def f(n):\n    return f(n)\n")];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "f", 2), "a.py:f");
    let g = graph_all(&tree, &fake);
    assert_eq!(uses(&g, "a.py:f"), strings(&["a.py:f"]));
    assert_eq!(used_by(&g, "a.py:f"), strings(&["a.py:f"]));
}

/// The graph with each definition's file given by path, so that graphs of the same
/// files in different orders compare equal.
fn by_path(g: &Graph, read: &[&str]) -> (Vec<(String, u32, String)>, Graph) {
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
    let mut rest = g.clone();
    for d in &mut rest.defs {
        d.file = 0;
    }
    (defs, rest)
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
    let tree = [
        ("a.py", REQUEST_RESPONSE),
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
