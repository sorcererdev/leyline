//! The lines between definitions that a table of names gives, counted by the kind of
//! each name, and the names that were not followed.

mod common;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{
    Counts, DefId, Line, NotCovered, Places, Settled, lines, users, walk_back,
};

use common::{def_id, graph_and_places, places_all, python};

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

const C: &str = "def c():\n    return 1\n\n\
                 def m1():\n    return c()\n\n\
                 def m2():\n    return c()\n\n\
                 def top():\n    return m1() + m2()\n\n\
                 def p():\n    return q()\n\n\
                 def q():\n    return p() + c()\n";

/// The tree "Chains": one file of definitions that call each other, `p` and `q` each
/// other. The first leaf `q` is the call in `p`, which comes before `def q`.
fn chains() -> ([(&'static str, &'static str); 1], FakeIndex) {
    let tree = [("c.py", C)];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("c.py", "c", 2), "c.py:c")
        .refer(At("c.py", "c", 3), "c.py:c")
        .refer(At("c.py", "m1", 2), "c.py:m1")
        .refer(At("c.py", "m2", 2), "c.py:m2")
        .refer(At("c.py", "q", 1), "c.py:q")
        .refer(At("c.py", "p", 2), "c.py:p")
        .refer(At("c.py", "c", 4), "c.py:c");
    (tree, fake)
}

/// `(from, to, call, inherits, other, import, implied)`, by address.
type Row = (&'static str, &'static str, u32, u32, u32, u32, u32);

fn rows(p: &Places, lines: &[Line]) -> Vec<(String, String, Counts, u32)> {
    let address = |d: DefId| p.defs[d as usize].address.clone();
    lines
        .iter()
        .map(|l| (address(l.from), address(l.to), l.counts, l.implied))
        .collect()
}

fn expected(rows: &[Row]) -> Vec<(String, String, Counts, u32)> {
    rows.iter()
        .map(|&(from, to, call, inherits, other, import, implied)| {
            let counts = Counts {
                call,
                inherits,
                other,
                import,
            };
            (from.to_string(), to.to_string(), counts, implied)
        })
        .collect()
}

#[test]
fn the_small_tree_gives_these_lines() {
    let (tree, fake) = kinds();
    let p = places_all(&tree, &fake);
    let got = lines(&p);
    let mut want = expected(&[
        ("b.py", "a.py", 0, 0, 0, 1, 0),
        ("b.py", "a.py:Base", 0, 0, 0, 1, 0),
        ("b.py", "a.py:f", 0, 0, 0, 1, 0),
        ("b.py:Sub", "a.py:Base", 0, 1, 0, 0, 0),
        ("b.py:Sub", "a.py:Base.__init__", 0, 0, 0, 0, 1),
        ("b.py:Sub.run", "a.py:f", 1, 0, 1, 0, 0),
        ("b.py:make", "a.py:Base", 1, 0, 0, 0, 0),
        ("b.py:make", "a.py:Base.__init__", 0, 0, 0, 0, 1),
    ]);
    let mut seen = rows(&p, &got.lines);
    // The order is by id, not by address: compare as sets of whole lines.
    seen.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    want.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    assert_eq!(seen, want);
    // Every line is by `from`, then `to`.
    let keys: Vec<_> = got.lines.iter().map(|l| (l.from, l.to)).collect();
    assert!(keys.windows(2).all(|w| w[0] < w[1]), "{keys:?}");
    let run = got
        .lines
        .iter()
        .find(|l| p.defs[l.from as usize].address == "b.py:Sub.run")
        .unwrap();
    assert_eq!(run.counts.uses(), 2);
}

#[test]
fn a_name_not_followed_is_counted_on_its_definition() {
    let (tree, fake) = kinds();
    let p = places_all(&tree, &fake);
    assert_eq!(lines(&p).unfollowed, [(def_id(&p, "b.py:make"), 1)]);
}

#[test]
fn a_definition_that_names_itself_has_no_line_to_itself() {
    let tree = [("m.py", "def f(n):\n    return f(n - 1)\n")];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "f", 2), "m.py:f")
        .local(At("m.py", "n", 1), 1)
        .local(At("m.py", "n", 2), 1);
    let p = places_all(&tree, &fake);
    assert!(
        p.names
            .iter()
            .any(|n| n.what == Settled::Defs(vec![def_id(&p, "m.py:f")]))
    );
    let got = lines(&p);
    assert!(got.lines.iter().all(|l| l.from != l.to), "{got:?}");
    assert!(got.lines.is_empty(), "{got:?}");
}

