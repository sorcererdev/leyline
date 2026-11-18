//! What a module exports (star re-exports design, 6.1), seen through `graph`: a user
//! file writes `pkg.<name>`, the index has nothing at the name, and the lookup in the
//! package is what answers.

mod common;

use montjoie_deps::testing::{At, FakeIndex};
use montjoie_deps::{DefId, Graph, Use, graph};

use common::{parse_read, positions_of, python, rules, tree_files};

/// The user file: it imports the package and writes `pkg.<name>` in `t`.
const USER: &str = "t.py";

fn user(name: &str) -> String {
    format!("import pkg\n\n\ndef t():\n    return pkg.{name}\n")
}

/// The graph of `tree`, the files of `read` parsed, with what `fake` says about all of
/// `tree`.
fn graph_of(tree: &[(&str, &str)], fake: &FakeIndex, read: &[&str]) -> Graph {
    let positions = positions_of(&fake.index(), tree);
    let parsed = parse_read(tree, read);
    graph(&tree_files(&parsed), &positions, rules()).expect("unlimited")
}

/// The package `files` and the user file writing `pkg.<written>`, indexed by `index`
/// over the package (the user's `pkg` is the package's module, its other names have
/// nothing); every file is read unless `unread` names it.
fn through_pkg(
    files: &[(&str, &str)],
    written: &str,
    index: impl FnOnce(FakeIndex) -> FakeIndex,
    unread: &[&str],
) -> Looked {
    let source = user(written);
    let mut tree: Vec<(&str, &str)> = files.to_vec();
    tree.push((USER, &source));
    let fake = index(FakeIndex::new(python(), &tree).refer(At(USER, "pkg", 2), "pkg/__init__.py"));
    let read: Vec<&str> = tree
        .iter()
        .map(|(p, _)| *p)
        .filter(|p| !unread.contains(p))
        .collect();
    let g = graph_of(&tree, &fake, &read);
    let t = g.id("t.py:t").expect("t");
    let start = source.find("pkg.").expect("written") + 4;
    let uses = g.names[t as usize]
        .written
        .iter()
        .filter(|(r, _)| r.start >= start)
        .map(|(r, u)| (source[r.clone()].to_string(), u.clone()))
        .collect();
    Looked { g, t, uses }
}

/// A graph and what the names `t` writes after `pkg.` are.
struct Looked {
    g: Graph,
    t: DefId,
    uses: Vec<(String, Use)>,
}

impl Looked {
    /// The targets of the name written `text` by address; empty for a name that is not
    /// a reference to definitions.
    fn targets(&self, text: &str) -> Vec<String> {
        let (_, u) = self
            .uses
            .iter()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("no name {text}: {:?}", self.uses));
        match u {
            Use::Defs(ids) => ids
                .iter()
                .map(|&d| self.g.defs[d as usize].address.clone())
                .collect(),
            _ => Vec::new(),
        }
    }

    fn use_of(&self, text: &str) -> &Use {
        &self
            .uses
            .iter()
            .find(|(t, _)| t == text)
            .unwrap_or_else(|| panic!("no name {text}"))
            .1
    }

    fn recovered(&self) -> u32 {
        self.g.names[self.t as usize].recovered
    }
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

const AB: &str = "def alpha():\n    pass\n\n\ndef beta():\n    pass\n";
const BETA: &str = "def beta():\n    pass\n";

#[test]
fn a_definition_of_the_module() {
    let l = through_pkg(&[("pkg/__init__.py", BETA)], "beta", |f| f, &[]);
    assert_eq!(l.targets("beta"), strings(&["pkg/__init__.py:beta"]));
    assert_eq!(l.recovered(), 1);
    assert_eq!(l.g.recovered, 1);
}

