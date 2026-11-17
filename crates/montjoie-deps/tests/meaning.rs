//! The `meaning` hash of every definition of a tree, over small Python sources and what
//! an index made by `FakeIndex` says about them.

mod common;

use std::collections::BTreeMap;

use montjoie_deps::testing::{At, FakeIndex};
use montjoie_deps::{Place, Positions, TreeFile, What, graph, meanings};
use montjoie_lang::{Hash, Renames};

use common::{alias, binds, implied_members, parse_read, positions_of, python, tree_files};

/// Each definition's address and `meaning`, over the files of `tree` read in the order
/// `read` gives, under `renames`.
fn meanings_of(
    tree: &[(&str, &str)],
    read: &[&str],
    fake: &FakeIndex,
    renames: Option<&Renames>,
) -> BTreeMap<String, Hash> {
    meanings_by(tree, read, &positions_of(&fake.index(), tree), renames)
}

/// Each definition's address and `meaning`, over the files of `tree` read in the order
/// `read` gives, by `positions`, under `renames`.
fn meanings_by(
    tree: &[(&str, &str)],
    read: &[&str],
    positions: &Positions,
    renames: Option<&Renames>,
) -> BTreeMap<String, Hash> {
    let parsed = parse_read(tree, read);
    let files = tree_files(&parsed);
    let g = graph(&files, positions, &binds(), &alias(), &implied_members()).expect("unlimited");
    let hashes = meanings(&files, &g, &binds(), renames).expect("unlimited");
    assert_eq!(hashes.len(), g.defs.len());
    g.defs
        .iter()
        .zip(hashes)
        .map(|(d, h)| (d.address.clone(), h))
        .collect()
}

/// Each definition's address and `meaning`, over all of `files` with the references
/// `build` adds.
fn hashes(
    files: &[(&str, &str)],
    build: impl FnOnce(FakeIndex) -> FakeIndex,
) -> BTreeMap<String, Hash> {
    let fake = build(FakeIndex::new(python(), files));
    let read: Vec<&str> = files.iter().map(|(p, _)| *p).collect();
    meanings_of(files, &read, &fake, None)
}

#[test]
fn renaming_a_definition_changes_nothing() {
    let before = hashes(
        &[(
            "a.py",
            "def f():\n    return 1\n\ndef g():\n    return f()\n",
        )],
        |x| x.refer(At("a.py", "f", 2), "a.py:f"),
    );
    let after = hashes(
        &[(
            "a.py",
            "def h():\n    return 1\n\ndef g():\n    return h()\n",
        )],
        |x| x.refer(At("a.py", "h", 2), "a.py:h"),
    );
    assert_eq!(before["a.py:f"], after["a.py:h"]);
    assert_eq!(before["a.py:g"], after["a.py:g"]);
}

#[test]
fn moving_a_definition_changes_nothing() {
    let before = hashes(
        &[
            ("a.py", "def f():\n    return 1\n"),
            ("c.py", "from a import f\n\ndef g():\n    return f()\n"),
        ],
        |x| {
            x.refer(At("c.py", "a", 1), "a.py")
                .refer(At("c.py", "f", 1), "a.py:f")
                .refer(At("c.py", "f", 2), "a.py:f")
        },
    );
    let after = hashes(
        &[
            ("b.py", "def f():\n    return 1\n"),
            ("c.py", "from b import f\n\ndef g():\n    return f()\n"),
        ],
        |x| {
            x.refer(At("c.py", "b", 1), "b.py")
                .refer(At("c.py", "f", 1), "b.py:f")
                .refer(At("c.py", "f", 2), "b.py:f")
        },
    );
    assert_eq!(before["a.py:f"], after["b.py:f"]);
    assert_eq!(before["c.py:g"], after["c.py:g"]);
    assert_eq!(before["c.py"], after["c.py"]);
}

