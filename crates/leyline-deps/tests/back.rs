//! The walk back along a table's uses: what a set of edited definitions reaches, from
//! the table of small Python sources and an index made by `FakeIndex`.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{Back, DefId, Places, reached_back, walk_back};

use common::{def_id, places_all, python};

const A: &str = "def f():\n    pass\n";
const B: &str = "from a import f\n\ndef g():\n    return f()\n";
const C: &str = "from b import g\n\ndef h():\n    return g()\n";
const D: &str = "def k():\n    pass\n";

/// `g` calls `f`, `h` calls `g`, `k` calls nothing.
fn chain() -> [(&'static str, &'static str); 4] {
    [("a.py", A), ("b.py", B), ("c.py", C), ("d.py", D)]
}

fn chain_index(tree: &[(&str, &str)]) -> FakeIndex {
    FakeIndex::new(python(), tree)
        .refer(At("b.py", "f", 2), "a.py:f")
        .refer(At("c.py", "g", 2), "b.py:g")
}

fn ids(p: &Places, addresses: &[&str]) -> Vec<DefId> {
    addresses.iter().map(|a| def_id(p, a)).collect()
}

fn back(p: &Places, causes: &[&str], unknown: &[&str], gone: &[&str]) -> Back {
    walk_back(p, &ids(p, causes), &ids(p, unknown), &ids(p, gone))
}

/// Definitions under a cause, each with whether it uses the cause itself and the
/// definition before it.
type Under<'a> = &'a [(&'a str, bool, &'a str)];

/// A whole `Back`: each cause with the definitions under it.
fn expect(p: &Places, under: &[(&str, Under)], apart: &[&str]) -> Back {
    Back {
        under: under
            .iter()
            .map(|(cause, found)| {
                let found = found.iter().map(|(a, d, _)| (def_id(p, a), *d)).collect();
                (def_id(p, cause), found)
            })
            .collect::<BTreeMap<_, _>>(),
        through: under
            .iter()
            .map(|(cause, found)| {
                let before = found
                    .iter()
                    .map(|(a, _, b)| (def_id(p, a), def_id(p, b)))
                    .collect();
                (def_id(p, cause), before)
            })
            .collect(),
        apart: ids(p, apart),
    }
}

#[test]
fn users_at_any_remove_are_under_the_cause() {
    let tree = chain();
    let p = places_all(&tree, &chain_index(&tree));
    assert_eq!(
        back(&p, &["a.py:f"], &[], &[]),
        expect(
            &p,
            &[(
                "a.py:f",
                &[("b.py:g", true, "a.py:f"), ("c.py:h", false, "b.py:g")]
            )],
            &[]
        )
    );
}

#[test]
fn the_walk_stops_at_another_cause() {
    let tree = chain();
    let p = places_all(&tree, &chain_index(&tree));
    assert_eq!(
        back(&p, &["a.py:f", "b.py:g"], &[], &[]),
        expect(&p, &[("b.py:g", &[("c.py:h", true, "b.py:g")])], &[])
    );
}

#[test]
fn what_is_reached_only_through_an_unknown_is_apart() {
    let tree = chain();
    let p = places_all(&tree, &chain_index(&tree));
    assert_eq!(
        back(&p, &["a.py:f"], &["b.py:g"], &[]),
        expect(&p, &[], &["c.py:h"])
    );
}

#[test]
fn one_reached_both_ways_is_under_the_cause_only() {
    let e = "from a import f\nfrom b import g\n\ndef m():\n    f()\n    g()\n";
    let tree = [("a.py", A), ("b.py", B), ("c.py", C), ("e.py", e)];
    let fake = chain_index(&tree)
        .refer(At("e.py", "f", 2), "a.py:f")
        .refer(At("e.py", "g", 2), "b.py:g");
    let p = places_all(&tree, &fake);
    assert_eq!(
        back(&p, &["a.py:f"], &["b.py:g"], &[]),
        expect(
            &p,
            &[("a.py:f", &[("e.py:m", true, "a.py:f")])],
            &["c.py:h"]
        )
    );
}

