//! The kind of each name of the table: an import, a call, a base a class inherits, or
//! another use, read from the syntax by the queries of the language's data.

mod common;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{Kind, Places, Rules, Settled};

use common::{def_id, name_index, places_all, places_with, python, rules};

const A: &str = "class Base:\n    def __init__(self):\n        pass\n\n\
                 def f():\n    return 1\n";
const B: &str = "from a import Base, f\n\n\
                 class Sub(Base):\n    def run(self):\n        f()\n        return f\n\n\
                 def make():\n    g()\n    return Base()\n";

/// The tree "Kinds": `b.py` imports `Base` and `f` from `a.py`, inherits the one, calls
/// both, names `f` without calling it, and calls `g`, which is nothing.
fn kinds() -> ([(&'static str, &'static str); 2], FakeIndex) {
    let tree = [("a.py", A), ("b.py", B)];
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
    (tree, fake)
}

/// What the name of `path` at the `n`th place `text` occurs is, and its kind.
fn at(p: &Places, tree: &[(&str, &str)], path: &str, text: &str, n: usize) -> (Settled, Kind) {
    let name = &p.names[name_index(p, tree, path, text, n)];
    (name.what.clone(), name.kind)
}

/// What a name of the small tree is settled to.
enum To {
    /// It binds: it is inside an import statement.
    Binds,
    /// A reference to these definitions, the one at this address among them (the
    /// class's implied members are the others).
    Def(&'static str),
    /// The index says nothing at it.
    Nothing,
}

#[test]
fn each_name_of_the_small_tree_has_its_kind() {
    let (tree, fake) = kinds();
    let p = places_all(&tree, &fake);
    let rows = [
        ("a", 1, To::Binds, Kind::Import),
        ("Base", 1, To::Binds, Kind::Import),
        ("f", 1, To::Binds, Kind::Import),
        ("Base", 2, To::Def("a.py:Base"), Kind::Inherits),
        ("f", 2, To::Def("a.py:f"), Kind::Call),
        ("f", 3, To::Def("a.py:f"), Kind::Other),
        ("g", 1, To::Nothing, Kind::Call),
        ("Base", 3, To::Def("a.py:Base"), Kind::Call),
    ];
    for (text, n, to, kind) in rows {
        let (what, found) = at(&p, &tree, "b.py", text, n);
        let settled = match to {
            To::Binds => what == Settled::Binds,
            To::Def(address) => {
                matches!(&what, Settled::Defs(ids) if ids.contains(&def_id(&p, address)))
            }
            To::Nothing => what == Settled::Unresolved,
        };
        assert!(settled, "{text} #{n}: {what:?}");
        assert_eq!(found, kind, "{text} #{n}");
    }
}

#[test]
fn a_base_that_is_a_call_is_a_call() {
    let tree = [("a.py", "class A(make()):\n    pass\n")];
    let p = places_all(&tree, &FakeIndex::new(python(), &tree));
    assert_eq!(at(&p, &tree, "a.py", "make", 1).1, Kind::Call);
    assert!(p.names.iter().all(|name| name.kind != Kind::Inherits));
}

#[test]
fn a_subscripted_base_names_what_it_subscripts() {
    let tree = [("a.py", "class A(Generic[T]):\n    pass\n")];
    let p = places_all(&tree, &FakeIndex::new(python(), &tree));
    assert_eq!(at(&p, &tree, "a.py", "Generic", 1).1, Kind::Inherits);
    assert_eq!(at(&p, &tree, "a.py", "T", 1).1, Kind::Other);
}

#[test]
fn a_language_with_no_queries_gives_import_and_other() {
    let (tree, fake) = kinds();
    let bare = Rules {
        calls: None,
        bases: None,
        ..rules()
    };
    let p = places_with(&tree, &fake, bare);
    assert!(
        p.names
            .iter()
            .all(|name| matches!(name.kind, Kind::Import | Kind::Other))
    );
    assert_eq!(at(&p, &tree, "b.py", "Base", 1).1, Kind::Import);
    assert_eq!(at(&p, &tree, "b.py", "f", 2).1, Kind::Other);
}

#[test]
fn a_table_is_the_same_after_encode_and_decode() {
    let (tree, fake) = kinds();
    let p = places_all(&tree, &fake);
    for kind in [Kind::Import, Kind::Call, Kind::Inherits, Kind::Other] {
        assert!(p.names.iter().any(|name| name.kind == kind), "{kind:?}");
    }
    assert_eq!(Places::decode(&p.encode()).unwrap(), p);
}