#[test]
fn renaming_a_local_changes_nothing() {
    let local = |name: &str| {
        let text = format!("def g():\n    {name} = 1\n    return {name} + 1\n");
        let tree = [("a.py", text.as_str())];
        hashes(&tree, |x| {
            x.local(At("a.py", name, 1), 4)
                .local(At("a.py", name, 2), 4)
        })["a.py:g"]
    };
    assert_eq!(local("b"), local("total"));
}

#[test]
fn renaming_a_parameter_changes_its_function() {
    let parameter = |name: &str| {
        let text = format!("def g({name}):\n    return {name}\n");
        let tree = [("a.py", text.as_str())];
        hashes(&tree, |x| x.other(At("a.py", name, 2), At("a.py", name, 1)))["a.py:g"]
    };
    assert_ne!(parameter("a"), parameter("z"));
}

#[test]
fn editing_reaches_every_user_and_no_one_else() {
    let of = |literal: &str| {
        let text = format!(
            "def f():\n    return {literal}\n\ndef g():\n    return f()\n\n\
             def h():\n    return g()\n\ndef k():\n    return 2\n"
        );
        let tree = [("a.py", text.as_str())];
        hashes(&tree, |x| {
            x.refer(At("a.py", "f", 2), "a.py:f")
                .refer(At("a.py", "g", 2), "a.py:g")
        })
    };
    let (before, after) = (of("1"), of("3"));
    for changed in ["a.py:f", "a.py:g", "a.py:h"] {
        assert_ne!(before[changed], after[changed], "{changed}");
    }
    assert_eq!(before["a.py:k"], after["a.py:k"]);
}

#[test]
fn a_class_reference_sees_the_shell_and_init_only() {
    let of = |base: &str, init: &str, run: &str| {
        let text = format!(
            "class A:\n    x = 1\n\nclass B:\n    x = 2\n\n\
             class C({base}):\n    def __init__(self):\n        self.x = {init}\n\n\
             \x20   def run(self):\n        return {run}\n\ndef make():\n    return C()\n"
        );
        let tree = [("a.py", text.as_str())];
        hashes(&tree, |x| {
            x.refer(At("a.py", base, 2), &format!("a.py:{base}"))
                .refer(At("a.py", "C", 2), "a.py:C")
        })["a.py:make"]
    };
    let before = of("B", "1", "1");
    assert_eq!(before, of("B", "1", "2"), "a method");
    assert_ne!(before, of("B", "2", "1"), "__init__");
    assert_ne!(before, of("A", "1", "1"), "the bases");
}

/// The import line is left out of `meaning` (8.5): the importing module's does not
/// follow the body of what it imports.
#[test]
fn an_import_line_does_not_carry_its_target() {
    let of = |literal: &str| {
        let text = format!("def f():\n    return {literal}\n");
        let tree = [("a.py", text.as_str()), ("b.py", "from a import f\n")];
        hashes(&tree, |x| {
            x.refer(At("b.py", "a", 1), "a.py")
                .refer(At("b.py", "f", 1), "a.py:f")
        })
    };
    let (before, after) = (of("1"), of("2"));
    assert_ne!(before["a.py:f"], after["a.py:f"]);
    assert_eq!(before["b.py"], after["b.py"]);
}

#[test]
fn outside_names_are_part_of_the_meaning() {
    let resolved = |name: &str, descriptors: &str| {
        let text = format!("import os\n\ndef g(p):\n    return os.path.{name}(p)\n");
        let tree = [("a.py", text.as_str())];
        hashes(&tree, |x| x.outside(At("a.py", name, 1), descriptors))["a.py:g"]
    };
    let join = resolved("join", "os/path/join().");
    assert_ne!(join, resolved("split", "os/path/split()."));
    // The symbol is written, not the text: the same text resolved elsewhere differs.
    assert_ne!(join, resolved("join", "posixpath/join()."));
    let unresolved = |name: &str| {
        let text = format!("def g():\n    return {name}()\n");
        hashes(&[("a.py", text.as_str())], |x| x)["a.py:g"]
    };
    assert_ne!(unresolved("foo"), unresolved("bar"));
}