/// A property in two parts: the getter `C.host` calls `fmt`, the setter `C.host#2` calls
/// `check`, and the setter's decorator `@host.setter` names both parts.
fn property() -> ([(&'static str, &'static str); 1], FakeIndex) {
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
    (tree, fake)
}

#[test]
fn a_step_between_two_parts_of_one_definition_is_no_line() {
    let (tree, fake) = property();
    let p = places_all(&tree, &fake);
    let (getter, setter) = (def_id(&p, "m.py:C.host"), def_id(&p, "m.py:C.host#2"));
    // The getter edited: the setter, whose decorator names it, is listed under it, and
    // the getter is what it was reached through.
    let back = walk_back(&p, &[getter], &[], &[]);
    assert_eq!(back.under[&getter], [(setter, true)], "{back:?}");
    assert_eq!(back.through[&getter][&setter], getter, "{back:?}");
    // That step is no line: there is none between the two parts, either way round.
    let got = lines(&p);
    let between = |x: DefId, y: DefId| got.lines.iter().any(|l| l.from == x && l.to == y);
    assert!(!between(setter, getter), "{got:?}");
    assert!(!between(getter, setter), "{got:?}");
}

#[test]
fn the_two_parts_of_one_definition_have_no_line_between_them() {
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
    // The setter's decorator names both parts.
    let both = p
        .names
        .iter()
        .any(|n| matches!(&n.what, Settled::Defs(ids) if ids.len() == 2));
    assert!(both, "the decorator names both parts");
    let got = rows(&p, &lines(&p).lines);
    let pairs: Vec<(&str, &str)> = got.iter().map(|r| (r.0.as_str(), r.1.as_str())).collect();
    assert_eq!(
        pairs,
        [("m.py:C.host", "m.py:fmt"), ("m.py:C.host#2", "m.py:check")]
    );
}

#[test]
fn a_file_the_indexer_was_not_shown_has_no_lines_and_nothing_unfollowed() {
    let (tree, fake) = kinds();
    let why = NotCovered {
        path: "b.py".to_string(),
        why: "too large".to_string(),
    };
    let p = graph_and_places(&tree, &fake, &["a.py", "b.py"], &[why], &[]).1;
    let got = lines(&p);
    assert!(got.lines.is_empty(), "{got:?}");
    assert!(got.unfollowed.is_empty(), "{got:?}");
}

#[test]
fn lines_agree_with_users() {
    let (kinds_tree, kinds_fake) = kinds();
    let (chains_tree, chains_fake) = chains();
    let tables = [
        places_all(&kinds_tree, &kinds_fake),
        places_all(&chains_tree, &chains_fake),
    ];
    let mut checked = 0;
    for p in &tables {
        let got = lines(p);
        for d in 0..p.defs.len() as DefId {
            let l = users(p, &[d], &|_| true);
            let into: Vec<&Line> = got.lines.iter().filter(|l| l.to == d).collect();
            let mut uses: Vec<DefId> = into
                .iter()
                .filter(|l| l.counts.uses() > 0)
                .map(|l| l.from)
                .collect();
            let mut implied: Vec<DefId> = into
                .iter()
                .filter(|l| l.implied > 0 && l.counts.uses() == 0)
                .map(|l| l.from)
                .collect();
            uses.sort_unstable();
            implied.sort_unstable();
            let answer: Vec<DefId> = l.answer.iter().copied().filter(|&a| a != d).collect();
            let name = &p.defs[d as usize].address;
            assert_eq!(uses, answer, "users of {name}");
            assert_eq!(implied, l.implied, "implied users of {name}");
            checked += usize::from(!uses.is_empty() || !implied.is_empty());
        }
    }
    // By hand, the definitions with a user or an implied user. "Kinds": `Base` (`Sub`,
    // `make`), `Base.__init__` (implied in both) and `f` (`Sub.run`); `a.py` has only an
    // import. "Chains": `c` (`m1`, `m2`, `q`), `m1` and `m2` (`top`), `p` (`q`) and `q`
    // (`p`). Three and five.
    assert_eq!(checked, 8);
}
