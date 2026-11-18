//! Which file a module reference means (module-file design, 6.3), seen through `graph`
//! and `module_references`: hand-made indexes that write what the real indexer writes
//! (design section 2), over small Python trees shaped like the probe.

mod common;

use montjoie_deps::testing::{At, FakeIndex};
use montjoie_deps::{Graph, ModuleRef, Use, graph, module_references};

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
        let path = montjoie_lang::parse_address(from).0;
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
fn an_absolute_name_is_looked_for_from_the_root_only() {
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
fn a_package_is_tried_before_a_module_file_of_its_name() {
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
