//! What a module exports (star re-exports design, 6.1), seen through `graph`: a user
//! file writes `pkg.<name>`, the index has nothing at the name, and the lookup in the
//! package is what answers.

mod common;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{DefId, Graph, Use, config_of, graph};
use sorcerer_leyline_lang::adapters::testing::ready;
use sorcerer_leyline_lang::{Budget, parse_file};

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
        // The index names a relative import's module without its levels.
        |f| f.module(At("pkg/__init__.py", "sub", 1), "sub"),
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

// The star-imported module (module-file design, 6.4): the statement's module, the
// index's definition asked only at a statement with no level.

#[test]
fn a_definition_at_the_module_name_of_a_star_import_is_not_its_module() {
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        ("pkg/_a.py", AB),
    ];
    let l = through_pkg(
        &files,
        "beta",
        |f| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py:alpha"),
        &[],
    );
    assert_eq!(l.targets("beta"), strings(&["pkg/_a.py:beta"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn nothing_at_the_module_name_of_a_star_import_is_the_module_it_spells() {
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        ("pkg/_a.py", AB),
    ];
    let l = through_pkg(&files, "beta", |f| f, &[]);
    assert_eq!(l.targets("beta"), strings(&["pkg/_a.py:beta"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn an_absolute_star_import_with_nothing_at_it_is_the_module_it_spells() {
    let files = [
        ("pkg/__init__.py", "from pkg._a import *\n"),
        ("pkg/_a.py", AB),
    ];
    let l = through_pkg(&files, "beta", |f| f, &[]);
    assert_eq!(l.targets("beta"), strings(&["pkg/_a.py:beta"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn two_modules_at_an_absolute_star_import_are_no_module() {
    let files = [
        ("pkg/__init__.py", "from pkg._a import *\n"),
        ("pkg/_a.py", AB),
        ("pkg/_b.py", AB),
    ];
    let l = through_pkg(
        &files,
        "beta",
        |f| {
            f.refer_text("pkg/__init__.py", "pkg._a", 1, "pkg/_a.py")
                .refer(At("pkg/__init__.py", "_a", 1), "pkg/_b.py")
        },
        &[],
    );
    assert_eq!(l.use_of("beta"), &Use::Unresolved);
    assert_eq!(l.recovered(), 0);
}

#[test]
fn two_modules_at_a_relative_star_import_are_the_statements_module() {
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        ("pkg/_a.py", AB),
        ("pkg/_b.py", BETA),
    ];
    let l = through_pkg(
        &files,
        "beta",
        |f| {
            f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
                .refer(At("pkg/__init__.py", "_a", 1), "pkg/_b.py")
        },
        &[],
    );
    assert_eq!(l.targets("beta"), strings(&["pkg/_a.py:beta"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn a_spelled_module_that_is_no_file_of_the_tree_is_no_module() {
    let files = [
        ("pkg/__init__.py", "from ._z import *\n"),
        ("pkg/_a.py", AB),
    ];
    let l = through_pkg(&files, "beta", |f| f, &[]);
    assert_eq!(l.use_of("beta"), &Use::Unresolved);
    assert_eq!(l.recovered(), 0);
}

#[test]
fn the_module_of_a_star_import_is_its_leaves_however_spaced() {
    // The statement's module is its leaves, whatever lies between them.
    for init in ["from pkg . _a import *\n", "from pkg._a import *\n"] {
        let files = [("pkg/__init__.py", init), ("pkg/_a.py", AB)];
        assert_eq!(
            through_pkg(&files, "beta", |f| f, &[]).targets("beta"),
            strings(&["pkg/_a.py:beta"]),
            "{init:?}"
        );
    }
}

#[test]
fn a_star_import_from_a_parent_package() {
    // The index names `..base` without its levels; the sibling `pkg/sub/base.py` is
    // not the module.
    let files = [
        ("pkg/__init__.py", "from .sub import *\n"),
        ("pkg/base.py", AB),
        ("pkg/sub/__init__.py", "from ..base import *\n"),
        ("pkg/sub/base.py", "def alpha():\n    pass\n"),
    ];
    let l = through_pkg(
        &files,
        "alpha",
        |f| {
            f.refer_text("pkg/__init__.py", ".sub", 1, "pkg/sub/__init__.py")
                .module_text("pkg/sub/__init__.py", "..base", 1, "base")
        },
        &[],
    );
    assert_eq!(l.targets("alpha"), strings(&["pkg/base.py:alpha"]));
    assert_eq!(l.recovered(), 1);
}

#[test]
fn a_star_import_the_index_poisoned() {
    // At the module of a relative star import the index names a definition, or
    // another module: the statement decides.
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        ("pkg/_a.py", AB),
        ("pkg/_b.py", BETA),
    ];
    let poisons: [fn(FakeIndex) -> FakeIndex; 2] = [
        |f| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_b.py:beta"),
        |f| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_b.py"),
    ];
    for poison in poisons {
        let l = through_pkg(&files, "beta", poison, &[]);
        assert_eq!(l.targets("beta"), strings(&["pkg/_a.py:beta"]));
        assert_eq!(l.recovered(), 1);
    }
}

// The lookup does not enter again a module it has finished (design 13, last paragraph).

#[test]
fn a_dense_ring_is_walked_once() {
    const N: usize = 12;
    let mut sources: Vec<(String, String)> = (0..N)
        .map(|i| {
            let stars: String = (0..N)
                .filter(|&j| j != i)
                .map(|j| format!("from m{j} import *\n"))
                .collect();
            (format!("m{i}.py"), stars)
        })
        .collect();
    let imports: String = (0..N).map(|i| format!("import m{i}\n")).collect();
    let asks: Vec<String> = (0..N).map(|i| format!("m{i}.nothing")).collect();
    sources.push((
        "u.py".to_string(),
        format!("{imports}\n\ndef t():\n    return {}\n", asks.join(", ")),
    ));
    let tree: Vec<(&str, &str)> = sources
        .iter()
        .map(|(p, s)| (p.as_str(), s.as_str()))
        .collect();
    let mut fake = FakeIndex::new(python(), &tree);
    for i in 0..N {
        let module = format!("m{i}");
        let file = format!("{module}.py");
        fake = fake
            .refer(At("u.py", &module, 1), &file)
            .refer(At("u.py", &module, 2), &file);
        for j in (0..N).filter(|&j| j != i) {
            fake = fake.refer(At(&file, &format!("m{j}"), 1), &format!("m{j}.py"));
        }
    }
    let read: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    let g = graph_of(&tree, &fake, &read);
    let t = g.id("u.py:t").expect("t") as usize;
    let nothing: Vec<&Use> = g.names[t]
        .written
        .iter()
        .filter(|(r, _)| &tree[N].1[r.clone()] == "nothing")
        .map(|(_, u)| u)
        .collect();
    assert_eq!(nothing, vec![&Use::Unresolved; N]);
    assert_eq!(g.names[t].recovered, 0);
}

/// A top-level binding of a generated module: a definition of one of [`NAMES`], or a
/// star import of a module, itself included.
#[derive(Clone, Copy, Debug)]
enum Binding {
    Def(usize),
    Star(usize),
}

/// The names the generated modules define; the last none defines.
const NAMES: [&str; 4] = ["a", "b", "c", "d"];

/// SplitMix64: a generator of the test's own, so that the trees are the same on every
/// run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// A number in `0..n`.
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// `exports(m, name)` as design 6.1 states it, by plain recursion: the bindings of `m`,
/// the last first; a definition of the name answers with every definition of it in
/// `m`, a star import of a module not being looked up answers with that module's
/// answer when it has one. `on` holds the modules being looked up. The answer is the
/// addresses, sorted.
fn exports_by_definition(
    modules: &[Vec<Binding>],
    m: usize,
    name: usize,
    on: &mut Vec<bool>,
) -> Vec<String> {
    for binding in modules[m].iter().rev() {
        match *binding {
            Binding::Def(n) if n == name => {
                let count = modules[m]
                    .iter()
                    .filter(|b| matches!(b, Binding::Def(k) if *k == name))
                    .count();
                let mut all: Vec<String> = (1..=count)
                    .map(|k| match k {
                        1 => format!("m{m}.py:{}", NAMES[name]),
                        _ => format!("m{m}.py:{}#{k}", NAMES[name]),
                    })
                    .collect();
                all.sort();
                return all;
            }
            Binding::Def(_) => {}
            Binding::Star(n) => {
                if on[n] {
                    continue;
                }
                on[n] = true;
                let found = exports_by_definition(modules, n, name, on);
                on[n] = false;
                if !found.is_empty() {
                    return found;
                }
            }
        }
    }
    Vec::new()
}

#[test]
fn random_graphs_match_the_definition() {
    let mut random = Random(0x5eed_0001);
    for case in 0..300 {
        let k = 3 + random.below(5);
        let modules: Vec<Vec<Binding>> = (0..k)
            .map(|_| {
                (0..random.below(6))
                    .map(|_| match random.below(2) {
                        0 => Binding::Def(random.below(3)),
                        _ => Binding::Star(random.below(k)),
                    })
                    .collect()
            })
            .collect();
        // Every `m.name`, in a shuffled order.
        let mut asks: Vec<(usize, usize)> = (0..k)
            .flat_map(|m| (0..NAMES.len()).map(move |n| (m, n)))
            .collect();
        for i in (1..asks.len()).rev() {
            asks.swap(i, random.below(i + 1));
        }
        let mut sources: Vec<(String, String)> = modules
            .iter()
            .enumerate()
            .map(|(m, bindings)| {
                let text: String = bindings
                    .iter()
                    .map(|b| match *b {
                        Binding::Def(n) => format!("def {}():\n    pass\n", NAMES[n]),
                        Binding::Star(n) => format!("from m{n} import *\n"),
                    })
                    .collect();
                (format!("m{m}.py"), text)
            })
            .collect();
        let imports: String = (0..k).map(|m| format!("import m{m}\n")).collect();
        let written: Vec<String> = asks
            .iter()
            .map(|&(m, n)| format!("m{m}.{}", NAMES[n]))
            .collect();
        sources.push((
            "u.py".to_string(),
            format!("{imports}\n\ndef t():\n    return {}\n", written.join(", ")),
        ));
        let tree: Vec<(&str, &str)> = sources
            .iter()
            .map(|(p, s)| (p.as_str(), s.as_str()))
            .collect();
        let mut fake = FakeIndex::new(python(), &tree);
        for (m, bindings) in modules.iter().enumerate() {
            let file = format!("m{m}.py");
            let module = format!("m{m}");
            let asked = asks.iter().filter(|&&(a, _)| a == m).count();
            for n in 1..=asked + 1 {
                fake = fake.refer(At("u.py", &module, n), &file);
            }
            let mut seen = vec![0; k];
            for b in bindings {
                if let Binding::Star(n) = *b {
                    seen[n] += 1;
                    fake = fake.refer(At(&file, &format!("m{n}"), seen[n]), &format!("m{n}.py"));
                }
            }
        }
        let read: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
        let g = graph_of(&tree, &fake, &read);
        let t = g.id("u.py:t").expect("t") as usize;
        let names = &g.names[t].written;
        assert_eq!(names.len(), 2 * asks.len(), "case {case}");
        for (pair, &(m, n)) in names.chunks(2).zip(&asks) {
            let mut found: Vec<String> = match &pair[1].1 {
                Use::Defs(ids) => ids
                    .iter()
                    .map(|&d| g.defs[d as usize].address.clone())
                    .collect(),
                _ => Vec::new(),
            };
            found.sort();
            let mut on = vec![false; k];
            on[m] = true;
            let expected = exports_by_definition(&modules, m, n, &mut on);
            assert_eq!(
                found, expected,
                "case {case}: m{m}.{} in {modules:?}, asked {asks:?}",
                NAMES[n]
            );
        }
    }
}

// What does not bind a name for the lookup.

#[test]
fn an_import_by_name_inside_a_function_or_a_class_does_not_bind_the_name() {
    for inner in [
        "def f():\n    from ._x import T\n",
        "class C:\n    from ._x import T\n",
    ] {
        let init = format!("from ._a import *\n\n\n{inner}");
        let files = [
            ("pkg/__init__.py", init.as_str()),
            ("pkg/_a.py", "def T():\n    pass\n"),
            ("pkg/_x.py", "def T():\n    pass\n"),
        ];
        let l = through_pkg(
            &files,
            "T",
            |f| {
                f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
                    .refer(At("pkg/__init__.py", "T", 1), "pkg/_x.py:T")
            },
            &[],
        );
        assert_eq!(l.targets("T"), strings(&["pkg/_a.py:T"]), "{inner}");
        assert_eq!(l.recovered(), 1);
    }
}

#[test]
fn a_star_import_inside_a_function_is_not_the_modules() {
    let files = [
        ("pkg/__init__.py", "def f():\n    from ._a import *\n"),
        ("pkg/_a.py", AB),
    ];
    let l = through_pkg(
        &files,
        "beta",
        |f| f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py"),
        &[],
    );
    assert_eq!(l.use_of("beta"), &Use::Unresolved);
    assert_eq!(l.recovered(), 0);
}

#[test]
fn a_name_after_a_name_that_is_two_modules_is_not_looked_up() {
    // A module and its stub share the module's symbol: the user's `pkg` is both.
    let files = [
        ("pkg/__init__.py", "from ._a import *\n"),
        ("pkg/__init__.pyi", "from ._a import *\n"),
        ("pkg/_a.py", AB),
    ];
    let index = |f: FakeIndex| {
        f.refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
            .refer_text("pkg/__init__.pyi", "._a", 1, "pkg/_a.py")
    };
    let l = through_pkg(&files, "beta", index, &[]);
    let pkg = l.g.names[l.t as usize]
        .written
        .iter()
        .find(|(r, _)| user("beta")[r.clone()] == *"pkg")
        .map(|(_, u)| u.clone());
    let both: Vec<DefId> = ["pkg/__init__.py", "pkg/__init__.pyi"]
        .map(|a| l.g.id(a).expect("a module"))
        .to_vec();
    assert_eq!(pkg, Some(Use::Defs(both)));
    assert_eq!(l.use_of("beta"), &Use::Unresolved);
    assert_eq!(l.recovered(), 0);
}

// A module the index names that the engine cannot use.

/// `pkg` star-imports `json`; the tree has a `pkg/json.py` beside it that defines `T`,
/// and a `lib/json.py`, which is not read.
const JSON_BESIDE: [(&str, &str); 3] = [
    ("pkg/__init__.py", "from json import *\n"),
    ("pkg/json.py", "def T():\n    pass\n"),
    ("lib/json.py", "def T():\n    pass\n"),
];

#[test]
fn a_star_imported_module_outside_the_repository_is_not_a_local_file() {
    // An absolute name the index does not define is looked for from the base directory,
    // here the root, and then the root: not beside the importing file.
    let l = through_pkg(
        &JSON_BESIDE,
        "T",
        |f| f.outside_module(At("pkg/__init__.py", "json", 1), "json"),
        &["lib/json.py"],
    );
    assert_eq!(l.use_of("T"), &Use::Unresolved);
    assert_eq!(l.recovered(), 0);
}

#[test]
fn a_star_imported_module_not_given_is_not_spelled_again() {
    let l = through_pkg(
        &JSON_BESIDE,
        "T",
        |f| f.refer(At("pkg/__init__.py", "json", 1), "lib/json.py"),
        &["lib/json.py"],
    );
    assert_eq!(l.use_of("T"), &Use::Unresolved);
    assert_eq!(l.recovered(), 0);
}

#[test]
fn export_entries_are_found() {
    let src = "__all__ = [\"a\", \"b\"]\n__all__ += (\"c\",)\n\n\ndef f():\n    __all__ = [\"inner\"]\n\n\nother = [\"x\"]\n__all__ = base + [\"d\"]\n";
    let query = config_of(python())
        .expect("python has a deps.toml")
        .exports
        .as_deref()
        .expect("python gives exports");
    let parsed = parse_file(ready("python"), src.as_bytes(), Budget::unlimited()).unwrap();
    let ranges = parsed.captured(query, "entry").unwrap();
    let entries: Vec<&str> = ranges.iter().map(|r| &src[r.clone()]).collect();
    assert_eq!(entries, ["a", "b", "c"]);
    // Each range lies inside the quotes.
    for r in &ranges {
        assert_eq!(src.as_bytes()[r.start - 1], b'"');
        assert_eq!(src.as_bytes()[r.end], b'"');
    }
    // A query that does not compile for the grammar is refused when checked.
    assert!(
        ready("python")
            .check_query("(no_such_node) @entry")
            .is_err()
    );
    // A budget already spent is over budget.
    let mut late = parse_file(ready("python"), src.as_bytes(), Budget::unlimited()).unwrap();
    late.set_budget(Budget::seconds(0.0));
    assert!(late.captured(query, "entry").is_err());
}

/// The entries the Python data file finds in `src`.
fn entries_of(src: &str) -> Vec<String> {
    let query = config_of(python())
        .unwrap()
        .exports
        .as_deref()
        .expect("python gives exports");
    let parsed = parse_file(ready("python"), src.as_bytes(), Budget::unlimited()).unwrap();
    let ranges = parsed.captured(query, "entry").unwrap();
    ranges.iter().map(|r| src[r.clone()].to_string()).collect()
}

#[test]
fn an_entry_is_one_plain_string() {
    // An escape, an f-string, bytes and two adjacent literals are no entry; a plain
    // string beside them still is, in a list and in a tuple, assigned and added.
    let src = "__all__ = [\"a\\x62\", f\"b\", b\"c\", \"d\" \"e\", \"ok\"]\n__all__ += (\"a\\x62\", \"two\")\n__all__ += [\'single\', \"\"\"triple\"\"\"]\n";
    assert_eq!(entries_of(src), ["ok", "two", "single", "triple"]);
}
