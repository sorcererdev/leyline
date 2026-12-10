//! Which file a module reference means (module-file design, 6.3), seen through `graph`
//! and `module_references`: hand-made indexes that write what the real indexer writes
//! (design section 2), over small Python trees shaped like the probe.

mod common;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{Graph, ModuleRef, Use, graph, module_references};

use common::{parse_read, positions_of, python, rules, tree_files};

/// The package of the symbols `FakeIndex` makes for the files, and for `outside`.
const HERE: &str = "repo";
const ELSEWHERE: &str = "elsewhere";

/// The graph and the module references of the files of `tree` whose paths are in `read`,
/// in that order, with what `fake` says about the whole of `tree`.
struct Built<'t> {
    tree: Vec<(&'t str, &'t str)>,
    g: Graph,
    refs: Vec<ModuleRef>,
}

fn build<'t>(tree: &[(&'t str, &'t str)], fake: &FakeIndex, read: &[&str]) -> Built<'t> {
    let positions = positions_of(&fake.index(), tree);
    let parsed = parse_read(tree, read);
    let files = tree_files(&parsed);
    let g = graph(&files, &positions, rules()).expect("unlimited");
    let refs = module_references(&files, &positions, rules()).expect("unlimited");
    Built {
        tree: tree.to_vec(),
        g,
        refs,
    }
}

fn build_all<'t>(tree: &[(&'t str, &'t str)], fake: &FakeIndex) -> Built<'t> {
    let read: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    build(tree, fake, &read)
}

impl Built<'_> {
    fn source(&self, path: &str) -> &str {
        self.tree
            .iter()
            .find(|(p, _)| *p == path)
            .unwrap_or_else(|| panic!("no file {path}"))
            .1
    }

    /// The use of the `n`th (1-based) written name of `from` whose text is `text`.
    fn use_at(&self, from: &str, text: &str, n: usize) -> Use {
        let path = sorcerer_leyline_lang::parse_address(from).0;
        let source = self.source(path);
        let id = self
            .g
            .id(from)
            .unwrap_or_else(|| panic!("no definition {from}"));
        self.g.names[id as usize]
            .written
            .iter()
            .filter(|(range, _)| &source[range.clone()] == text)
            .nth(n - 1)
            .unwrap_or_else(|| panic!("no name {text} #{n} in {from}"))
            .1
            .clone()
    }

    /// The targets of that name by address; panics when it is not a reference to
    /// definitions.
    fn targets(&self, from: &str, text: &str, n: usize) -> Vec<String> {
        match self.use_at(from, text, n) {
            Use::Defs(ids) => ids
                .iter()
                .map(|&d| self.g.defs[d as usize].address.clone())
                .collect(),
            other => panic!("{text} #{n} in {from} is {other:?}"),
        }
    }

    /// What `from` refers to, by address.
    fn uses(&self, from: &str) -> Vec<String> {
        let id = self.g.id(from).expect("a definition");
        self.g.uses[id as usize]
            .iter()
            .map(|&d| self.g.defs[d as usize].address.clone())
            .collect()
    }

    /// The module references of `path`, each as its text and its file.
    fn refs_of(&self, path: &str) -> Vec<(String, Option<String>)> {
        let source = self.source(path);
        self.refs
            .iter()
            .filter(|r| r.path == path)
            .map(|r| (source[r.range.clone()].to_string(), r.file.clone()))
            .collect()
    }
}

/// How the graph reports a module's symbol with no file.
fn outside(package: &str, name: &str) -> Use {
    Use::Outside(format!("{package} `{name}`/__init__:"))
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn file(path: &str) -> Option<String> {
    Some(path.to_string())
}

// The rows of design section 2.

/// The probe's three `base` modules, and a user in `proj/sub` that imports the parent's
/// and the sibling's.
const BASES: &str = "from ..base import alpha\nfrom .. import base\nfrom . import base as sib\n\n\n\
                     def t():\n    return base, sib, alpha\n";

fn bases() -> (Vec<(&'static str, &'static str)>, FakeIndex) {
    let tree = vec![
        ("base.py", "def alpha():\n    pass\n"),
        ("proj/__init__.py", ""),
        ("proj/base.py", "def alpha():\n    pass\n"),
        ("proj/sub/__init__.py", ""),
        ("proj/sub/base.py", "def alpha():\n    pass\n"),
        ("proj/sub/user.py", BASES),
    ];
    let user = "proj/sub/user.py";
    // The index writes `base` at each, without levels: the symbol the root's `base.py`
    // is defined under.
    let fake = FakeIndex::new(python(), &tree)
        .module_text(user, "..base", 1, "base")
        .module(At(user, "base", 2), "base")
        .module_text(user, "base as sib", 1, "base")
        .module(At(user, "base", 4), "base")
        .module(At(user, "sib", 2), "base")
        .refer(At(user, "alpha", 1), "proj/base.py:alpha")
        .refer(At(user, "alpha", 2), "proj/base.py:alpha");
    (tree, fake)
}

#[test]
fn the_parent_and_the_sibling_of_one_name_are_told_apart() {
    let (tree, fake) = bases();
    let b = build_all(&tree, &fake);
    let t = "proj/sub/user.py:t";
    assert_eq!(b.targets(t, "base", 1), strings(&["proj/base.py"]));
    assert_eq!(b.targets(t, "sib", 1), strings(&["proj/sub/base.py"]));
    assert_eq!(
        b.uses(t),
        strings(&["proj/base.py", "proj/base.py:alpha", "proj/sub/base.py"])
    );
    assert!(b.g.used_by[b.g.id("base.py").unwrap() as usize].is_empty());
}

#[test]
fn module_references_list_the_names_inside_imports_too() {
    let (tree, fake) = bases();
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.refs_of("proj/sub/user.py"),
        vec![
            ("..base".to_string(), file("proj/base.py")),
            ("base".to_string(), file("proj/base.py")),
            ("base as sib".to_string(), file("proj/sub/base.py")),
            ("base".to_string(), file("proj/base.py")),
            ("sib".to_string(), file("proj/sub/base.py")),
        ]
    );
    // Sorted by path then range, each once.
    let mut sorted = b.refs.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(b.refs, sorted);
    assert!(b.refs.iter().all(|r| r.name == "base"));
}