#[test]
fn a_hidden_reference_still_counts() {
    let of = |literal: &str| {
        let text = format!("def g():\n    return {literal}\n\ndef f():\n    return f'{{g()=}}'\n");
        let tree = [("a.py", text.as_str())];
        hashes(&tree, |x| x.refer(At("a.py", "g", 2), "a.py:g"))["a.py:f"]
    };
    assert_ne!(of("1"), of("2"));
}

/// Three files, each with one member of a cycle: `x.py:f` calls `y.py:g` calls `z.py:h`
/// calls `x.py:f`. `f` is spelled `name`, and `h` returns `literal` more.
fn three(name: &str, literal: &str, read: &[&str]) -> BTreeMap<String, Hash> {
    let x = format!("def {name}():\n    return g()\n");
    let z = format!("def h():\n    return {name}() + {literal}\n");
    let tree = [
        ("x.py", x.as_str()),
        ("y.py", "def g():\n    return h()\n"),
        ("z.py", z.as_str()),
    ];
    let fake = FakeIndex::new(python(), &tree)
        .refer(At("x.py", "g", 1), "y.py:g")
        .refer(At("y.py", "h", 1), "z.py:h")
        .refer(At("z.py", name, 1), &format!("x.py:{name}"));
    meanings_of(&tree, read, &fake, None)
}

#[test]
fn mutual_recursion_of_two_and_three() {
    let two = |a: &str, b: &str, literal: &str| {
        // `k`, outside the cycle, calls a member.
        let text = format!(
            "def {a}(n):\n    return {b}(n)\n\ndef {b}(n):\n    return {a}(n) + {literal}\n\n\
             def k():\n    return {a}(0)\n"
        );
        let tree = [("m.py", text.as_str())];
        let h = hashes(&tree, |x| {
            x.refer(At("m.py", b, 1), &format!("m.py:{b}"))
                .refer(At("m.py", a, 2), &format!("m.py:{a}"))
                .refer(At("m.py", a, 3), &format!("m.py:{a}"))
        });
        (
            h[&format!("m.py:{a}")],
            h[&format!("m.py:{b}")],
            h["m.py:k"],
        )
    };
    let (a, b, k) = two("a", "b", "1");
    assert_ne!(a, b);
    assert_eq!(two("p", "q", "1"), (a, b, k));
    let (a2, b2, k2) = two("a", "b", "2");
    assert_ne!(a, a2);
    assert_ne!(b, b2);
    assert_ne!(k, k2);

    let forward = three("f", "1", &["x.py", "y.py", "z.py"]);
    let members =
        |h: &BTreeMap<String, Hash>, f: &str| [h[&format!("x.py:{f}")], h["y.py:g"], h["z.py:h"]];
    let before = members(&forward, "f");
    assert_eq!(
        members(&three("f", "1", &["z.py", "x.py", "y.py"]), "f"),
        before
    );
    assert_eq!(
        members(&three("ff", "1", &["y.py", "z.py", "x.py"]), "ff"),
        before
    );
    let edited = members(&three("f", "2", &["x.py", "y.py", "z.py"]), "f");
    for (b, e) in before.iter().zip(&edited) {
        assert_ne!(b, e);
    }
}

#[test]
fn equal_members_share_a_meaning() {
    let h = hashes(
        &[(
            "a.py",
            "def a():\n    return b()\n\ndef b():\n    return a()\n",
        )],
        |x| {
            x.refer(At("a.py", "b", 1), "a.py:b")
                .refer(At("a.py", "a", 2), "a.py:a")
        },
    );
    assert_eq!(h["a.py:a"], h["a.py:b"]);
}

#[test]
fn self_recursion() {
    let of = |name: &str| {
        let text = format!("def {name}(n):\n    return {name}(n)\n");
        let tree = [("a.py", text.as_str())];
        hashes(&tree, |x| {
            x.refer(At("a.py", name, 2), &format!("a.py:{name}"))
        })[&format!("a.py:{name}")]
    };
    assert_eq!(of("f"), of("g"));
    // Not the hash of the same text without the cycle.
    let other = hashes(&[("a.py", "def f(n):\n    return f(n)\n")], |x| x)["a.py:f"];
    assert_ne!(of("f"), other);
}