#[test]
fn a_name_imported_by_name() {
    let files = [
        ("pkg/__init__.py", "from ._c import explicit\n"),
        ("pkg/_c.py", "def explicit():\n    pass\n"),
    ];
    let l = through_pkg(
        &files,
        "explicit",
        |f| f.refer(At("pkg/__init__.py", "explicit", 1), "pkg/_c.py:explicit"),
        &[],
    );
    assert_eq!(l.targets("explicit"), strings(&["pkg/_c.py:explicit"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn an_alias() {
    let files = [
        ("pkg/__init__.py", "from ._c import explicit as shown\n"),
        ("pkg/_c.py", "def explicit():\n    pass\n"),
    ];
    let l = through_pkg(
        &files,
        "shown",
        |f| {
            f.refer_text(
                "pkg/__init__.py",
                "explicit as shown",
                1,
                "pkg/_c.py:explicit",
            )
        },
        &[],
    );
    assert_eq!(l.targets("shown"), strings(&["pkg/_c.py:explicit"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn a_star_import() {
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        ("pkg/_a.py", AB),
    ];
    let l = through_pkg(
        &files,
        "beta",
        |f| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py"),
        &[],
    );
    assert_eq!(l.targets("beta"), strings(&["pkg/_a.py:beta"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn a_chain_of_two_star_imports() {
    let files = [
        ("pkg/__init__.py", "from .sub import *\n"),
        ("pkg/sub/__init__.py", "from .deep import *\n"),
        ("pkg/sub/deep.py", "def eta():\n    pass\n"),
    ];
    let l = through_pkg(
        &files,
        "eta",
        |f| {
            f.refer_text("pkg/__init__.py", ".sub", 1, "pkg/sub/__init__.py")
                .refer_text("pkg/sub/__init__.py", ".deep", 1, "pkg/sub/deep.py")
        },
        &[],
    );
    assert_eq!(l.targets("eta"), strings(&["pkg/sub/deep.py:eta"]));
    assert_eq!(l.recovered(), 1);
}

/// `pkg` star-imports `_a` then `_b`; both define `alpha` and `beta`.
fn two_stars(init: &str) -> [(&str, &str); 3] {
    [
        ("pkg/__init__.py", init),
        ("pkg/_a.py", AB),
        ("pkg/_b.py", AB),
    ]
}

fn index_two_stars(f: FakeIndex) -> FakeIndex {
    f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
        .refer_text("pkg/__init__.py", "._b", 1, "pkg/_b.py")
}

#[test]
fn of_two_star_imports_the_later_wins() {
    let files = two_stars("from ._a import *\nfrom ._b import *\n");
    let l = through_pkg(&files, "beta", index_two_stars, &[]);
    assert_eq!(l.targets("beta"), strings(&["pkg/_b.py:beta"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn a_definition_after_a_star_import_wins() {
    let files = two_stars("from ._a import *\nfrom ._b import *\n\n\ndef beta():\n    pass\n");
    let l = through_pkg(&files, "beta", index_two_stars, &[]);
    assert_eq!(l.targets("beta"), strings(&["pkg/__init__.py:beta"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn a_star_import_after_a_definition_wins_if_it_has_the_name() {
    let init = "def beta():\n    pass\n\n\ndef gamma():\n    pass\n\n\nfrom ._a import *\n";
    let files = [("pkg/__init__.py", init), ("pkg/_a.py", AB)];
    let index = |f: FakeIndex| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py");
    let l = through_pkg(&files, "beta", index, &[]);
    assert_eq!(l.targets("beta"), strings(&["pkg/_a.py:beta"]));
    let l = through_pkg(&files, "gamma", index, &[]);
    assert_eq!(l.targets("gamma"), strings(&["pkg/__init__.py:gamma"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn an_import_that_binds_the_name_ends_the_walk() {
    let files = [
        (
            "pkg/__init__.py",
            "from ._a import *\nfrom ._x import beta\n",
        ),
        ("pkg/_a.py", AB),
        ("pkg/_x.py", "def other():\n    pass\n"),
    ];
    // The index says the imported `beta` is `other`: not trusted.
    let l = through_pkg(
        &files,
        "beta",
        |f| {
            f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
                .refer(At("pkg/__init__.py", "beta", 1), "pkg/_x.py:other")
        },
        &[],
    );
    assert_eq!(l.use_of("beta"), &Use::Unresolved);
    assert_eq!(l.recovered(), 0);
    assert_eq!(l.g.names[l.t as usize].unresolved, 1);
}

/// Three modules: `a` and `b` star-import each other, `c` star-imports itself; and a
/// user file writing `exprs` in that order.
fn cycle(exprs: &[&str]) -> (Graph, Vec<(String, Vec<String>)>) {
    let user = format!(
        "import a\nimport b\nimport c\n\n\ndef t():\n    return {}\n",
        exprs.join(", ")
    );
    let tree = [
        ("a.py", "from b import *\n\n\ndef alpha():\n    pass\n"),
        ("b.py", "from a import *\n\n\ndef beta():\n    pass\n"),
        ("c.py", "from c import *\n\n\ndef gamma():\n    pass\n"),
        ("u.py", user.as_str()),
    ];
    let mut fake = FakeIndex::new(python(), &tree)
        .refer(At("a.py", "b", 1), "b.py")
        .refer(At("b.py", "a", 1), "a.py")
        .refer(At("c.py", "c", 1), "c.py");
    for m in ["a", "b", "c"] {
        let n = exprs.iter().filter(|e| e.starts_with(m)).count();
        for k in 0..n {
            fake = fake.refer(At("u.py", m, k + 2), &format!("{m}.py"));
        }
    }
    let g = graph_of(&tree, &fake, &["a.py", "b.py", "c.py", "u.py"]);
    let t = g.id("u.py:t").expect("t");
    let names = &g.names[t as usize].written;
    let mut answers = Vec::new();
    for e in exprs {
        let (m, name) = e.split_once('.').expect("dotted");
        let start = user.find(e).expect("written") + m.len() + 1;
        let (_, u) = names
            .iter()
            .find(|(r, _)| r.start == start && &user[r.clone()] == name)
            .expect("the name");
        let targets = match u {
            Use::Defs(ids) => ids
                .iter()
                .map(|&d| g.defs[d as usize].address.clone())
                .collect(),
            _ => Vec::new(),
        };
        answers.push((e.to_string(), targets));
    }
    answers.sort();
    (g, answers)
}

#[test]
fn a_cycle_of_star_imports_ends() {
    let forward = [
        "a.beta",
        "a.alpha",
        "a.nothing",
        "b.alpha",
        "b.beta",
        "b.nothing",
        "c.gamma",
        "c.nothing",
    ];
    let mut backward = forward;
    backward.reverse();
    let (_, one) = cycle(&forward);
    let (_, other) = cycle(&backward);
    assert_eq!(one, other);
    let expected: Vec<(String, Vec<String>)> = [
        ("a.alpha", vec!["a.py:alpha"]),
        ("a.beta", vec!["b.py:beta"]),
        ("a.nothing", vec![]),
        ("b.alpha", vec!["a.py:alpha"]),
        ("b.beta", vec!["b.py:beta"]),
        ("b.nothing", vec![]),
        ("c.gamma", vec!["c.py:gamma"]),
        ("c.nothing", vec![]),
    ]
    .into_iter()
    .map(|(e, t)| (e.to_string(), strings(&t)))
    .collect();
    assert_eq!(one, expected);
}

#[test]
fn a_name_the_module_does_not_export() {
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        ("pkg/_a.py", AB),
    ];
    let l = through_pkg(
        &files,
        "gamma",
        |f| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py"),
        &[],
    );
    assert_eq!(l.use_of("gamma"), &Use::Unresolved);
    assert_eq!(l.recovered(), 0);
}

#[test]
fn a_name_defined_twice_is_both() {
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        ("pkg/_a.py", "def beta():\n    pass\n\n\nbeta = 2\n"),
    ];
    let l = through_pkg(
        &files,
        "beta",
        |f| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py"),
        &[],
    );
    assert_eq!(
        l.targets("beta"),
        strings(&["pkg/_a.py:beta", "pkg/_a.py:beta#2"])
    );
    assert_eq!(l.recovered(), 1);
}

#[test]
fn a_class_brings_its_implied_members() {
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        (
            "pkg/_a.py",
            "class Gamma:\n    def __init__(self):\n        pass\n\n    def run(self):\n        pass\n",
        ),
    ];
    let l = through_pkg(
        &files,
        "Gamma",
        |f| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py"),
        &[],
    );
    assert_eq!(
        l.targets("Gamma"),
        strings(&["pkg/_a.py:Gamma", "pkg/_a.py:Gamma.__init__"])
    );
    assert_eq!(l.recovered(), 1);
}

#[test]
fn a_module_exported_by_name() {
    let files = [
        ("pkg/__init__.py", "from . import sub\n"),
        ("pkg/sub/__init__.py", "def eta():\n    pass\n"),
    ];
    let l = through_pkg(
        &files,
        "sub.eta",
        |f| f.refer(At("pkg/__init__.py", "sub", 1), "pkg/sub/__init__.py"),
        &[],
    );
    assert_eq!(l.targets("sub"), strings(&["pkg/sub/__init__.py"]));
    assert_eq!(l.targets("eta"), strings(&["pkg/sub/__init__.py:eta"]));
    assert_eq!(l.recovered(), 2);
}

#[test]
fn a_chain_of_a_thousand() {
    const N: usize = 1000;
    let mut sources: Vec<(String, String)> = (0..N)
        .map(|i| (format!("m{i}.py"), format!("from m{} import *\n", i + 1)))
        .collect();
    sources.push((format!("m{N}.py"), "def deep():\n    pass\n".to_string()));
    sources.push((
        "u.py".to_string(),
        "import m0\n\n\ndef t():\n    return m0.deep\n".to_string(),
    ));
    let tree: Vec<(&str, &str)> = sources
        .iter()
        .map(|(p, s)| (p.as_str(), s.as_str()))
        .collect();
    let mut fake = FakeIndex::new(python(), &tree).refer(At("u.py", "m0", 2), "m0.py");
    for i in 0..N {
        let next = format!("m{}", i + 1);
        fake = fake.refer(At(&format!("m{i}.py"), &next, 1), &format!("{next}.py"));
    }
    let read: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    // On a thread with a small stack: the walk does not recurse once per module.
    let g = std::thread::scope(|s| {
        std::thread::Builder::new()
            .stack_size(256 * 1024)
            .spawn_scoped(s, || graph_of(&tree, &fake, &read))
            .expect("a thread")
            .join()
            .expect("the graph")
    });
    let t = g.id("u.py:t").expect("t") as usize;
    let deep = g.id(&format!("m{N}.py:deep")).expect("deep");
    assert_eq!(
        g.names[t].written.last().map(|(_, u)| u),
        Some(&Use::Defs(vec![deep]))
    );
    assert_eq!(g.names[t].recovered, 1);
}

#[test]
fn a_star_imported_module_not_among_the_files() {
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        ("pkg/_a.py", AB),
    ];
    let l = through_pkg(
        &files,
        "beta",
        |f| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py"),
        &["pkg/_a.py"],
    );
    assert_eq!(l.use_of("beta"), &Use::Unresolved);
    assert_eq!(l.recovered(), 0);
}

/// A cycle in which `b` defines `beta` before it star-imports `a`: asking `b.beta`
/// first walks into `a`, where `b` is skipped and `a` has no answer. That answer holds
/// only inside `b`'s lookup; `a.beta` asked on its own is `b`'s `beta`, whichever is
/// asked first.
#[test]
fn a_cycle_asked_from_inside_is_not_remembered_wrongly() {
    let answers = |exprs: [&str; 2]| {
        let user = format!(
            "import a\nimport b\n\n\ndef t():\n    return {}\n",
            exprs.join(", ")
        );
        let tree = [
            ("a.py", "from b import *\n"),
            ("b.py", "def beta(): pass\nfrom a import *\n"),
            ("u.py", user.as_str()),
        ];
        let fake = FakeIndex::new(python(), &tree)
            .refer(At("a.py", "b", 1), "b.py")
            .refer(At("b.py", "a", 1), "a.py")
            .refer(At("u.py", "a", 2), "a.py")
            .refer(At("u.py", "b", 2), "b.py");
        let g = graph_of(&tree, &fake, &["a.py", "b.py", "u.py"]);
        let t = g.id("u.py:t").expect("t") as usize;
        let mut found: Vec<(String, Vec<String>)> = g.names[t]
            .written
            .iter()
            .filter(|(r, _)| &user[r.clone()] == "beta")
            .map(|(r, u)| {
                let module = &user[r.start - 2..r.start - 1];
                let targets = match u {
                    Use::Defs(ids) => ids
                        .iter()
                        .map(|&d| g.defs[d as usize].address.clone())
                        .collect(),
                    _ => Vec::new(),
                };
                (format!("{module}.beta"), targets)
            })
            .collect();
        found.sort();
        found
    };
    let expected = vec![
        ("a.beta".to_string(), strings(&["b.py:beta"])),
        ("b.beta".to_string(), strings(&["b.py:beta"])),
    ];
    assert_eq!(answers(["b.beta", "a.beta"]), expected);
    assert_eq!(answers(["a.beta", "b.beta"]), expected);
}