#[test]
fn a_sub_module_imported_by_name() {
    let user = "from .kit import tool\n\n\ndef t():\n    return tool\n";
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/kit/__init__.py", ""),
        ("proj/kit/tool.py", ""),
        ("proj/tool.py", ""),
        ("proj/usekit.py", user),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .module(At("proj/usekit.py", "tool", 1), "kit.tool")
        .module(At("proj/usekit.py", "tool", 2), "kit.tool");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.targets("proj/usekit.py:t", "tool", 1),
        strings(&["proj/kit/tool.py"])
    );
    assert_eq!(
        b.refs_of("proj/usekit.py"),
        vec![
            ("tool".to_string(), file("proj/kit/tool.py")),
            ("tool".to_string(), file("proj/kit/tool.py")),
        ]
    );
}

#[test]
fn a_standard_library_module_is_not_a_local_file() {
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/logging.py", "def setup():\n    pass\n"),
        (
            "proj/m.py",
            "import logging\n\n\ndef t():\n    return logging\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .outside_module(At("proj/m.py", "logging", 1), "logging")
        .outside_module(At("proj/m.py", "logging", 2), "logging");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.use_at("proj/m.py:t", "logging", 1),
        outside(ELSEWHERE, "logging")
    );
    assert!(b.uses("proj/m.py:t").is_empty());
    assert_eq!(
        b.refs_of("proj/m.py"),
        vec![("logging".to_string(), None), ("logging".to_string(), None)]
    );
}

#[test]
fn a_relative_import_of_a_file_named_like_one_is_the_file() {
    let user = "from . import logging as mylog\nfrom .logging import setup\n\n\n\
                def t():\n    return mylog, setup\n";
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/logging.py", "def setup():\n    pass\n"),
        ("proj/m.py", user),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .module_text("proj/m.py", "logging as mylog", 1, "logging")
        .module(At("proj/m.py", "mylog", 2), "logging")
        // The index gives the standard library's symbol to the project's own file.
        .outside_module(At("proj/m.py", "logging", 2), "logging")
        .refer(At("proj/m.py", "setup", 1), "proj/logging.py:setup")
        .refer(At("proj/m.py", "setup", 2), "proj/logging.py:setup");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.targets("proj/m.py:t", "mylog", 1),
        strings(&["proj/logging.py"])
    );
    assert_eq!(
        b.refs_of("proj/m.py"),
        vec![
            ("logging as mylog".to_string(), file("proj/logging.py")),
            ("logging".to_string(), file("proj/logging.py")),
            ("mylog".to_string(), file("proj/logging.py")),
        ]
    );
}

#[test]
fn a_package_not_installed_is_not_a_local_file() {
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/celery.py", ""),
        (
            "proj/m.py",
            "import celery\n\n\ndef t():\n    return celery\n",
        ),
    ];
    // Written like a module of the project, and defined nowhere.
    let fake = FakeIndex::new(python(), &tree)
        .module(At("proj/m.py", "celery", 1), "celery")
        .module(At("proj/m.py", "celery", 2), "celery");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.use_at("proj/m.py:t", "celery", 1),
        outside(HERE, "celery")
    );
    assert!(b.uses("proj/m.py:t").is_empty());
}

#[test]
fn an_absolute_import_the_index_defines_is_kept() {
    let tree = [
        ("src/lib/__init__.py", ""),
        ("src/lib/mod.py", "def f():\n    pass\n"),
        ("lib/mod.py", "def f():\n    pass\n"),
        ("m.py", "import lib.mod\n\n\ndef t():\n    return lib.mod\n"),
    ];
    // The indexer resolved the import under `src`; the root's `lib/mod.py` is not asked.
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "mod", 1), "src/lib/mod.py")
        .refer(At("m.py", "mod", 2), "src/lib/mod.py");
    let b = build_all(&tree, &fake);
    assert_eq!(b.targets("m.py:t", "mod", 1), strings(&["src/lib/mod.py"]));
    assert_eq!(
        b.refs_of("m.py"),
        vec![
            ("mod".to_string(), file("src/lib/mod.py")),
            ("mod".to_string(), file("src/lib/mod.py")),
        ]
    );
}