#[test]
fn formatting_changes_nothing() {
    let refer = |x: FakeIndex| {
        x.refer(At("b.py", "a", 1), "a.py")
            .refer(At("b.py", "f", 1), "a.py:f")
            .refer(At("b.py", "f", 2), "a.py:f")
    };
    let plain = hashes(
        &[
            ("a.py", "def f():\n    return 'x' + 'y'\n"),
            ("b.py", "from a import f\n\ndef g():\n    return f() + 1\n"),
        ],
        refer,
    );
    let formatted = hashes(
        &[
            (
                "a.py",
                "# the f\n\n\ndef f():\n    \"\"\"Return xy.\"\"\"\n\n    return \"x\" + \"y\"  # both\n",
            ),
            (
                "b.py",
                "from a import f\n\n\n\ndef g():\n    # one more\n    return (f() + 1)\n",
            ),
        ],
        refer,
    );
    assert_eq!(plain, formatted);
}

#[test]
fn under_renames_text_follows() {
    let of = |name: &str, renames: Option<&Renames>| {
        let text = format!("def g(x):\n    return x.{name}()\n");
        let tree = [("a.py", text.as_str())];
        let fake = FakeIndex::new(python(), &tree);
        meanings_of(&tree, &["a.py"], &fake, renames)["a.py:g"]
    };
    let renames = Renames {
        names: [("frob".to_string(), "zap".to_string())].into(),
        modules: Vec::new(),
    };
    assert_ne!(of("frob", None), of("zap", None));
    // Both are written as `frob`, the smaller of the two.
    assert_eq!(of("frob", Some(&renames)), of("zap", Some(&renames)));
    assert_eq!(of("zap", Some(&renames)), of("frob", None));
}

/// Under a chain (`f`→`f2`→`f3`) or a swap (`f`→`h`, `h`→`f`), every name of the class
/// is written as its smallest, so whichever of them a text holds at either end, the
/// `meaning` is the same; a name in no class is written as it is.
#[test]
fn under_renames_a_class_is_written_as_its_smallest_name() {
    let of = |name: &str, renames: Option<&Renames>| {
        let text = format!("def g(x):\n    return x.{name}()\n");
        let tree = [("a.py", text.as_str())];
        let fake = FakeIndex::new(python(), &tree);
        meanings_of(&tree, &["a.py"], &fake, renames)["a.py:g"]
    };
    let map = |pairs: &[(&str, &str)]| Renames {
        names: pairs
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        modules: Vec::new(),
    };
    let chain = map(&[("f", "f2"), ("f2", "f3")]);
    for name in ["f", "f2", "f3"] {
        assert_eq!(of(name, Some(&chain)), of("f", None), "{name}");
    }
    assert_eq!(of("k", Some(&chain)), of("k", None));
    let swap = map(&[("f", "h"), ("h", "f")]);
    assert_eq!(of("h", Some(&swap)), of("f", None));
    assert_eq!(of("f", Some(&swap)), of("f", None));
}

#[test]
#[should_panic(expected = "the files the graph was built from")]
fn other_files_than_the_graphs_are_refused() {
    let tree = [("a.py", "def f():\n    pass\n"), ("b.py", "x = 1\n")];
    let fake = FakeIndex::new(python(), &tree);
    let parsed = parse_read(&tree, &["a.py", "b.py"]);
    let files = tree_files(&parsed);
    let g = graph(
        &files,
        &positions_of(&fake.index(), &tree),
        &binds(),
        &alias(),
        &implied_members(),
    )
    .expect("unlimited");
    let swapped: Vec<TreeFile> = vec![files[1], files[0]];
    let _ = meanings(&swapped, &g, &binds(), None);
}

