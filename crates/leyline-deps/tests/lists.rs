//! Who uses a definition: the answer, the places that might be a use but were not
//! settled, and what resolved elsewhere, from the table of small Python sources and an
//! index made by `FakeIndex`; what a definition uses, and whether one reaches another.

mod common;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{
    DefId, Elsewhere, Lists, NotCovered, Places, Reach, Settled, Unsettled, Why, candidates, reach,
    target, users, uses, without_ordinals,
};

use common::{def_id, graph_and_places, name_index, places_all, python};

fn everywhere(_: &str) -> bool {
    true
}

fn users_within(p: &Places, address: &str, inside: &dyn Fn(&str) -> bool) -> Lists {
    users(p, &target(p, def_id(p, address)), inside)
}

fn users_of(p: &Places, address: &str) -> Lists {
    users_within(p, address, &everywhere)
}

fn candidates_of(p: &Places, address: &str) -> Vec<u32> {
    candidates(p, &target(p, def_id(p, address)), &everywhere)
}

fn addresses<'p>(p: &'p Places, ids: &[DefId]) -> Vec<&'p str> {
    ids.iter()
        .map(|&d| p.defs[d as usize].address.as_str())
        .collect()
}

/// The index in `names` of the name of `path` at the `n`th place `text` occurs.
fn at(p: &Places, tree: &[(&str, &str)], path: &str, text: &str, n: usize) -> u32 {
    name_index(p, tree, path, text, n) as u32
}

fn not_covered(path: &str) -> NotCovered {
    NotCovered {
        path: path.to_string(),
        why: "the indexer stopped".to_string(),
    }
}

/// The table of `tree`, all of it read, with `not_covered` and `unread`.
fn table(
    tree: &[(&str, &str)],
    fake: &FakeIndex,
    not_covered: &[NotCovered],
    unread: &[&str],
) -> Places {
    let read: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    let unread: Vec<String> = unread.iter().map(|p| p.to_string()).collect();
    graph_and_places(tree, fake, &read, not_covered, &unread).1
}

/// `b.py` writes `f` in `g` and in `h`; `a.py:f` has a parameter `x` and a neighbour `k`.
const CALLS: [(&str, &str); 2] = [
    ("a.py", "def f(x):\n    return x\n\ndef k():\n    pass\n"),
    (
        "b.py",
        "from a import f\n\ndef g():\n    return f(1)\n\ndef h():\n    f(2)\n",
    ),
];

/// [`CALLS`] with the `f` of `g` resolved to `a.py:f`.
fn calls() -> FakeIndex {
    FakeIndex::new(python(), &CALLS).refer(At("b.py", "f", 2), "a.py:f")
}

/// `users` of `a.py:f` in [`CALLS`], whose `f` of `h` is `unsettled`.
fn one_unsettled(fake: FakeIndex, why: Why) {
    let p = places_all(&CALLS, &fake);
    let l = users_of(&p, "a.py:f");
    assert_eq!(addresses(&p, &l.answer), ["b.py:g"]);
    assert_eq!(l.answer_places, 1);
    let name = at(&p, &CALLS, "b.py", "f", 3);
    assert_eq!(l.remainder, [Unsettled { name, why }]);
    assert!(l.elsewhere.is_empty());
    assert!(!l.complete);
}

#[test]
fn a_complete_answer() {
    let fake = calls().refer(At("b.py", "f", 3), "a.py:f");
    let p = places_all(&CALLS, &fake);
    let l = users_of(&p, "a.py:f");
    assert_eq!(addresses(&p, &l.answer), ["b.py:g", "b.py:h"]);
    assert!(l.implied.is_empty());
    assert_eq!(l.answer_places, 2);
    assert!(l.remainder.is_empty());
    assert!(l.elsewhere.is_empty());
    assert_eq!(l.files_not_read, 0);
    assert!(!l.target_not_covered);
    assert!(l.complete);
    // The `f` the import binds is no candidate.
    let places = vec![
        at(&p, &CALLS, "b.py", "f", 2),
        at(&p, &CALLS, "b.py", "f", 3),
    ];
    assert_eq!(candidates_of(&p, "a.py:f"), places);
}

#[test]
fn an_unresolved_place_is_the_remainder() {
    one_unsettled(calls(), Why::Unresolved);
    assert_eq!(Why::Unresolved.as_str(), "unresolved");
}

#[test]
fn a_turned_away_place_is_the_remainder() {
    // The index says this `f` is `k`, whose name it is not.
    let fake = calls().refer(At("b.py", "f", 3), "a.py:k");
    let p = places_all(&CALLS, &fake);
    let name = at(&p, &CALLS, "b.py", "f", 3) as usize;
    let k = def_id(&p, "a.py:k");
    assert_eq!(p.names[name].what, Settled::TurnedAway(vec![k]));
    one_unsettled(fake, Why::TurnedAway);
    assert_eq!(Why::TurnedAway.as_str(), "turned away");
}

#[test]
fn a_place_with_no_definition_read_is_the_remainder() {
    let fake = calls().other(At("b.py", "f", 3), At("a.py", "x", 1));
    one_unsettled(fake, Why::NoDefinitionRead);
    assert_eq!(Why::NoDefinitionRead.as_str(), "no definition read");
}

#[test]
fn a_place_on_no_name_is_the_remainder() {
    // An occurrence of the index at `f`'s own name, which is no name of a definition.
    let fake = calls()
        .refer(At("b.py", "f", 3), "a.py:f")
        .refer(At("a.py", "f", 1), "a.py:f");
    let p = places_all(&CALLS, &fake);
    let l = users_of(&p, "a.py:f");
    assert_eq!(addresses(&p, &l.answer), ["b.py:g", "b.py:h"]);
    let name = at(&p, &CALLS, "a.py", "f", 1);
    assert_eq!(
        l.remainder,
        [Unsettled {
            name,
            why: Why::OnNoName
        }]
    );
    assert!(!l.complete);
    assert_eq!(Why::OnNoName.as_str(), "on no name");
}