#[test]
fn a_module_defined_in_a_file_not_given_has_no_file() {
    let tree = [
        ("lib.py", "def f():\n    pass\n"),
        ("m.py", "import lib\n\n\ndef t():\n    return lib\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("m.py", "lib", 1), "lib.py")
        .refer(At("m.py", "lib", 2), "lib.py");
    let b = build(&tree, &fake, &["m.py"]);
    assert_eq!(b.use_at("m.py:t", "lib", 1), outside(HERE, "lib"));
    assert_eq!(
        b.refs_of("m.py"),
        vec![("lib".to_string(), None), ("lib".to_string(), None)]
    );
}

#[test]
fn a_relative_import_of_a_file_not_given_has_no_file() {
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/gone.py", ""),
        (
            "proj/m.py",
            "from . import gone\n\n\ndef t():\n    return gone\n",
        ),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .module(At("proj/m.py", "gone", 1), "gone")
        .module(At("proj/m.py", "gone", 2), "gone");
    let b = build(&tree, &fake, &["proj/m.py", "proj/__init__.py"]);
    assert_eq!(b.use_at("proj/m.py:t", "gone", 1), outside(HERE, "gone"));
    assert_eq!(
        b.refs_of("proj/m.py"),
        vec![("gone".to_string(), None), ("gone".to_string(), None)]
    );
}

#[test]
fn a_variable_imported_from_a_module_of_its_name() {
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/version.py", "version = \"1\"\n"),
        (
            "proj/m.py",
            "from .version import version\n\n\ndef t():\n    return version\n",
        ),
    ];
    // The index writes the module's symbol at the variable.
    let fake = FakeIndex::new(python(), &tree)
        .module(At("proj/m.py", "version", 2), "version")
        .module(At("proj/m.py", "version", 3), "version");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.targets("proj/m.py:t", "version", 1),
        strings(&["proj/version.py"])
    );
    assert_eq!(
        b.refs_of("proj/m.py"),
        vec![
            ("version".to_string(), file("proj/version.py")),
            ("version".to_string(), file("proj/version.py")),
        ]
    );
}

/// A user that binds the package `kit` and writes `kit.tool.run()`, the index writing
/// `kit` at `kit` and `tool_name` at `tool`; with `root_tool`, a `tool.py` at the root.
fn after_kit(tool_name: &str, root_tool: bool) -> Built<'static> {
    let mut tree = vec![
        ("proj/__init__.py", ""),
        ("proj/kit/__init__.py", ""),
        ("proj/kit/tool.py", "def run():\n    pass\n"),
        (
            "proj/m.py",
            "from . import kit\n\n\ndef t():\n    return kit.tool.run()\n",
        ),
    ];
    if root_tool {
        tree.push(("tool.py", "def run():\n    pass\n"));
    }
    let fake = FakeIndex::new(python(), &tree)
        .module(At("proj/m.py", "kit", 1), "kit")
        .module(At("proj/m.py", "kit", 2), "kit")
        .module(At("proj/m.py", "tool", 1), tool_name)
        .refer(At("proj/m.py", "run", 1), "proj/kit/tool.py:run");
    build_all(&tree, &fake)
}

#[test]
fn a_name_after_a_package() {
    let b = after_kit("kit.tool", false);
    let t = "proj/m.py:t";
    assert_eq!(b.targets(t, "kit", 1), strings(&["proj/kit/__init__.py"]));
    assert_eq!(b.targets(t, "tool", 1), strings(&["proj/kit/tool.py"]));
    // A module of that last name at the root, which the index gives: still the
    // package's.
    let b = after_kit("tool", true);
    assert_eq!(b.targets(t, "tool", 1), strings(&["proj/kit/tool.py"]));
    let b = after_kit("kit.tool", true);
    assert_eq!(b.targets(t, "tool", 1), strings(&["proj/kit/tool.py"]));
}

#[test]
fn a_name_after_a_module_file_is_not_a_sub_module() {
    let built = |root_tool: bool| {
        let mut tree = vec![
            ("proj/__init__.py", ""),
            ("proj/base.py", ""),
            ("proj/tool.py", ""),
            (
                "proj/m.py",
                "from . import base\n\n\ndef t():\n    return base.tool\n",
            ),
        ];
        if root_tool {
            tree.push(("tool.py", ""));
        }
        let fake = FakeIndex::new(python(), &tree)
            .module(At("proj/m.py", "base", 1), "base")
            .module(At("proj/m.py", "base", 2), "base")
            .module(At("proj/m.py", "tool", 1), "tool");
        build_all(&tree, &fake)
    };
    let t = "proj/m.py:t";
    // `proj/base.py` is no package: `proj/tool.py` beside it is not `base.tool`.
    let b = built(false);
    assert_eq!(b.targets(t, "base", 1), strings(&["proj/base.py"]));
    assert_eq!(b.use_at(t, "tool", 1), outside(HERE, "tool"));
    // The index's definition decides then (rule 4).
    let b = built(true);
    assert_eq!(b.targets(t, "tool", 1), strings(&["tool.py"]));
}

#[test]
fn a_bare_name_with_the_star_imported_modules_symbol() {
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/base.py", "def alpha():\n    pass\n"),
        ("proj/settings.py", "from .base import *\n\nDEBUG = LEVEL\n"),
    ];
    // The index calls a name assigned after the star import the star-imported module.
    let fake = FakeIndex::new(python(), &tree)
        .module_text("proj/settings.py", ".base", 1, "base")
        .module(At("proj/settings.py", "LEVEL", 1), "base");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.targets("proj/settings.py:DEBUG", "LEVEL", 1),
        strings(&["proj/base.py"])
    );
    assert_eq!((b.g.recovered, b.g.recovered_bare), (0, 0));
}