/// `positions` with the name `at` defined at the own names `own`: each a path, the text
/// just before the name, and the name, the first place they are found.
fn defined_at(
    tree: &[(&str, &str)],
    positions: &mut Positions,
    at: (&str, &str, &str),
    own: &[(&str, &str, &str)],
) {
    let range_of = |path: &str, before: &str, name: &str| {
        let (_, text) = tree.iter().find(|(p, _)| *p == path).expect("a file");
        let start = text.find(&format!("{before}{name}")).expect("in the file") + before.len();
        start..start + name.len()
    };
    let (path, before, name) = at;
    let range = range_of(path, before, name);
    let places = own
        .iter()
        .map(|&(p, before, name)| Place {
            path: p.to_string(),
            range: range_of(p, before, name),
        })
        .collect();
    let file = positions
        .files
        .iter_mut()
        .find(|f| f.path == path)
        .expect("the file has names");
    let name = file
        .names
        .iter_mut()
        .find(|n| n.range == range)
        .expect("a name of the index");
    name.what = What::Defined(places);
}

#[test]
fn several_targets_are_written_in_no_address_order() {
    // `g` calls `f`, defined in two files, one of which is renamed so that the
    // address order of the two flips.
    let of = |other: &str| {
        let tree = [
            ("b.py", "def f():\n    return 2\n"),
            (other, "def f():\n    return 1\n"),
            ("c.py", "def g():\n    return f()\n"),
        ];
        let fake = FakeIndex::new(python(), &tree).refer(At("c.py", "f", 1), "b.py:f");
        let mut positions = positions_of(&fake.index(), &tree);
        defined_at(
            &tree,
            &mut positions,
            ("c.py", "return ", "f"),
            &[("b.py", "def ", "f"), (other, "def ", "f")],
        );
        meanings_by(&tree, &["b.py", other, "c.py"], &positions, None)["c.py:g"]
    };
    assert_eq!(of("a.py"), of("z.py"));
}

#[test]
fn a_fellow_and_another_target_are_written_in_no_address_order() {
    // In the cycle `a`, `b`, the call in `b` is to the member `a` and to `a` of another
    // file, whose name puts it before or after the cycle's file.
    let of = |other: &str| {
        let tree = [
            (
                "m.py",
                "def a():\n    return b()\n\ndef b():\n    return a()\n",
            ),
            (other, "def a():\n    return 7\n"),
        ];
        let fake = FakeIndex::new(python(), &tree)
            .refer(At("m.py", "b", 1), "m.py:b")
            .refer(At("m.py", "a", 2), "m.py:a");
        let mut positions = positions_of(&fake.index(), &tree);
        defined_at(
            &tree,
            &mut positions,
            ("m.py", "return ", "a"),
            &[("m.py", "def ", "a"), (other, "def ", "a")],
        );
        let h = meanings_by(&tree, &["m.py", other], &positions, None);
        (h["m.py:a"], h["m.py:b"])
    };
    assert_eq!(of("l.py"), of("o.py"));
}

/// A container's `meaning` covers its shell alone (8.5): a method gained changes
/// neither the class's `meaning` nor that of a function that mentions the class; a
/// statement of the class's own still changes it.
#[test]
fn a_method_gained_changes_no_meaning() {
    let of = |x: &str, extra: &str| {
        let text = format!(
            "class C:\n    x = {x}\n\n    def run(self):\n        return 1\n{extra}\n\
             def make():\n    return C()\n"
        );
        let tree = [("a.py", text.as_str())];
        hashes(&tree, |f| f.refer(At("a.py", "C", 2), "a.py:C"))
    };
    let before = of("1", "");
    let after = of("1", "\n    def extra(self):\n        return 2\n");
    assert_eq!(before["a.py:C"], after["a.py:C"]);
    assert_eq!(before["a.py:make"], after["a.py:make"]);
    let shell = of("2", "");
    assert_ne!(before["a.py:C"], shell["a.py:C"]);
    assert_ne!(before["a.py:make"], shell["a.py:make"]);
}