#[test]
fn a_removed_definition_is_walked_from_by_no_one() {
    let tree = chain();
    let p = places_all(&tree, &chain_index(&tree));
    assert_eq!(
        back(&p, &["a.py:f"], &[], &["b.py:g"]),
        expect(&p, &[], &[])
    );
}

#[test]
fn two_that_use_each_other_end_the_walk() {
    let a = "from b import g\n\ndef f():\n    g()\n";
    let tree = [("a.py", a), ("b.py", B), ("c.py", C)];
    let fake = chain_index(&tree).refer(At("a.py", "g", 2), "b.py:g");
    let p = places_all(&tree, &fake);
    assert_eq!(
        back(&p, &["a.py:f"], &[], &[]),
        expect(
            &p,
            &[(
                "a.py:f",
                &[("b.py:g", true, "a.py:f"), ("c.py:h", false, "b.py:g")]
            )],
            &[]
        )
    );
}

#[test]
fn a_module_is_listed_and_not_walked_from() {
    let c = "from b import g\n\ndef h():\n    return g()\n\ng()\n";
    let e = "def n():\n    return c\n";
    let tree = [("a.py", A), ("b.py", B), ("c.py", c), ("e.py", e)];
    let fake = chain_index(&tree)
        .refer(At("c.py", "g", 3), "b.py:g")
        .refer(At("e.py", "c", 1), "c.py");
    let p = places_all(&tree, &fake);
    assert_eq!(
        back(&p, &["b.py:g"], &[], &[]),
        expect(
            &p,
            &[(
                "b.py:g",
                &[("c.py", true, "b.py:g"), ("c.py:h", true, "b.py:g")]
            )],
            &[]
        )
    );
}

#[test]
fn a_module_is_no_cause() {
    let tree = chain();
    let p = places_all(&tree, &chain_index(&tree));
    assert_eq!(back(&p, &["b.py"], &[], &[]), expect(&p, &[], &[]));
}

#[test]
fn an_unresolved_name_is_no_edge() {
    let tree = chain();
    let fake = FakeIndex::new(python(), &tree).refer(At("b.py", "f", 2), "a.py:f");
    let p = places_all(&tree, &fake);
    assert_eq!(back(&p, &["b.py:g"], &[], &[]), expect(&p, &[], &[]));
}

#[test]
fn many_unknowns_give_what_each_alone_gives_together() {
    // `g` and `k` are unknown. `h` uses `g` only, `n` uses `k` only, `m` uses both, `q`
    // uses `m`; `p` uses `k` and the cause `f`.
    let e = "from b import g\nfrom d import k\n\ndef m():\n    g()\n    k()\n";
    let n = "from d import k\n\ndef n():\n    k()\n";
    let p = "from a import f\nfrom d import k\n\ndef p():\n    f()\n    k()\n";
    let q = "from e import m\n\ndef q():\n    m()\n";
    let tree = [
        ("a.py", A),
        ("b.py", B),
        ("c.py", C),
        ("d.py", D),
        ("e.py", e),
        ("n.py", n),
        ("p.py", p),
        ("q.py", q),
    ];
    let fake = chain_index(&tree)
        .refer(At("e.py", "g", 2), "b.py:g")
        .refer(At("e.py", "k", 2), "d.py:k")
        .refer(At("n.py", "k", 2), "d.py:k")
        .refer(At("p.py", "f", 2), "a.py:f")
        .refer(At("p.py", "k", 2), "d.py:k")
        .refer(At("q.py", "m", 2), "e.py:m");
    let places = places_all(&tree, &fake);
    let both = back(&places, &["a.py:f"], &["b.py:g", "d.py:k"], &[]);
    let expected = expect(
        &places,
        &[("a.py:f", &[("p.py:p", true, "a.py:f")])],
        &["c.py:h", "e.py:m", "n.py:n", "q.py:q"],
    );
    assert_eq!(both, expected);
}

fn reached(p: &Places, starts: &[&str], barred: &[&str]) -> BTreeSet<DefId> {
    reached_back(p, &ids(p, starts), &ids(p, barred))
}