#[test]
fn of_two_star_imports_of_one_name_the_last_decides() {
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/sub/__init__.py", ""),
        ("proj/sub/base.py", "def alpha():\n    pass\n"),
        (
            "proj/sub/settings.py",
            "from .base import *\nfrom ..base import *\n\nDEBUG = LEVEL\n",
        ),
    ];
    // The later star import's module, `proj/base.py`, is no file of the tree.
    let fake = FakeIndex::new(python(), &tree)
        .module_text("proj/sub/settings.py", ".base", 1, "base")
        .module_text("proj/sub/settings.py", "..base", 1, "base")
        .module(At("proj/sub/settings.py", "LEVEL", 1), "base");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.use_at("proj/sub/settings.py:DEBUG", "LEVEL", 1),
        outside(HERE, "base")
    );
}

#[test]
fn a_project_below_the_root() {
    let views = "from apps.y import z\nimport apps.y\n\n\ndef t():\n    return z\n";
    let tree = [
        ("backend/apps/__init__.py", ""),
        ("backend/apps/x/__init__.py", ""),
        ("backend/apps/x/views.py", views),
        ("backend/apps/y.py", "def z():\n    pass\n"),
    ];
    // The index writes `apps.y`, which it defines nowhere (it defines `backend.apps.y`).
    let path = "backend/apps/x/views.py";
    let fake = FakeIndex::new(python(), &tree)
        .module_text(path, "apps.y", 1, "apps.y")
        .module_text(path, "apps.y", 2, "apps.y")
        .refer(At(path, "z", 1), "backend/apps/y.py:z")
        .refer(At(path, "z", 2), "backend/apps/y.py:z");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.refs_of(path),
        vec![
            ("apps.y".to_string(), file("backend/apps/y.py")),
            ("apps.y".to_string(), file("backend/apps/y.py")),
        ]
    );
}

#[test]
fn a_script_imports_its_sibling() {
    let tree = [
        ("tools/helper.py", "def h():\n    pass\n"),
        (
            "tools/run.py",
            "import helper\n\n\ndef t():\n    return helper.h()\n",
        ),
    ];
    // The index writes `helper`, which it defines nowhere (it defines `tools.helper`).
    let fake = FakeIndex::new(python(), &tree)
        .module(At("tools/run.py", "helper", 1), "helper")
        .module(At("tools/run.py", "helper", 2), "helper")
        .refer(At("tools/run.py", "h", 1), "tools/helper.py:h");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.refs_of("tools/run.py"),
        vec![
            ("helper".to_string(), file("tools/helper.py")),
            ("helper".to_string(), file("tools/helper.py")),
        ]
    );
    assert_eq!(
        b.targets("tools/run.py:t", "helper", 1),
        strings(&["tools/helper.py"])
    );
    assert!(
        b.uses("tools/run.py:t")
            .contains(&"tools/helper.py".to_string())
    );
}