/// A function gained by a module changes no `meaning` of a definition in another file
/// that refers to the module by name.
#[test]
fn a_function_gained_by_a_module_changes_no_meaning() {
    let of = |extra: &str| {
        let a = format!("def f():\n    return 1\n{extra}");
        let tree = [
            ("a.py", a.as_str()),
            ("b.py", "import a\n\n\ndef g():\n    return a.f()\n"),
        ];
        hashes(&tree, |x| {
            x.refer(At("b.py", "a", 2), "a.py")
                .refer(At("b.py", "f", 1), "a.py:f")
        })
    };
    let (before, after) = (of(""), of("\n\ndef extra():\n    return 2\n"));
    assert_eq!(before["a.py"], after["a.py"]);
    assert_eq!(before["b.py:g"], after["b.py:g"]);
}

/// An import binds a name; it is not a use (8.4), and the statement is left out of
/// `meaning` (8.5): a module that gains an import keeps its `meaning`, and so does a
/// definition in another file that refers to the module by name.
#[test]
fn adding_an_import_changes_no_meaning() {
    let of = |imports: &str| {
        let m = format!("{imports}def f():\n    return 1\n");
        let tree = [
            ("m.py", m.as_str()),
            ("c.py", "import m\n\n\ndef g():\n    return m.f()\n"),
        ];
        hashes(&tree, |x| {
            x.refer(At("c.py", "m", 1), "m.py")
                .refer(At("c.py", "m", 2), "m.py")
                .refer(At("c.py", "f", 1), "m.py:f")
        })
    };
    let (before, after) = (of(""), of("import os\n\n\n"));
    assert_eq!(before["m.py"], after["m.py"]);
    assert_eq!(before["m.py:f"], after["m.py:f"]);
    assert_eq!(before["c.py:g"], after["c.py:g"]);
}

/// Import lines rewritten, explicit names against `*`, every use resolving to the same
/// definitions: no `meaning` changes, neither the module's, nor its function's, nor
/// that of a definition that refers to the module by name.
#[test]
fn rewriting_import_lines_changes_no_meaning() {
    let a = "def f():\n    return 1\n\n\ndef g():\n    return 2\n";
    let c = "import m\n\n\ndef k():\n    return m.h()\n";
    let of = |line: &str, n: usize| {
        let m = format!("{line}\nprint(f)\n\n\ndef h():\n    return f() + g()\n");
        let tree = [("a.py", a), ("m.py", m.as_str()), ("c.py", c)];
        hashes(&tree, |x| {
            x.refer(At("m.py", "f", n), "a.py:f")
                .refer(At("m.py", "f", n + 1), "a.py:f")
                .refer(At("m.py", "g", n), "a.py:g")
                .refer(At("c.py", "m", 2), "m.py")
                .refer(At("c.py", "h", 1), "m.py:h")
        })
    };
    let explicit = of("from a import f, g\n", 2);
    let star = of("from a import *\n", 1);
    assert_eq!(explicit, star);
}

/// The same text of a user, its use resolved to another definition with another body,
/// because an import line now names another module: the user's `meaning` differs, the
/// importing module's does not.
#[test]
fn an_import_that_now_binds_another_definition_changes_its_users() {
    let a = "def f():\n    return 1\n";
    let b = "def f():\n    return 2\n";
    let of = |module: &str| {
        let c = format!("from {module} import f\n\n\ndef g():\n    return f()\n");
        let tree = [("a.py", a), ("b.py", b), ("c.py", c.as_str())];
        hashes(&tree, |x| {
            x.refer(At("c.py", module, 1), &format!("{module}.py"))
                .refer(At("c.py", "f", 1), &format!("{module}.py:f"))
                .refer(At("c.py", "f", 2), &format!("{module}.py:f"))
        })
    };
    let (before, after) = (of("a"), of("b"));
    assert_ne!(before["a.py:f"], before["b.py:f"]);
    assert_ne!(before["c.py:g"], after["c.py:g"]);
    assert_eq!(before["c.py"], after["c.py"]);
}