fn set(p: &Places, addresses: &[&str]) -> BTreeSet<DefId> {
    ids(p, addresses).into_iter().collect()
}

#[test]
fn reached_back_gives_the_users_at_any_remove() {
    let tree = chain();
    let p = places_all(&tree, &chain_index(&tree));
    assert_eq!(
        reached(&p, &["a.py:f"], &[]),
        set(&p, &["b.py:g", "c.py:h"])
    );
}

#[test]
fn reached_back_stops_at_a_barred_definition() {
    let tree = chain();
    let p = places_all(&tree, &chain_index(&tree));
    assert_eq!(reached(&p, &["a.py:f"], &["b.py:g"]), set(&p, &[]));
}

#[test]
fn reached_back_reaches_a_start_another_start_uses_unless_it_is_barred() {
    let tree = chain();
    let p = places_all(&tree, &chain_index(&tree));
    let starts = ["a.py:f", "b.py:g"];
    assert_eq!(reached(&p, &starts, &[]), set(&p, &["b.py:g", "c.py:h"]));
    assert_eq!(reached(&p, &starts, &["b.py:g"]), set(&p, &["c.py:h"]));
}

#[test]
fn reached_back_lists_a_module_and_walks_from_none() {
    let c = "from b import g\n\ndef h():\n    return g()\n\ng()\n";
    let e = "def n():\n    return c\n";
    let tree = [("a.py", A), ("b.py", B), ("c.py", c), ("e.py", e)];
    let fake = chain_index(&tree)
        .refer(At("c.py", "g", 3), "b.py:g")
        .refer(At("e.py", "c", 1), "c.py");
    let p = places_all(&tree, &fake);
    assert_eq!(reached(&p, &["b.py:g"], &[]), set(&p, &["c.py", "c.py:h"]));
    assert_eq!(reached(&p, &["c.py"], &[]), set(&p, &[]));
}

#[test]
fn reached_back_is_what_walk_back_reaches_from_unknown() {
    // The fixture of `many_unknowns_give_what_each_alone_gives_together`, with no cause.
    let e = "from b import g\nfrom d import k\n\ndef m():\n    g()\n    k()\n";
    let n = "from d import k\n\ndef n():\n    k()\n";
    let q = "from e import m\n\ndef q():\n    m()\n";
    let tree = [
        ("a.py", A),
        ("b.py", B),
        ("c.py", C),
        ("d.py", D),
        ("e.py", e),
        ("n.py", n),
        ("q.py", q),
    ];
    let fake = chain_index(&tree)
        .refer(At("e.py", "g", 2), "b.py:g")
        .refer(At("e.py", "k", 2), "d.py:k")
        .refer(At("n.py", "k", 2), "d.py:k")
        .refer(At("q.py", "m", 2), "e.py:m");
    let p = places_all(&tree, &fake);
    let unknown = ["b.py:g", "d.py:k"];
    let apart: BTreeSet<DefId> = back(&p, &[], &unknown, &[]).apart.into_iter().collect();
    assert_eq!(reached(&p, &unknown, &unknown), apart);
}

/// The tree "Chains": `m1`, `m2` and `q` call `c`, `top` calls `m1` and `m2`, `p` calls
/// `q` and `q` calls `p`.
const CHAINS: &str = "\
def c():
    return 1

def m1():
    return c()

def m2():
    return c()

def top():
    return m1() + m2()

def p():
    return q()

def q():
    return p() + c()
";

/// The index of a tree with "Chains" as `c.py`: each call of `c`, `m1`, `m2`, `p` and `q`
/// refers to it. The first leaf of a name is its own definition, but for `q`, which `p`
/// calls before it is defined.
fn chains_index(tree: &[(&str, &str)]) -> FakeIndex {
    FakeIndex::new(python(), tree)
        .refer(At("c.py", "c", 2), "c.py:c")
        .refer(At("c.py", "c", 3), "c.py:c")
        .refer(At("c.py", "m1", 2), "c.py:m1")
        .refer(At("c.py", "m2", 2), "c.py:m2")
        .refer(At("c.py", "q", 1), "c.py:q")
        .refer(At("c.py", "p", 2), "c.py:p")
        .refer(At("c.py", "c", 4), "c.py:c")
}