#[test]
fn a_name_nothing_binds_is_outside() {
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/thing.py", ""),
        ("proj/m.py", "def t():\n    return thing\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).module(At("proj/m.py", "thing", 1), "thing");
    let b = build_all(&tree, &fake);
    assert_eq!(b.use_at("proj/m.py:t", "thing", 1), outside(HERE, "thing"));
    assert_eq!(b.refs_of("proj/m.py"), vec![("thing".to_string(), None)]);
}

/// Two packages `one` and `two`, each with a `tool` module, and `user` in `proj`; the
/// index writes `tool` at each `tool` of the user.
fn bound_twice(user: &'static str) -> Built<'static> {
    let tree = vec![
        ("proj/__init__.py", ""),
        ("proj/one/__init__.py", ""),
        ("proj/one/tool.py", ""),
        ("proj/two/__init__.py", ""),
        ("proj/two/tool.py", ""),
        ("proj/m.py", user),
    ];
    let mut fake = FakeIndex::new(python(), &tree);
    for n in 1..=user.matches("tool").count() {
        fake = fake.module(At("proj/m.py", "tool", n), "tool");
    }
    build_all(&tree, &fake)
}

#[test]
fn one_name_bound_twice() {
    // In two functions: each use has its own function's import.
    let b = bound_twice(
        "def f():\n    from .one import tool\n    return tool\n\n\n\
         def g():\n    from .two import tool\n    return tool\n",
    );
    assert_eq!(
        b.targets("proj/m.py:f", "tool", 2),
        strings(&["proj/one/tool.py"])
    );
    assert_eq!(
        b.targets("proj/m.py:g", "tool", 2),
        strings(&["proj/two/tool.py"])
    );
    // Twice at the top level: the last before the use.
    let b = bound_twice(
        "try:\n    from .one import tool\nexcept ImportError:\n    from .two import tool\n\n\n\
         def t():\n    return tool\n",
    );
    assert_eq!(
        b.targets("proj/m.py:t", "tool", 1),
        strings(&["proj/two/tool.py"])
    );
}

#[test]
fn a_module_a_package_re_exports() {
    let tree = [
        ("p/__init__.py", "from .kit import tool\n"),
        ("p/kit/__init__.py", ""),
        ("p/kit/tool.py", ""),
        ("p/tool.py", ""),
        (
            "p/sib.py",
            "from . import tool\n\n\ndef t():\n    return tool\n",
        ),
        ("p/sub/__init__.py", ""),
        (
            "p/sub/deep.py",
            "from .. import tool\n\n\ndef t():\n    return tool\n",
        ),
        (
            "u.py",
            "from p import tool\nimport p\n\n\ndef t():\n    return tool, p.tool\n",
        ),
    ];
    // Wherever `tool` is imported from `p`, the index writes the name `p`'s own import
    // gave it.
    let mut fake = FakeIndex::new(python(), &tree)
        .refer(At("u.py", "p", 2), "p/__init__.py")
        .refer(At("u.py", "p", 3), "p/__init__.py");
    for (path, n) in [("u.py", 3), ("p/sib.py", 2), ("p/sub/deep.py", 2)] {
        for k in 1..=n {
            fake = fake.module(At(path, "tool", k), "kit.tool");
        }
    }
    let b = build_all(&tree, &fake);
    let tool = strings(&["p/kit/tool.py"]);
    assert_eq!(b.targets("u.py:t", "tool", 1), tool);
    assert_eq!(b.targets("p/sib.py:t", "tool", 1), tool);
    assert_eq!(b.targets("p/sub/deep.py:t", "tool", 1), tool);
    // After `import p`, by the package's directory (rule 3).
    assert_eq!(b.targets("u.py:t", "p", 1), strings(&["p/__init__.py"]));
    assert_eq!(b.targets("u.py:t", "tool", 2), tool);
    for path in ["u.py", "p/sib.py", "p/sub/deep.py"] {
        for (text, file) in b.refs_of(path) {
            if text == "tool" {
                assert_eq!(file.as_deref(), Some("p/kit/tool.py"), "{path}");
            }
        }
    }
}

// Where the old rule walked up the directories, or matched a suffix.

#[test]
fn inside_packages_up_to_the_root_an_absolute_name_is_looked_for_from_the_root() {
    // Inside packages up to the root, the base directory is the root.
    let tree = [
        ("pkg/__init__.py", ""),
        ("pkg/sub/__init__.py", ""),
        ("b.py", ""),
        ("pkg/b.py", ""),
        ("pkg/c.py", "import b\n\n\ndef t():\n    return b\n"),
        ("pkg/sub/d.py", "import b\n\n\ndef t():\n    return b\n"),
        ("pkg/e.py", "import mod\n\n\ndef t():\n    return mod\n"),
        ("lib/deep/mod.py", ""),
    ];
    // A symbol the index defines nowhere.
    let fake = FakeIndex::new(python(), &tree)
        .outside_module(At("pkg/c.py", "b", 2), "b")
        .outside_module(At("pkg/sub/d.py", "b", 2), "b")
        .module(At("pkg/e.py", "mod", 2), "mod");
    let b = build_all(&tree, &fake);
    // The root's `b.py`, not the one beside the file.
    assert_eq!(b.targets("pkg/c.py:t", "b", 1), strings(&["b.py"]));
    assert_eq!(b.targets("pkg/sub/d.py:t", "b", 1), strings(&["b.py"]));
    // The one module whose name ends so is not it.
    assert_eq!(b.use_at("pkg/e.py:t", "mod", 1), outside(HERE, "mod"));
}

#[test]
fn a_module_the_index_defines_nowhere_is_a_package_before_a_module_file_of_its_name() {
    let tree = [
        ("k/__init__.py", ""),
        ("k.py", ""),
        ("m.py", "import k\n\n\ndef t():\n    return k\n"),
    ];
    let fake = FakeIndex::new(python(), &tree).outside_module(At("m.py", "k", 2), "k");
    let b = build_all(&tree, &fake);
    assert_eq!(b.targets("m.py:t", "k", 1), strings(&["k/__init__.py"]));
}

#[test]
fn a_package_and_a_module_file_of_one_name_the_index_defines_in_both_are_both() {
    let tree = [
        ("k/__init__.py", ""),
        ("k.py", ""),
        ("m.py", "import k\n\n\ndef t():\n    return k\n"),
    ];
    // What the indexer writes when both files exist: `k`, which it defines in both.
    let fake = FakeIndex::new(python(), &tree)
        .module(At("m.py", "k", 1), "k")
        .module(At("m.py", "k", 2), "k");
    let b = build_all(&tree, &fake);
    // Today's answer, by the index's definition (rules 1 and 4): both files.
    let both = strings(&["k.py", "k/__init__.py"]);
    assert_eq!(b.targets("m.py:t", "k", 1), both);
    assert_eq!(
        b.refs_of("m.py"),
        vec![
            ("k".to_string(), file("k.py")),
            ("k".to_string(), file("k.py")),
        ]
    );
}

#[test]
fn the_graph_is_the_same_in_any_file_order() {
    let (tree, fake) = bases();
    let mut forward: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    let a = build(&tree, &fake, &forward);
    forward.reverse();
    let z = build(&tree, &fake, &forward);
    assert_eq!(a.refs, z.refs);
    let edges = |b: &Built| -> Vec<(String, Vec<String>)> {
        b.g.defs
            .iter()
            .map(|d| (d.address.clone(), b.uses(&d.address)))
            .collect()
    };
    assert_eq!(edges(&a), edges(&z));
    assert_eq!(a.g.totals(), z.g.totals());
    assert_eq!(a.g.names, z.g.names);
}

// A package's own import of a name (design 13 items 4 and 5).

#[test]
fn a_package_imports_its_own_module_by_its_full_name() {
    let init = "one/__init__.py";
    let a = "one/a.py";
    let tree = [
        (init, "from one import utils\n"),
        ("one/utils.py", "def helper():\n    return 1\n"),
        (
            a,
            "from . import utils\n\n\ndef f():\n    return utils.helper()\n",
        ),
        // What `one.utils` as a path from the package's directory would be.
        ("one/one/utils.py", "def helper():\n    return 1\n"),
    ];
    // The index writes `one.utils`, which it defines in `one/utils.py`, wherever the
    // package's `utils` is imported.
    let fake = FakeIndex::new(python(), &tree)
        .module(At(init, "one", 1), "one")
        .module(At(init, "utils", 1), "one.utils")
        .module(At(a, "utils", 1), "one.utils")
        .module(At(a, "utils", 2), "one.utils")
        .refer(At(a, "helper", 1), "one/utils.py:helper");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.refs_of(a),
        vec![
            ("utils".to_string(), file("one/utils.py")),
            ("utils".to_string(), file("one/utils.py")),
        ]
    );
    assert_eq!(
        b.targets("one/a.py:f", "utils", 1),
        strings(&["one/utils.py"])
    );
    assert_eq!(
        b.uses("one/a.py:f"),
        strings(&["one/utils.py", "one/utils.py:helper"])
    );
}

#[test]
fn a_package_re_exports_another_packages_module() {
    let tree = [
        ("p/__init__.py", "from q import kit\n"),
        ("q/__init__.py", ""),
        ("q/kit.py", "def run():\n    return 1\n"),
        (
            "p/user.py",
            "from . import kit\n\n\ndef f():\n    return kit.run()\n",
        ),
        ("p/sub/__init__.py", ""),
        (
            "p/sub/deep.py",
            "from .. import kit\n\n\ndef f():\n    return kit.run()\n",
        ),
        // What `q.kit` as a path from the package's directory would be.
        ("p/q/kit.py", "def run():\n    return 1\n"),
    ];
    // The index writes `q.kit`, which it defines in `q/kit.py`.
    let mut fake = FakeIndex::new(python(), &tree)
        .module(At("p/__init__.py", "q", 1), "q")
        .module(At("p/__init__.py", "kit", 1), "q.kit");
    for path in ["p/user.py", "p/sub/deep.py"] {
        fake = fake
            .module(At(path, "kit", 1), "q.kit")
            .module(At(path, "kit", 2), "q.kit")
            .refer(At(path, "run", 1), "q/kit.py:run");
    }
    let b = build_all(&tree, &fake);
    for path in ["p/user.py", "p/sub/deep.py"] {
        assert_eq!(
            b.refs_of(path),
            vec![
                ("kit".to_string(), file("q/kit.py")),
                ("kit".to_string(), file("q/kit.py")),
            ],
            "{path}"
        );
        let f = format!("{path}:f");
        assert_eq!(b.targets(&f, "kit", 1), strings(&["q/kit.py"]));
        assert_eq!(b.uses(&f), strings(&["q/kit.py", "q/kit.py:run"]));
    }
}

#[test]
fn a_project_below_the_root_re_exports_another_packages_module() {
    let manage = "backend/manage.py";
    let tree = [
        ("backend/p/__init__.py", "from q import kit\n"),
        ("backend/q/__init__.py", ""),
        ("backend/q/kit.py", "def run():\n    return 1\n"),
        (
            manage,
            "import p\nfrom p import kit\n\n\ndef m():\n    return p.kit.run(), kit.run()\n",
        ),
        // What `q.kit` as a path from the package's directory would be.
        ("backend/p/q/kit.py", "def run():\n    return 1\n"),
    ];
    // The index writes `q.kit`, which it defines nowhere (it defines `backend.q.kit`).
    let fake = FakeIndex::new(python(), &tree)
        .refer(At(manage, "p", 1), "backend/p/__init__.py")
        .refer(At(manage, "p", 2), "backend/p/__init__.py")
        .refer(At(manage, "p", 3), "backend/p/__init__.py")
        .module(At(manage, "kit", 1), "q.kit")
        .module(At(manage, "kit", 2), "q.kit")
        .module(At(manage, "kit", 3), "q.kit");
    let b = build_all(&tree, &fake);
    let kit = strings(&["backend/q/kit.py"]);
    // After the package (rule 3), and imported from it (rule 1).
    assert_eq!(b.targets("backend/manage.py:m", "kit", 1), kit);
    assert_eq!(b.targets("backend/manage.py:m", "kit", 2), kit);
    for (text, file) in b.refs_of(manage) {
        if text == "kit" {
            assert_eq!(file.as_deref(), Some("backend/q/kit.py"));
        }
    }
}

#[test]
fn a_package_re_exports_a_parents_module() {
    let c = "mypkg/sub/c.py";
    let d = "mypkg/d.py";
    let tree = [
        ("mypkg/__init__.py", ""),
        ("mypkg/util/__init__.py", ""),
        ("mypkg/util/helper_mod.py", "def hm():\n    return 1\n"),
        ("mypkg/sub/__init__.py", "from ..util import helper_mod\n"),
        (
            c,
            "from . import helper_mod\n\n\ndef f():\n    return helper_mod.hm()\n",
        ),
        (
            d,
            "from .sub import helper_mod\nfrom . import sub\n\n\n\
             def f():\n    return helper_mod.hm()\n\n\n\
             def g():\n    return sub.helper_mod.hm()\n",
        ),
        // What `util.helper_mod` as a path from the package's directory would be.
        ("mypkg/sub/util/__init__.py", ""),
        ("mypkg/sub/util/helper_mod.py", "def hm():\n    return 1\n"),
    ];
    // The index writes `util.helper_mod`, the name the package's own import gave the
    // module, which it defines nowhere; and `sub` without its level.
    let mut fake = FakeIndex::new(python(), &tree)
        .module(
            At("mypkg/sub/__init__.py", "helper_mod", 1),
            "util.helper_mod",
        )
        .module(At(c, "helper_mod", 1), "util.helper_mod")
        .module(At(c, "helper_mod", 2), "util.helper_mod");
    for n in 1..=3 {
        fake = fake
            .module(At(d, "helper_mod", n), "util.helper_mod")
            .module(At(d, "sub", n), "sub");
    }
    let b = build_all(&tree, &fake);
    let helper = strings(&["mypkg/util/helper_mod.py"]);
    assert_eq!(b.targets("mypkg/sub/c.py:f", "helper_mod", 1), helper);
    assert_eq!(b.targets("mypkg/d.py:f", "helper_mod", 1), helper);
    // After the package (rule 3).
    assert_eq!(
        b.targets("mypkg/d.py:g", "sub", 1),
        strings(&["mypkg/sub/__init__.py"])
    );
    assert_eq!(b.targets("mypkg/d.py:g", "helper_mod", 1), helper);
    for path in [c, d] {
        for (text, file) in b.refs_of(path) {
            if text == "helper_mod" {
                assert_eq!(file.as_deref(), Some("mypkg/util/helper_mod.py"), "{path}");
            }
        }
    }
}

#[test]
fn a_chain_of_two_re_exports() {
    let tree = [
        ("a/__init__.py", "from b import tool\n"),
        ("b/__init__.py", "from .kit import tool\n"),
        ("b/kit/__init__.py", ""),
        ("b/kit/tool.py", ""),
        (
            "u.py",
            "from a import tool\nimport a\n\n\ndef t():\n    return tool, a.tool\n",
        ),
        // What `kit.tool` as a path from the first package's directory would be.
        ("a/kit/__init__.py", ""),
        ("a/kit/tool.py", ""),
    ];
    // The index writes the name the last package's import gave the module.
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("u.py", "a", 2), "a/__init__.py")
        .refer(At("u.py", "a", 3), "a/__init__.py")
        .module(At("u.py", "tool", 1), "kit.tool")
        .module(At("u.py", "tool", 2), "kit.tool")
        .module(At("u.py", "tool", 3), "kit.tool");
    let b = build_all(&tree, &fake);
    let tool = strings(&["b/kit/tool.py"]);
    assert_eq!(b.targets("u.py:t", "tool", 1), tool);
    // After the package (rule 3).
    assert_eq!(b.targets("u.py:t", "tool", 2), tool);
    for (text, file) in b.refs_of("u.py") {
        if text == "tool" {
            assert_eq!(file.as_deref(), Some("b/kit/tool.py"));
        }
    }
}