#[test]
fn a_place_in_a_file_not_covered_is_the_remainder() {
    let fake = calls().refer(At("b.py", "f", 3), "a.py:f");
    let p = table(&CALLS, &fake, &[not_covered("b.py")], &[]);
    let l = users_of(&p, "a.py:f");
    assert!(l.answer.is_empty());
    assert_eq!(l.answer_places, 0);
    let why = Why::FileNotCovered;
    let remainder = [
        Unsettled {
            name: at(&p, &CALLS, "b.py", "f", 2),
            why,
        },
        Unsettled {
            name: at(&p, &CALLS, "b.py", "f", 3),
            why,
        },
    ];
    assert_eq!(l.remainder, remainder);
    assert!(!l.complete);
    assert_eq!(Why::FileNotCovered.as_str(), "file not covered");
}

#[test]
fn a_place_resolved_to_another_definition_is_elsewhere_and_does_not_make_it_incomplete() {
    let tree = [
        (
            "m.py",
            "class C:\n    def read(self):\n        pass\n\n\
             class B:\n    def read(self):\n        pass\n\n\
             class A:\n    def read(self):\n        pass\n",
        ),
        (
            "u.py",
            "def go(a, b, c, x, y):\n    a.read()\n    b.read()\n    c.read()\n    \
             x.read()\n    y.read\n    y.read\n    y.read\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("u.py", "read", 1), "m.py:A.read")
        .refer(At("u.py", "read", 2), "m.py:B.read")
        .refer(At("u.py", "read", 3), "m.py:C.read")
        .local(At("u.py", "read", 4), 9)
        .outside(At("u.py", "read", 5), "lib/read().")
        .outside(At("u.py", "read", 6), "lib/read().")
        .outside(At("u.py", "read", 7), "lib/read().");
    let p = places_all(&tree, &fake);
    let (b, c) = (def_id(&p, "m.py:B.read"), def_id(&p, "m.py:C.read"));
    assert!(
        c < b,
        "the address orders them, not the definition's number"
    );
    let l = users_of(&p, "m.py:A.read");
    assert_eq!(addresses(&p, &l.answer), ["u.py:go"]);
    assert_eq!(l.answer_places, 1);
    assert_eq!(
        l.elsewhere,
        [
            (Elsewhere::Outside, 3),
            (Elsewhere::Def(b), 1),
            (Elsewhere::Def(c), 1),
            (Elsewhere::Local, 1),
        ]
    );
    assert!(l.remainder.is_empty());
    assert!(l.complete);
}

#[test]
fn a_member_keeps_names_after_the_separator_and_bare_names_of_its_class() {
    let tree = [
        (
            "m.py",
            "class A:\n    def read(self):\n        pass\n\n    alias = read\n\n    \
             @read\n    def other(self):\n        pass\n\ndef outer():\n    return read\n",
        ),
        (
            "u.py",
            "def go(x):\n    return x.read\n\ndef stop():\n    return read\n",
        ),
    ];
    let p = places_all(&tree, &FakeIndex::new(python(), &tree));
    let kept = vec![
        at(&p, &tree, "m.py", "read", 2),
        at(&p, &tree, "m.py", "read", 3),
        at(&p, &tree, "u.py", "read", 1),
    ];
    assert_eq!(candidates_of(&p, "m.py:A.read"), kept);
    // Nothing resolved: every candidate is the remainder, and nothing else is.
    let l = users_of(&p, "m.py:A.read");
    let remainder: Vec<u32> = l.remainder.iter().map(|u| u.name).collect();
    assert_eq!(remainder, kept);
    assert!(l.remainder.iter().all(|u| u.why == Why::Unresolved));
}

#[test]
fn a_parameter_spelled_like_the_target_is_in_no_list() {
    let tree = [
        ("r.py", "class R:\n    def close(self):\n        pass\n"),
        (
            "u.py",
            "def run(close):\n    close()\n\ndef main(r):\n    run(r.close)\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .local(At("u.py", "close", 1), 1)
        .local(At("u.py", "close", 2), 1)
        .refer(At("u.py", "close", 3), "r.py:R.close");
    let p = places_all(&tree, &fake);
    assert_eq!(
        candidates_of(&p, "r.py:R.close"),
        [at(&p, &tree, "u.py", "close", 3)]
    );
    let l = users_of(&p, "r.py:R.close");
    assert_eq!(addresses(&p, &l.answer), ["u.py:main"]);
    assert!(l.elsewhere.is_empty());
    assert!(l.complete);
}

#[test]
fn a_top_level_name_after_a_module_is_kept_and_after_a_local_is_not() {
    let tree = [
        ("m.py", "def f():\n    pass\n"),
        (
            "u.py",
            "import m\nimport os\n\ndef go(loc, v):\n    m.f()\n    os.f()\n    loc.f()\n    \
             zz.f()\n    v.f()\n    g().f()\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("u.py", "m", 2), "m.py")
        .outside_module(At("u.py", "os", 2), "os")
        .local(At("u.py", "loc", 1), 1)
        .local(At("u.py", "loc", 2), 1)
        .outside(At("u.py", "v", 2), "lib/v.")
        .refer(At("u.py", "f", 1), "m.py:f");
    let p = places_all(&tree, &fake);
    // The names in front are what the test says they are.
    let front = |n: usize| {
        let f = &p.names[at(&p, &tree, "u.py", "f", n) as usize];
        f.follows.map(|i| p.names[i as usize].what.clone())
    };
    assert_eq!(front(1), Some(Settled::Defs(vec![def_id(&p, "m.py")])));
    assert_eq!(front(2), Some(Settled::Outside { module: true }));
    assert_eq!(front(3), Some(Settled::Local));
    assert_eq!(front(4), Some(Settled::Unresolved));
    assert_eq!(front(5), Some(Settled::Outside { module: false }));
    assert_eq!(front(6), None);
    let kept: Vec<u32> = [1, 2, 4, 6].map(|n| at(&p, &tree, "u.py", "f", n)).to_vec();
    assert_eq!(candidates_of(&p, "m.py:f"), kept);
    let l = users_of(&p, "m.py:f");
    assert_eq!(addresses(&p, &l.answer), ["u.py:go"]);
    let remainder: Vec<u32> = l.remainder.iter().map(|u| u.name).collect();
    assert_eq!(remainder, kept[1..]);
}

#[test]
fn a_name_an_import_gives_the_target_is_a_place_in_every_file() {
    let tree = [
        (
            "a.py",
            "from m import f as g\n\ndef go():\n    return g()\n",
        ),
        ("b.py", "def g():\n    pass\n\ndef go():\n    return g()\n"),
        ("m.py", "def f():\n    pass\n"),
    ];
    let p = places_all(&tree, &FakeIndex::new(python(), &tree));
    // The `g` of `b.py`, a file without the alias, is wanted too.
    let (g, other) = (at(&p, &tree, "a.py", "g", 2), at(&p, &tree, "b.py", "g", 2));
    assert_eq!(candidates_of(&p, "m.py:f"), [g, other]);
    let l = users_of(&p, "m.py:f");
    let why = Why::Unresolved;
    assert_eq!(
        l.remainder,
        [Unsettled { name: g, why }, Unsettled { name: other, why }]
    );
    assert!(l.answer.is_empty());
}

#[test]
fn an_unresolved_use_under_a_re_exported_alias_is_in_the_remainder() {
    // The index says nothing at the `g` of `y.py`, which has no alias of its own.
    let fake = FakeIndex::new(python(), &RE_EXPORTED).refer(At("x.py", "g", 2), "a.py:f");
    let p = places_all(&RE_EXPORTED, &fake);
    let g = at(&p, &RE_EXPORTED, "y.py", "g", 2);
    assert_eq!(p.names[g as usize].what, Settled::Unresolved);
    let l = users_of(&p, "a.py:f");
    assert_eq!(addresses(&p, &l.answer), ["x.py:inx"]);
    assert_eq!(
        l.remainder,
        [Unsettled {
            name: g,
            why: Why::Unresolved
        }]
    );
    assert!(!l.complete);
}

#[test]
fn the_alias_texts_of_all_files_are_joined() {
    // `f` is `g` in `x.py`, and `g` is `h` in `z.py`: an `h` of `w.py` is wanted.
    let mut tree = RE_EXPORTED.to_vec();
    tree.push(("w.py", "from z import h\n\ndef inw():\n    h()\n"));
    tree.push(("z.py", "from x import g as h\n"));
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("x.py", "g", 2), "a.py:f")
        .refer(At("y.py", "g", 2), "a.py:f");
    let p = places_all(&tree, &fake);
    let h = at(&p, &tree, "w.py", "h", 2);
    assert!(candidates_of(&p, "a.py:f").contains(&h));
    let l = users_of(&p, "a.py:f");
    let unresolved = Unsettled {
        name: h,
        why: Why::Unresolved,
    };
    assert!(l.remainder.contains(&unresolved), "{:?}", l.remainder);
    assert!(!l.complete);
}

#[test]
fn a_member_gets_no_alias_texts() {
    let tree = [
        ("m.py", "class C:\n    def f(self):\n        pass\n"),
        (
            "u.py",
            "from m import f as g\n\ndef go(c):\n    c.g()\n    g()\n",
        ),
    ];
    let p = places_all(&tree, &FakeIndex::new(python(), &tree));
    assert!(candidates_of(&p, "m.py:C.f").is_empty());
    assert!(users_of(&p, "m.py:C.f").remainder.is_empty());
}

/// `x.py` imports `a.py:f` as `g` and calls it; `y.py` imports that `g` from `x.py` and
/// calls it too.
const RE_EXPORTED: [(&str, &str); 3] = [
    ("a.py", "def f():\n    pass\n"),
    ("x.py", "from a import f as g\n\ndef inx():\n    g()\n"),
    ("y.py", "from x import g\n\ndef iny():\n    g()\n"),
];

#[test]
fn a_use_under_a_re_exported_alias_is_in_the_remainder() {
    // The index gives both `g` to `a.py:f`; `y.py` has no alias, so its `g` is turned
    // away.
    let fake = FakeIndex::new(python(), &RE_EXPORTED)
        .refer(At("x.py", "g", 2), "a.py:f")
        .refer(At("y.py", "g", 2), "a.py:f");
    let p = places_all(&RE_EXPORTED, &fake);
    let g = at(&p, &RE_EXPORTED, "y.py", "g", 2);
    let f = def_id(&p, "a.py:f");
    assert_eq!(p.names[g as usize].what, Settled::TurnedAway(vec![f]));
    let l = users_of(&p, "a.py:f");
    assert_eq!(addresses(&p, &l.answer), ["x.py:inx"]);
    assert_eq!(
        l.remainder,
        [Unsettled {
            name: g,
            why: Why::TurnedAway
        }]
    );
    assert_eq!(p.texts[p.names[g as usize].text as usize], "g");
    assert_eq!(addresses(&p, &[p.names[g as usize].def]), ["y.py:iny"]);
    assert!(!l.complete);
    // A place turned away from another definition is not a candidate for its text
    // alone.
    let k = target(&p, def_id(&p, "y.py:iny"));
    assert!(candidates(&p, &k, &everywhere).is_empty());
    // `reach` names it too.
    let r = reach_of(&p, "y.py:iny", "a.py:f");
    assert_eq!(r.chain, None);
    assert_eq!(
        r.named,
        [Unsettled {
            name: g,
            why: Why::TurnedAway
        }]
    );
}

#[test]
fn a_constructor_is_implied_by_the_class_s_name() {
    let tree = [(
        "m.py",
        "class C:\n    def __init__(self):\n        pass\n\n\
         class D(C):\n    def __init__(self):\n        super().__init__()\n\n\
         class E:\n    pass\n\n\
         def make():\n    return C()\n\n\
         def both():\n    C()\n    super().__init__()\n\n\
         def make_e():\n    return E()\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "C", 2), "m.py:C")
        .refer(At("m.py", "C", 3), "m.py:C")
        .refer(At("m.py", "C", 4), "m.py:C")
        .refer(At("m.py", "__init__", 3), "m.py:C.__init__")
        .refer(At("m.py", "__init__", 4), "m.py:C.__init__")
        .refer(At("m.py", "E", 2), "m.py:E");
    let p = places_all(&tree, &fake);
    // A mention of `E`, which has no constructor of its own, implies none.
    let e = &p.names[at(&p, &tree, "m.py", "E", 2) as usize];
    assert_eq!(e.what, Settled::Defs(vec![def_id(&p, "m.py:E")]));
    let l = users_of(&p, "m.py:C.__init__");
    // `super().__init__` writes the constructor; `both` writes it and the class too.
    assert_eq!(addresses(&p, &l.answer), ["m.py:D.__init__", "m.py:both"]);
    // `C()` and `class D(C)` write only the class's name.
    assert_eq!(addresses(&p, &l.implied), ["m.py:D", "m.py:make"]);
    assert_eq!(l.answer_places, 5);
    assert!(l.remainder.is_empty());
    assert!(l.complete);
    // A target that is not an implied member has nothing implied.
    let l = users_of(&p, "m.py:C");
    assert!(l.implied.is_empty());
    assert_eq!(
        addresses(&p, &l.answer),
        ["m.py:D", "m.py:make", "m.py:both"]
    );
}

#[test]
fn a_target_in_two_parts() {
    let tree = [(
        "m.py",
        "class C:\n    @property\n    def host(self):\n        return self._host\n\n    \
         @host.setter\n    def host(self, v):\n        self._host = v\n\n\
         def f(n):\n    return f(n - 1)\n\n\
         def g(c):\n    return c.host\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "host", 2), "m.py:C.host")
        .refer(At("m.py", "host", 4), "m.py:C.host")
        .refer(At("m.py", "f", 2), "m.py:f");
    let p = places_all(&tree, &fake);
    let host = target(&p, def_id(&p, "m.py:C.host"));
    assert_eq!(addresses(&p, &host), ["m.py:C.host", "m.py:C.host#2"]);
    assert_eq!(target(&p, def_id(&p, "m.py:C.host#2")), host);
    // The setter's decorator is a place of the answer, but makes neither part a user.
    let l = users(&p, &host, &everywhere);
    assert_eq!(addresses(&p, &l.answer), ["m.py:g"]);
    assert_eq!(l.answer_places, 2);
    assert!(l.complete);
    // A definition in one part that names itself is its own user.
    let l = users_of(&p, "m.py:f");
    assert_eq!(addresses(&p, &l.answer), ["m.py:f"]);
}

#[test]
fn within_cuts_all_three_lists_and_the_answer() {
    let tree = [
        ("a/u.py", "def go():\n    f()\n    f()\n    f()\n"),
        ("b/v.py", "def stop():\n    f()\n    f()\n    f()\n"),
        ("m.py", "def f():\n    pass\n"),
        ("n.py", "def f():\n    pass\n"),
    ];
    let mut fake = FakeIndex::new(python(), &tree);
    for path in ["a/u.py", "b/v.py"] {
        fake = fake
            .refer(At(path, "f", 1), "m.py:f")
            .refer(At(path, "f", 2), "n.py:f");
    }
    let p = table(&tree, &fake, &[], &["a/x.py", "c/y.py"]);
    let n = def_id(&p, "n.py:f");
    let all = users_of(&p, "m.py:f");
    assert_eq!(addresses(&p, &all.answer), ["a/u.py:go", "b/v.py:stop"]);
    assert_eq!(all.elsewhere, [(Elsewhere::Def(n), 2)]);
    assert_eq!(all.remainder.len(), 2);
    assert_eq!(all.files_not_read, 2);
    let l = users_within(&p, "m.py:f", &|path| path.starts_with("a/"));
    assert_eq!(addresses(&p, &l.answer), ["a/u.py:go"]);
    assert_eq!(l.answer_places, 1);
    assert_eq!(l.elsewhere, [(Elsewhere::Def(n), 1)]);
    let unsettled = Unsettled {
        name: at(&p, &tree, "a/u.py", "f", 3),
        why: Why::Unresolved,
    };
    assert_eq!(l.remainder, [unsettled]);
    assert_eq!(l.files_not_read, 1);
    // Within a file that writes no `f`, the unread files outside do not count.
    let l = users_within(&p, "m.py:f", &|path| path == "m.py");
    assert!(l.answer.is_empty());
    assert!(l.elsewhere.is_empty());
    assert!(l.remainder.is_empty());
    assert_eq!(l.files_not_read, 0);
    assert!(l.complete);
}

#[test]
fn a_file_not_covered() {
    let tree = [
        ("b.py", "def go():\n    f()\n"),
        ("c.py", "def h():\n    return 1\n"),
        ("m.py", "def f():\n    pass\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "f", 1), "m.py:f");
    // A file not covered that writes the name.
    let p = table(&tree, &fake, &[not_covered("b.py")], &[]);
    let l = users_of(&p, "m.py:f");
    let place = Unsettled {
        name: at(&p, &tree, "b.py", "f", 1),
        why: Why::FileNotCovered,
    };
    assert_eq!(l.remainder, [place]);
    assert!(!l.target_not_covered);
    assert!(!l.complete);
    // One that does not.
    let p = table(&tree, &fake, &[not_covered("c.py")], &[]);
    let l = users_of(&p, "m.py:f");
    assert_eq!(addresses(&p, &l.answer), ["b.py:go"]);
    assert!(l.complete);
    // The target's own file.
    let p = table(&tree, &fake, &[not_covered("m.py")], &[]);
    let l = users_of(&p, "m.py:f");
    assert_eq!(addresses(&p, &l.answer), ["b.py:go"]);
    assert!(l.remainder.is_empty());
    assert!(l.target_not_covered);
    assert!(!l.complete);
}

#[test]
fn an_unread_file_makes_it_incomplete() {
    let fake = calls().refer(At("b.py", "f", 3), "a.py:f");
    let p = table(&CALLS, &fake, &[], &["z.py"]);
    let l = users_of(&p, "a.py:f");
    assert!(l.remainder.is_empty());
    assert_eq!(l.files_not_read, 1);
    assert!(!l.complete);
}

#[test]
fn users_of_a_module_is_never_complete() {
    // The module's own name is the empty text: no place is spelled like it, so the
    // places that write `m` cannot be sorted into the three lists.
    let tree = [
        ("m.py", "def f():\n    pass\n"),
        ("u.py", "import m\n\ndef go():\n    m.f()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("u.py", "f", 1), "m.py:f");
    let p = places_all(&tree, &fake);
    let m = at(&p, &tree, "u.py", "m", 2) as usize;
    assert_eq!(p.names[m].what, Settled::Unresolved);
    let l = users_of(&p, "m.py");
    assert!(l.remainder.is_empty());
    assert_eq!(l.files_not_read, 0);
    assert!(!l.target_not_covered);
    assert!(!l.complete);
}

/// What `address` uses, its target joined.
fn uses_of(p: &Places, address: &str) -> Lists {
    uses(p, &target(p, def_id(p, address)))
}

#[test]
fn uses_lists_what_each_name_resolved_to() {
    let p = places_all(&CALLS, &calls());
    let l = uses_of(&p, "b.py:g");
    assert_eq!(addresses(&p, &l.answer), ["a.py:f"]);
    assert!(l.implied.is_empty());
    assert_eq!(l.answer_places, 1);
    assert!(l.remainder.is_empty());
    assert!(l.elsewhere.is_empty());
    assert_eq!(l.files_not_read, 0);
    assert!(!l.target_not_covered);
    assert!(l.complete);
    // The `f` of `h` is not settled.
    let l = uses_of(&p, "b.py:h");
    assert!(l.answer.is_empty());
    assert_eq!(l.answer_places, 0);
    let name = at(&p, &CALLS, "b.py", "f", 3);
    let why = Why::Unresolved;
    assert_eq!(l.remainder, [Unsettled { name, why }]);
    assert!(!l.complete);
    // The module stands for `g` and `h`; the names the import binds are in no list.
    let l = uses_of(&p, "b.py");
    assert_eq!(addresses(&p, &l.answer), ["a.py:f"]);
    assert_eq!(l.answer_places, 1);
    assert_eq!(l.remainder, [Unsettled { name, why }]);
    assert!(!l.complete);
}

#[test]
fn uses_counts_locals_and_outside_names_elsewhere() {
    let tree = [(
        "u.py",
        "def go(x):\n    x.read()\n    len(1)\n    print(2)\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .local(At("u.py", "x", 1), 1)
        .local(At("u.py", "x", 2), 1)
        .outside(At("u.py", "read", 1), "lib/read().")
        .outside(At("u.py", "len", 1), "builtins/len().")
        .outside(At("u.py", "print", 1), "builtins/print().");
    let p = places_all(&tree, &fake);
    let l = uses_of(&p, "u.py:go");
    assert!(l.answer.is_empty());
    assert_eq!(l.answer_places, 0);
    // Largest first, as `users` gives them.
    assert_eq!(
        l.elsewhere,
        [(Elsewhere::Outside, 3), (Elsewhere::Local, 2)]
    );
    assert!(l.remainder.is_empty());
    assert!(l.complete);
}

#[test]
fn uses_keeps_a_module_written_in_front_of_a_name() {
    let tree = [
        ("m.py", "def f():\n    pass\n"),
        ("u.py", "import m\n\ndef go():\n    m.f()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("u.py", "m", 2), "m.py")
        .refer(At("u.py", "f", 1), "m.py:f");
    let p = places_all(&tree, &fake);
    let l = uses_of(&p, "u.py:go");
    assert_eq!(addresses(&p, &l.answer), ["m.py", "m.py:f"]);
    assert_eq!(l.answer_places, 2);
    assert!(l.complete);
}

#[test]
fn uses_lists_a_constructor_apart() {
    let tree = [(
        "m.py",
        "class C:\n    def __init__(self):\n        pass\n\n\
         def make():\n    return C()\n\n\
         def both():\n    C()\n    super().__init__()\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "C", 2), "m.py:C")
        .refer(At("m.py", "C", 3), "m.py:C")
        .outside(At("m.py", "super", 1), "builtins/super().")
        .refer(At("m.py", "__init__", 2), "m.py:C.__init__");
    let p = places_all(&tree, &fake);
    // A mention of the class gives the class and its constructor.
    let c = &p.names[at(&p, &tree, "m.py", "C", 2) as usize];
    let Settled::Defs(ids) = &c.what else {
        panic!("{:?}", c.what)
    };
    assert!(ids.contains(&def_id(&p, "m.py:C.__init__")));
    let l = uses_of(&p, "m.py:make");
    assert_eq!(addresses(&p, &l.answer), ["m.py:C"]);
    assert_eq!(addresses(&p, &l.implied), ["m.py:C.__init__"]);
    assert_eq!(l.answer_places, 1);
    assert!(l.complete);
    // `super().__init__` writes the constructor itself.
    let l = uses_of(&p, "m.py:both");
    assert_eq!(addresses(&p, &l.answer), ["m.py:C", "m.py:C.__init__"]);
    assert!(l.implied.is_empty());
    assert_eq!(l.answer_places, 2);
    assert_eq!(l.elsewhere, [(Elsewhere::Outside, 1)]);
    assert!(l.complete);
}

#[test]
fn uses_of_a_definition_in_a_file_not_covered_is_never_complete() {
    let p = table(&CALLS, &calls(), &[not_covered("b.py")], &[]);
    let l = uses_of(&p, "b.py:g");
    assert!(l.answer.is_empty());
    let name = at(&p, &CALLS, "b.py", "f", 2);
    let why = Why::FileNotCovered;
    assert_eq!(l.remainder, [Unsettled { name, why }]);
    assert!(l.target_not_covered);
    assert!(!l.complete);
    // Not even when it writes no name.
    let p = table(&CALLS, &calls(), &[not_covered("a.py")], &[]);
    let l = uses_of(&p, "a.py:k");
    assert!(l.remainder.is_empty());
    assert!(l.target_not_covered);
    assert!(!l.complete);
}

#[test]
fn uses_of_a_target_in_two_parts_joins_both() {
    let tree = [(
        "m.py",
        "class C:\n    @property\n    def host(self):\n        return fmt()\n\n    \
         @host.setter\n    def host(self, v):\n        check(v)\n\n\
         def check(v):\n    pass\n\n\
         def fmt():\n    pass\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .outside(At("m.py", "property", 1), "builtins/property#")
        .local(At("m.py", "self", 1), 1)
        .refer(At("m.py", "fmt", 1), "m.py:fmt")
        .refer(At("m.py", "host", 2), "m.py:C.host")
        .outside(At("m.py", "setter", 1), "builtins/property#setter().")
        .local(At("m.py", "self", 2), 2)
        .local(At("m.py", "v", 1), 3)
        .local(At("m.py", "v", 2), 3)
        .refer(At("m.py", "check", 1), "m.py:check");
    let p = places_all(&tree, &fake);
    // The setter's decorator names both parts, and neither is listed.
    let host = &p.names[at(&p, &tree, "m.py", "host", 2) as usize];
    let parts = target(&p, def_id(&p, "m.py:C.host"));
    assert!(
        parts.contains(&host.def),
        "the decorator's name is of a part"
    );
    assert_eq!(host.what, Settled::Defs(parts));
    for address in ["m.py:C.host", "m.py:C.host#2"] {
        let l = uses_of(&p, address);
        assert_eq!(addresses(&p, &l.answer), ["m.py:check", "m.py:fmt"]);
        assert_eq!(l.answer_places, 2);
        assert!(l.remainder.is_empty());
        assert!(l.complete);
    }
}

/// Whether `a` reaches `b`, each its target joined.
fn reach_of(p: &Places, a: &str, b: &str) -> Reach {
    reach(p, &target(p, def_id(p, a)), &target(p, def_id(p, b)))
}

#[test]
fn reach_finds_the_shortest_chain_through_a_method() {
    // `x` comes before `C.run` by number, but the chain through it is longer.
    let tree = [(
        "m.py",
        "def b():\n    pass\n\n\
         def y():\n    b()\n\n\
         def x():\n    y()\n\n\
         class C:\n    def run(self):\n        b()\n\n\
         def a(c):\n    x()\n    c.run()\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "b", 2), "m.py:b")
        .refer(At("m.py", "y", 2), "m.py:y")
        .refer(At("m.py", "b", 3), "m.py:b")
        .refer(At("m.py", "x", 2), "m.py:x")
        .refer(At("m.py", "run", 2), "m.py:C.run");
    let p = places_all(&tree, &fake);
    assert!(def_id(&p, "m.py:x") < def_id(&p, "m.py:C.run"));
    let r = reach_of(&p, "m.py:a", "m.py:b");
    let chain = r.chain.expect("a reaches b");
    assert_eq!(addresses(&p, &chain), ["m.py:a", "m.py:C.run", "m.py:b"]);
    // `a`, `x`, `C.run`, then `y` from `x` before `b` is found from `C.run`; `b`
    // included.
    assert_eq!(r.reached, 5);
    assert_eq!(r.unsettled, 0);
    assert!(r.named.is_empty());
    assert!(r.complete);
    // Nothing reaches back.
    let r = reach_of(&p, "m.py:b", "m.py:a");
    assert_eq!(r.chain, None);
    assert_eq!(r.reached, 1);
}

#[test]
fn reach_ends_on_a_cycle() {
    let tree = [(
        "m.py",
        "def f():\n    g()\n\ndef g():\n    f()\n\ndef h():\n    pass\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "g", 1), "m.py:g")
        .refer(At("m.py", "f", 2), "m.py:f");
    let p = places_all(&tree, &fake);
    let r = reach_of(&p, "m.py:f", "m.py:h");
    assert_eq!(r.chain, None);
    assert_eq!(r.reached, 2);
    assert!(r.complete);
}

#[test]
fn a_definition_reaches_itself_only_through_an_edge() {
    let tree = [("m.py", "def f(n):\n    return f(n)\n\ndef g():\n    pass\n")];
    let fake = FakeIndex::new(python(), &tree)
        .local(At("m.py", "n", 1), 1)
        .local(At("m.py", "n", 2), 1)
        .refer(At("m.py", "f", 2), "m.py:f");
    let p = places_all(&tree, &fake);
    let r = reach_of(&p, "m.py:f", "m.py:f");
    let chain = r.chain.expect("f names itself");
    assert_eq!(addresses(&p, &chain), ["m.py:f", "m.py:f"]);
    let r = reach_of(&p, "m.py:g", "m.py:g");
    assert_eq!(r.chain, None);
    assert_eq!(r.reached, 1);
    assert!(r.complete);
}

#[test]
fn a_no_with_nothing_unsettled_is_complete() {
    let tree = [(
        "m.py",
        "def f():\n    g()\n\ndef g():\n    pass\n\ndef h():\n    pass\n",
    )];
    let fake = FakeIndex::new(python(), &tree).refer(At("m.py", "g", 1), "m.py:g");
    let p = places_all(&tree, &fake);
    let r = reach_of(&p, "m.py:f", "m.py:h");
    assert_eq!(r.chain, None);
    assert_eq!(r.reached, 2);
    assert_eq!(r.unsettled, 0);
    assert!(r.named.is_empty());
    assert!(r.complete);
}

#[test]
fn a_no_with_an_unresolved_name_on_the_way_is_not() {
    let tree = [
        ("a.py", "def f():\n    g()\n\ndef g():\n    h()\n    zz()\n"),
        ("b.py", "def h():\n    pass\n\ndef k():\n    h()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).refer(At("a.py", "g", 1), "a.py:g");
    let p = places_all(&tree, &fake);
    let r = reach_of(&p, "a.py:f", "b.py:h");
    assert_eq!(r.chain, None);
    assert_eq!(r.reached, 2);
    // `h` and `zz` are not settled; only `h` is spelled like the target, and the `h`
    // of `k`, which is not reached, is not counted.
    assert_eq!(r.unsettled, 2);
    let name = at(&p, &tree, "a.py", "h", 1);
    let why = Why::Unresolved;
    assert_eq!(r.named, [Unsettled { name, why }]);
    assert!(!r.complete);
}

#[test]
fn reach_takes_no_edge_between_the_parts_of_one_definition() {
    let tree = [(
        "m.py",
        "class C:\n    @property\n    def host(self):\n        return 1\n\n    \
         @host.setter\n    def host(self, v):\n        pass\n\n\
         def f():\n    f()\n\n\
         def g():\n    h(1)\n\n\
         def h(c):\n    return c.host\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "host", 2), "m.py:C.host")
        .refer(At("m.py", "f", 2), "m.py:f")
        .refer(At("m.py", "h", 1), "m.py:h")
        .refer(At("m.py", "host", 4), "m.py:C.host");
    let p = places_all(&tree, &fake);
    // The setter's decorator is a name of a part, resolved to both parts.
    let parts = target(&p, def_id(&p, "m.py:C.host"));
    let host = &p.names[at(&p, &tree, "m.py", "host", 2) as usize];
    assert!(
        parts.contains(&host.def),
        "the decorator's name is of a part"
    );
    assert_eq!(host.what, Settled::Defs(parts));
    let r = reach_of(&p, "m.py:C.host", "m.py:C.host");
    assert_eq!(r.chain, None);
    assert_eq!(r.reached, 2);
    // A function written once that calls itself still reaches itself.
    let r = reach_of(&p, "m.py:f", "m.py:f");
    let chain = r.chain.expect("f names itself");
    assert_eq!(addresses(&p, &chain), ["m.py:f", "m.py:f"]);
    // Another definition still reaches the parts.
    let r = reach_of(&p, "m.py:g", "m.py:C.host");
    let chain = r.chain.expect("g reaches C.host through h");
    assert_eq!(addresses(&p, &chain), ["m.py:g", "m.py:h", "m.py:C.host"]);
}

/// `a.py:f` calls `b.py:g`.
const ACROSS_FILES: [(&str, &str); 2] = [
    ("a.py", "from b import g\n\ndef f():\n    g()\n"),
    ("b.py", "def g():\n    pass\n"),
];

#[test]
fn a_module_stands_for_everything_in_it() {
    let fake = FakeIndex::new(python(), &ACROSS_FILES).refer(At("a.py", "g", 2), "b.py:g");
    let p = places_all(&ACROSS_FILES, &fake);
    for (a, b) in [("a.py", "b.py"), ("a.py", "b.py:g"), ("a.py:f", "b.py")] {
        let r = reach_of(&p, a, b);
        let chain = r.chain.unwrap_or_else(|| panic!("{a} reaches {b}"));
        assert_eq!(addresses(&p, &chain), ["a.py:f", "b.py:g"], "{a} {b}");
        assert!(r.complete);
    }
    let l = uses_of(&p, "a.py");
    assert_eq!(addresses(&p, &l.answer), ["b.py:g"]);
    assert!(l.complete);
}

#[test]
fn a_class_stands_for_its_members() {
    let tree = [(
        "m.py",
        "def helper():\n    pass\n\n\
         class C:\n    def run(self):\n        helper()\n        self.other()\n\n    \
         def other(self):\n        pass\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "helper", 2), "m.py:helper")
        .local(At("m.py", "self", 1), 1)
        .local(At("m.py", "self", 2), 1)
        .refer(At("m.py", "other", 1), "m.py:C.other")
        .local(At("m.py", "self", 3), 2);
    let p = places_all(&tree, &fake);
    let l = uses_of(&p, "m.py:C");
    assert_eq!(addresses(&p, &l.answer), ["m.py:helper"]);
    assert!(l.implied.is_empty());
    assert_eq!(l.answer_places, 1);
    assert!(l.remainder.is_empty());
    assert!(l.complete);
    let r = reach_of(&p, "m.py:C", "m.py:helper");
    let chain = r.chain.expect("C reaches helper through run");
    assert_eq!(addresses(&p, &chain), ["m.py:C.run", "m.py:helper"]);
    assert!(r.complete);
}

#[test]
fn a_function_stands_for_what_is_nested_in_it() {
    // A function nested in a function is no definition of its own in this language:
    // its names are the outer function's.
    let tree = [(
        "m.py",
        "def outer():\n    def inner():\n        helper()\n    return inner\n\n\
         def helper():\n    pass\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .local(At("m.py", "inner", 1), 1)
        .refer(At("m.py", "helper", 1), "m.py:helper")
        .local(At("m.py", "inner", 2), 1);
    let p = places_all(&tree, &fake);
    assert_eq!(p.id("m.py:outer.inner"), None);
    let l = uses_of(&p, "m.py:outer");
    assert_eq!(addresses(&p, &l.answer), ["m.py:helper"]);
    assert!(l.complete);
    let r = reach_of(&p, "m.py:outer", "m.py:helper");
    let chain = r.chain.expect("outer reaches helper");
    assert_eq!(addresses(&p, &chain), ["m.py:outer", "m.py:helper"]);
}

#[test]
fn a_target_stands_for_what_is_inside_it_at_any_depth() {
    let tree = [(
        "m.py",
        "class A:\n    class B:\n        def m(self):\n            helper()\n\n\
         def helper():\n    pass\n",
    )];
    let fake = FakeIndex::new(python(), &tree)
        .local(At("m.py", "self", 1), 1)
        .refer(At("m.py", "helper", 1), "m.py:helper");
    let p = places_all(&tree, &fake);
    assert_eq!(
        p.defs[def_id(&p, "m.py:A.B.m") as usize].container,
        Some(def_id(&p, "m.py:A.B"))
    );
    let l = uses_of(&p, "m.py:A");
    assert_eq!(addresses(&p, &l.answer), ["m.py:helper"]);
    assert!(l.complete);
    let r = reach_of(&p, "m.py:A", "m.py:helper");
    let chain = r.chain.expect("A reaches helper through B.m");
    assert_eq!(addresses(&p, &chain), ["m.py:A.B.m", "m.py:helper"]);
    // And the other way: something that reaches a member reaches the class.
    let r = reach_of(&p, "m.py:helper", "m.py:A");
    assert_eq!(r.chain, None);
}

#[test]
fn an_unsettled_name_in_a_member_makes_uses_of_the_class_not_complete() {
    let tree = [("m.py", "class C:\n    def run(self):\n        zz()\n")];
    let fake = FakeIndex::new(python(), &tree).local(At("m.py", "self", 1), 1);
    let p = places_all(&tree, &fake);
    let l = uses_of(&p, "m.py:C");
    let name = at(&p, &tree, "m.py", "zz", 1);
    let why = Why::Unresolved;
    assert_eq!(l.remainder, [Unsettled { name, why }]);
    assert!(!l.complete);
}

#[test]
fn reach_names_what_might_name_a_definition_inside_the_target() {
    // The `g` of `f` is not settled: it might name `b.py:g`, which is inside `b.py`.
    let fake = FakeIndex::new(python(), &ACROSS_FILES);
    let p = places_all(&ACROSS_FILES, &fake);
    let r = reach_of(&p, "a.py:f", "b.py");
    assert_eq!(r.chain, None);
    assert_eq!(r.unsettled, 1);
    let name = at(&p, &ACROSS_FILES, "a.py", "g", 2);
    let why = Why::Unresolved;
    assert_eq!(r.named, [Unsettled { name, why }]);
    assert!(!r.complete);
}

/// `p.py` ends with a syntax error outside every definition; its `f` calls `a.py:g`.
const PARTIAL: [(&str, &str); 2] = [
    ("a.py", "def g():\n    pass\n\ndef h():\n    pass\n"),
    ("p.py", "from a import g\n\ndef f():\n    g()\n\nx = (\n"),
];

fn partial() -> Places {
    let fake = FakeIndex::new(python(), &PARTIAL).refer(At("p.py", "g", 2), "a.py:g");
    places_all(&PARTIAL, &fake)
}

#[test]
fn a_file_read_with_a_syntax_error_counts_as_not_read() {
    let p = partial();
    let flags: Vec<(&str, bool)> = p
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.partial))
        .collect();
    assert_eq!(flags, [("a.py", false), ("p.py", true)]);
    // `users`: inside the path, it is not read; outside, it does not count.
    let l = users_of(&p, "a.py:g");
    assert_eq!(addresses(&p, &l.answer), ["p.py:f"]);
    assert!(l.remainder.is_empty());
    assert_eq!(l.files_not_read, 1);
    assert!(!l.complete);
    let l = users_within(&p, "a.py:g", &|path| path == "a.py");
    assert_eq!(l.files_not_read, 0);
    assert!(l.complete);
    // `uses` of a definition in it.
    let l = uses_of(&p, "p.py:f");
    assert_eq!(addresses(&p, &l.answer), ["a.py:g"]);
    assert!(l.remainder.is_empty());
    assert_eq!(l.files_not_read, 1);
    assert!(!l.complete);
    let l = uses_of(&p, "a.py:g");
    assert_eq!(l.files_not_read, 0);
    assert!(l.complete);
    // A "no" through it.
    let r = reach_of(&p, "p.py:f", "a.py:h");
    assert_eq!(r.chain, None);
    assert_eq!(r.unsettled, 0);
    assert_eq!(r.files_not_read, 1);
    assert!(!r.complete);
    // A "no" that does not reach it, and a chain through it, are complete.
    let r = reach_of(&p, "a.py:g", "a.py:h");
    assert_eq!(r.files_not_read, 0);
    assert!(r.complete);
    let r = reach_of(&p, "p.py:f", "a.py:g");
    assert!(r.chain.is_some());
    assert_eq!(r.files_not_read, 0);
    assert!(r.complete);
}

#[test]
fn ordinals_are_removed_wherever_they_are() {
    assert_eq!(without_ordinals("a.x:C#2.f#3"), "a.x:C.f");
    // A `#` with no digit after it is kept.
    assert_eq!(without_ordinals("a#b.x:f#"), "a#b.x:f#");
}