#[test]
fn the_walk_back_keeps_the_definition_before() {
    let tree = [("c.py", CHAINS)];
    let p = places_all(&tree, &chains_index(&tree));
    let found = back(&p, &["c.py:c"], &[], &[]);
    let c = def_id(&p, "c.py:c");
    let expected: BTreeMap<DefId, DefId> = [
        ("c.py:m1", "c.py:c"),
        ("c.py:m2", "c.py:c"),
        ("c.py:q", "c.py:c"),
        ("c.py:top", "c.py:m1"),
        ("c.py:p", "c.py:q"),
    ]
    .iter()
    .map(|(d, before)| (def_id(&p, d), def_id(&p, before)))
    .collect();
    assert_eq!(found.through, BTreeMap::from([(c, expected)]));
}

#[test]
fn the_keys_of_through_are_the_definitions_found() {
    let tree = [("c.py", CHAINS)];
    let p = places_all(&tree, &chains_index(&tree));
    let found = back(&p, &["c.py:c"], &[], &[]);
    assert!(!found.under.is_empty());
    assert!(found.through.keys().eq(found.under.keys()));
    for (cause, under) in &found.under {
        let listed: BTreeSet<DefId> = under.iter().map(|(d, _)| *d).collect();
        let keys: BTreeSet<DefId> = found.through[cause].keys().copied().collect();
        assert_eq!(keys, listed);
    }
}

#[test]
fn a_module_is_before_nothing() {
    // `c.py` calls `c` at its top level, so the module is under `c` at step 1 beside `m1`.
    // `n` refers to the module only; `r` uses the module and `m1`, and the module's
    // address is the smaller.
    let c = format!("{CHAINS}\nc()\n");
    let e = "def n():\n    return c\n\n\ndef r():\n    return c.m1()\n";
    let tree = [("c.py", c.as_str()), ("e.py", e)];
    let fake = chains_index(&tree)
        .refer(At("c.py", "c", 5), "c.py:c")
        .refer(At("e.py", "c", 1), "c.py")
        .refer(At("e.py", "c", 2), "c.py")
        .refer(At("e.py", "m1", 1), "c.py:m1");
    let p = places_all(&tree, &fake);
    let found = back(&p, &["c.py:c"], &[], &[]);
    let (cause, module) = (def_id(&p, "c.py:c"), def_id(&p, "c.py"));
    let through = &found.through[&cause];
    assert_eq!(through.get(&module), Some(&cause));
    assert_eq!(
        through.get(&def_id(&p, "e.py:r")),
        Some(&def_id(&p, "c.py:m1"))
    );
    assert!(!through.values().any(|&before| before == module));
    assert!(!through.contains_key(&def_id(&p, "e.py:n")));
}

/// "Tie": `y` and `x` both call `c`, and `t` calls both. `y` comes first in the file, so
/// it has the smaller id; `x` has the smaller address.
const TIE: &str = "\
def c():
    return 1

def y():
    return c()

def x():
    return c()

def t():
    return y() + x()
";

#[test]
fn of_two_before_at_one_step_the_smaller_address_is_kept() {
    let tree = [("t.py", TIE)];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("t.py", "c", 2), "t.py:c")
        .refer(At("t.py", "c", 3), "t.py:c")
        .refer(At("t.py", "y", 2), "t.py:y")
        .refer(At("t.py", "x", 2), "t.py:x");
    let p = places_all(&tree, &fake);
    let (x, y) = (def_id(&p, "t.py:x"), def_id(&p, "t.py:y"));
    assert!(y < x, "the fixture is as meant: y has the smaller id");
    let found = back(&p, &["t.py:c"], &[], &[]);
    let c = def_id(&p, "t.py:c");
    // `t` is reached at step 2 through `y` and `x`, both at step 1: `x`, the smaller
    // address, is kept, not `y`, the smaller id.
    let expected = BTreeMap::from([(x, c), (y, c), (def_id(&p, "t.py:t"), x)]);
    assert_eq!(found.through, BTreeMap::from([(c, expected)]));
}