#[test]
fn a_cycle_of_re_exports_has_no_file() {
    let tree = [
        ("a/__init__.py", "from b import tool\n"),
        ("b/__init__.py", "from a import tool\n"),
        (
            "u.py",
            "from a import tool\nimport a\n\n\ndef t():\n    return tool, a.tool\n",
        ),
        // What `kit.tool` as a path from either package's directory would be.
        ("a/kit/__init__.py", ""),
        ("a/kit/tool.py", ""),
        ("b/kit/__init__.py", ""),
        ("b/kit/tool.py", ""),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("u.py", "a", 2), "a/__init__.py")
        .refer(At("u.py", "a", 3), "a/__init__.py")
        .module(At("u.py", "tool", 1), "kit.tool")
        .module(At("u.py", "tool", 2), "kit.tool")
        .module(At("u.py", "tool", 3), "kit.tool");
    let b = build_all(&tree, &fake);
    assert_eq!(b.use_at("u.py:t", "tool", 1), outside(HERE, "kit.tool"));
    // After the package: its own import decides, though it gives no file, and the
    // package's directory is not asked.
    assert_eq!(b.use_at("u.py:t", "tool", 2), outside(HERE, "kit.tool"));
    assert_eq!(b.uses("u.py:t"), strings(&["a/__init__.py"]));
    for (text, file) in b.refs_of("u.py") {
        if text == "tool" {
            assert_eq!(file, None);
        }
    }
}