/// A reference to a module writes none of its `meaning` (8.4, 8.5): editing a top-level
/// statement of `a.py` changes the module's `meaning` and not that of a function that
/// writes `a.f()`; editing `a.py:f` changes it.
#[test]
fn mentioning_a_module_carries_none_of_its_meaning() {
    let of = |top: &str, body: &str| {
        let a = format!("print({top})\n\n\ndef f():\n    return {body}\n");
        let tree = [
            ("a.py", a.as_str()),
            ("b.py", "import a\n\n\ndef g():\n    return a.f()\n"),
        ];
        hashes(&tree, |x| {
            x.refer(At("b.py", "a", 2), "a.py")
                .refer(At("b.py", "f", 1), "a.py:f")
        })
    };
    let before = of("1", "1");
    let top = of("2", "1");
    assert_ne!(before["a.py"], top["a.py"]);
    assert_eq!(before["b.py:g"], top["b.py:g"]);
    let body = of("1", "2");
    assert_ne!(before["b.py:g"], body["b.py:g"]);
}

/// The same text of a function, referring to module `a` or to module `b` renamed from
/// it with another top-level statement: the same `meaning`.
#[test]
fn two_modules_are_written_alike() {
    let of = |module: &str, top: &str| {
        let m = format!("print({top})\n\n\ndef f():\n    return 1\n");
        let path = format!("{module}.py");
        let c = format!("import {module} as m\n\n\ndef g():\n    return m.f()\n");
        let tree = [(path.as_str(), m.as_str()), ("c.py", c.as_str())];
        hashes(&tree, |x| {
            x.refer(At("c.py", "m", 2), &path)
                .refer(At("c.py", "f", 1), &format!("{path}:f"))
        })
    };
    let (a, b) = (of("a", "1"), of("b", "2"));
    assert_ne!(a["a.py"], b["b.py"]);
    assert_eq!(a["c.py:g"], b["c.py:g"]);
}

/// A reference to a class is still written by the class's `meaning`: editing its shell
/// changes its users.
#[test]
fn a_class_is_still_written_by_its_meaning() {
    let of = |x: &str| {
        let a = format!("class C:\n    x = {x}\n");
        let tree = [
            ("a.py", a.as_str()),
            ("b.py", "from a import C\n\n\ndef g():\n    return C()\n"),
        ];
        hashes(&tree, |f| f.refer(At("b.py", "C", 2), "a.py:C"))
    };
    let (before, after) = (of("1"), of("2"));
    assert_ne!(before["a.py:C"], after["a.py:C"]);
    assert_ne!(before["b.py:g"], after["b.py:g"]);
}

/// A module in a cycle: its top-level code calls `b.g`, which mentions the module. A
/// reference to a module carries no `meaning`, so it puts the module in no component
/// with `g`: editing the module's top-level code changes the module's `meaning` and
/// not `g`'s; editing `g` changes the module's.
#[test]
fn a_module_in_a_cycle_carries_none_of_its_meaning() {
    let of = |top: &str, body: &str| {
        let a = format!("import b\n\nprint({top})\nb.g()\n\n\ndef h():\n    return 1\n");
        let b = format!("import a\n\n\ndef g():\n    return a.h() + {body}\n");
        let tree = [("a.py", a.as_str()), ("b.py", b.as_str())];
        hashes(&tree, |x| {
            x.refer(At("a.py", "b", 2), "b.py")
                .refer(At("a.py", "g", 1), "b.py:g")
                .refer(At("b.py", "a", 2), "a.py")
                .refer(At("b.py", "h", 1), "a.py:h")
        })
    };
    let before = of("1", "1");
    let top = of("2", "1");
    assert_ne!(before["a.py"], top["a.py"]);
    assert_eq!(before["b.py:g"], top["b.py:g"]);
    let body = of("1", "2");
    assert_ne!(before["b.py:g"], body["b.py:g"]);
    assert_ne!(before["a.py"], body["a.py"]);
}