/// `pkg`, with a `utils.py` and a `futures.py` of its own, binds `utils` and `futures`
/// by `binds`; a user reads `pkg.utils`, `pkg.futures` and an imported `utils`, at
/// which the index writes the standard library's `email.utils` and
/// `concurrent.futures`.
fn standard_library_in_a_package(binds: &'static str) -> Built<'static> {
    let user = "user.py";
    let tree = vec![
        ("pkg/__init__.py", binds),
        ("pkg/futures.py", "def mine_too():\n    return 1\n"),
        ("pkg/utils.py", "def mine():\n    return 1\n"),
        (
            user,
            "import pkg\nfrom pkg import utils\n\n\n\
             def a():\n    return pkg.utils.formatdate()\n\n\n\
             def b():\n    return pkg.futures.Future()\n\n\n\
             def c():\n    return utils.formatdate()\n",
        ),
    ];
    let mut fake = FakeIndex::new(python(), &tree)
        .outside_module(At(user, "futures", 1), "concurrent.futures");
    for n in 1..=3 {
        fake = fake
            .refer(At(user, "pkg", n), "pkg/__init__.py")
            .outside_module(At(user, "utils", n), "email.utils");
    }
    build_all(&tree, &fake)
}

#[test]
fn a_standard_library_sub_module_is_not_a_package_file() {
    // With the package's import (its own import decides: rule 3's first step), and
    // with the names bound by something that is no import (rule 3's last name is not
    // taken across packages).
    for binds in [
        "from email import utils\nfrom concurrent import futures\n",
        "utils = None\nfutures = None\n",
    ] {
        let b = standard_library_in_a_package(binds);
        let utils = outside(ELSEWHERE, "email.utils");
        assert_eq!(b.use_at("user.py:a", "utils", 1), utils, "{binds}");
        assert_eq!(
            b.use_at("user.py:b", "futures", 1),
            outside(ELSEWHERE, "concurrent.futures"),
            "{binds}"
        );
        assert_eq!(b.use_at("user.py:c", "utils", 1), utils, "{binds}");
        for f in ["user.py:a", "user.py:b", "user.py:c"] {
            let uses = b.uses(f);
            assert!(
                !uses
                    .iter()
                    .any(|u| u.starts_with("pkg/utils.py") || u.starts_with("pkg/futures.py")),
                "{binds}: {f} uses {uses:?}"
            );
        }
        for (text, file) in b.refs_of("user.py") {
            if text == "utils" || text == "futures" {
                assert_eq!(file, None, "{binds}");
            }
        }
    }
}

#[test]
fn the_last_name_is_taken_where_the_rest_of_the_name_is_the_package() {
    // `apps.y` after the package `backend/apps`, which binds no `y`: the rest of the
    // name, `apps`, is where the package is.
    let views = "backend/views.py";
    let tree = [
        ("backend/apps/__init__.py", ""),
        ("backend/apps/y.py", "def z():\n    pass\n"),
        (views, "import apps\n\n\ndef t():\n    return apps.y.z()\n"),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At(views, "apps", 1), "backend/apps/__init__.py")
        .refer(At(views, "apps", 2), "backend/apps/__init__.py")
        .module(At(views, "y", 1), "apps.y")
        .refer(At(views, "z", 1), "backend/apps/y.py:z");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.targets("backend/views.py:t", "y", 1),
        strings(&["backend/apps/y.py"])
    );
}

#[test]
fn a_package_re_exports_an_alias_of_a_dotted_import() {
    let a = "mypkg/a.py";
    let tree = [
        ("mypkg/__init__.py", "import mypkg.core.other as other2\n"),
        ("mypkg/core/__init__.py", ""),
        ("mypkg/core/other.py", "def run():\n    return 1\n"),
        (
            a,
            "from . import other2\n\n\ndef g():\n    return other2.run()\n",
        ),
    ];
    // The index writes the package's own symbol, `mypkg`, which it defines, at both
    // `other2`.
    let fake = FakeIndex::new(python(), &tree)
        .module(At(a, "other2", 1), "mypkg")
        .module(At(a, "other2", 2), "mypkg")
        .refer(At(a, "run", 1), "mypkg/core/other.py:run");
    let b = build_all(&tree, &fake);
    let other = strings(&["mypkg/core/other.py"]);
    assert_eq!(b.targets("mypkg/a.py:g", "other2", 1), other);
    assert_eq!(
        b.refs_of(a),
        vec![
            ("other2".to_string(), file("mypkg/core/other.py")),
            ("other2".to_string(), file("mypkg/core/other.py")),
        ]
    );
    let uses = b.uses("mypkg/a.py:g");
    assert!(
        uses.contains(&"mypkg/core/other.py".to_string()),
        "{uses:?}"
    );
    assert!(!uses.contains(&"mypkg/__init__.py".to_string()), "{uses:?}");
}

#[test]
fn a_module_file_re_exports_an_alias_of_a_dotted_import() {
    let user = "proj/user.py";
    let tree = [
        ("proj/__init__.py", ""),
        ("proj/kit/__init__.py", ""),
        ("proj/kit/tool.py", "def run():\n    return 1\n"),
        ("proj/reexp.py", "import proj.kit.tool as other2\n"),
        (
            user,
            "from .reexp import other2\n\n\ndef g():\n    return other2.run()\n",
        ),
    ];
    // The index writes the symbol of the file that holds the aliased import.
    let fake = FakeIndex::new(python(), &tree)
        .module(At(user, "other2", 1), "proj.reexp")
        .module(At(user, "other2", 2), "proj.reexp");
    let b = build_all(&tree, &fake);
    assert_eq!(
        b.targets("proj/user.py:g", "other2", 1),
        strings(&["proj/kit/tool.py"])
    );
    assert_eq!(
        b.refs_of(user),
        vec![
            ("other2".to_string(), file("proj/kit/tool.py")),
            ("other2".to_string(), file("proj/kit/tool.py")),
        ]
    );
}
