//! `leyline rename TARGET NEW --dry-run` (structural rename design, decisions 1, 2, 4,
//! 5 and 8): the target found among HEAD's definitions, the refusals, the byte ranges of
//! HEAD's files that would be rewritten, each the old name's bytes, and the three lists
//! of what was not updated. Every repository is planted by [`planted`], with a fake
//! indexer serving the index given.
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use common::{History, Out, run_in_env};
use serde_json::{Value, json};
use sorcerer_leyline_deps::testing::{At, FakeIndex};

fn python() -> &'static sorcerer_leyline_lang::Language {
    sorcerer_leyline_lang::by_name("python").expect("python is registered")
}

/// The index of `files` with no reference but those the test adds.
fn index(files: &[(&str, &str)]) -> FakeIndex {
    FakeIndex::new(python(), files)
}

/// The tree's `files`, committed, with a fake indexer serving `index` for its tree: the
/// one way every test of this file plants its repository. A file is text or any bytes.
fn planted<T: AsRef<[u8]>>(files: &[(&str, T)], index: FakeIndex) -> History {
    let mut h = History::new();
    for (path, bytes) in files {
        h.write(path, bytes);
    }
    h.fake("head", index.scip());
    h.commit("head");
    h
}

/// The directory the child sees as its home, with no git configuration in it, so that
/// the machine's global excludes file is never read.
fn home() -> PathBuf {
    let home = std::env::temp_dir().join(format!("leyline-cli-rename-home-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    home
}

/// The variables that keep the machine's git configuration from the child, then `more`.
fn isolated(more: Vec<(&'static str, OsString)>) -> Vec<(&'static str, OsString)> {
    let home = home();
    let mut env = more;
    env.extend([
        ("HOME", home.clone().into_os_string()),
        ("XDG_CONFIG_HOME", home.join("xdg").into_os_string()),
        ("GIT_CONFIG_GLOBAL", OsString::from("/dev/null")),
        ("GIT_CONFIG_SYSTEM", OsString::from("/dev/null")),
        ("GIT_CONFIG_NOSYSTEM", OsString::from("1")),
    ]);
    env
}

/// The binary on the repository's store, with the fake indexer, expecting `code`.
fn run(h: &History, args: &[&str], code: i32) -> Out {
    run_in_env(&h.store(), &h.r, args, code, &isolated(h.fake_env()))
}

/// [`run`] with these variables too.
fn run_env(h: &History, args: &[&str], code: i32, more: &[(&'static str, OsString)]) -> Out {
    let mut env = h.fake_env();
    env.extend(more.iter().cloned());
    run_in_env(&h.store(), &h.r, args, code, &isolated(env))
}

/// `rename TARGET NEW --dry-run --json`, which succeeds, parsed.
fn dry_run(h: &History, target: &str, new: &str) -> Value {
    let out = run(h, &["rename", target, new, "--dry-run", "--json"], 0);
    serde_json::from_str(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", out.stdout))
}

/// The message of `rename TARGET NEW --dry-run --json`, which fails with `code`.
fn refused_with(h: &History, target: &str, new: &str, code: i32) -> String {
    let out = run(h, &["rename", target, new, "--dry-run", "--json"], code);
    assert_eq!(out.stdout, "", "nothing is written to stdout");
    out.stderr
}

/// [`refused_with`] status 1.
fn refused(h: &History, target: &str, new: &str) -> String {
    refused_with(h, target, new, 1)
}

/// The answer's `edits`, as (address, count).
fn edits(v: &Value) -> Vec<(String, u64)> {
    v["edits"]
        .as_array()
        .unwrap_or_else(|| panic!("{v}"))
        .iter()
        .map(|e| {
            (
                e["address"].as_str().unwrap().to_string(),
                e["places"].as_u64().unwrap(),
            )
        })
        .collect()
}

/// `pairs` as owned (text, count).
fn counted(pairs: &[(&str, u64)]) -> Vec<(String, u64)> {
    pairs.iter().map(|&(a, n)| (a.to_string(), n)).collect()
}

const A: &str = "def f():\n    return 1\n\n\ndef g():\n    return f()\n";
const PKG: &str = "from a import f\n";
const B: &str = "import a\n\n\ndef h():\n    return a.f()\n";
const C: &str = "import pkg\n\n\ndef k():\n    return pkg.f()\n";

/// `a.py:f`, used in its own file, imported by `pkg`, used as `a.f` in `b.py` and as
/// `pkg.f` in `c.py`.
fn five_places() -> History {
    let files: &[(&str, &str)] = &[
        ("a.py", A),
        ("pkg/__init__.py", PKG),
        ("b.py", B),
        ("c.py", C),
    ];
    planted(
        files,
        index(files)
            .refer(At("a.py", "f", 2), "a.py:f")
            .refer(At("pkg/__init__.py", "f", 1), "a.py:f")
            .refer(At("b.py", "f", 1), "a.py:f")
            .refer(At("c.py", "f", 1), "a.py:f"),
    )
}

#[test]
fn every_occurrence_of_the_target_is_an_edit() {
    let h = five_places();
    assert_eq!(
        dry_run(&h, "f", "start"),
        json!({
            "target": "a.py:f",
            "new": "start",
            "family": [],
            "edits": [
                {"address": "a.py:f", "places": 1},
                {"address": "a.py:g", "places": 1},
                {"address": "b.py:h", "places": 1},
                {"address": "c.py:k", "places": 1},
                {"address": "pkg/__init__.py", "places": 1},
            ],
            "files": [
                {"path": "a.py", "places": 2},
                {"path": "b.py", "places": 1},
                {"path": "c.py", "places": 1},
                {"path": "pkg/__init__.py", "places": 1},
            ],
            "exports": [],
            "not_settled": [],
            "mentions": [],
            "files_not_read": [],
            "written": false,
        })
    );
    // The keys in this order.
    let text = run(&h, &["rename", "f", "start", "--dry-run", "--json"], 0).stdout;
    let place = |key: &str| {
        text.find(&format!("\n  \"{key}\":"))
            .unwrap_or_else(|| panic!("{key}: {text}"))
    };
    let order = [
        "target",
        "new",
        "family",
        "edits",
        "files",
        "exports",
        "not_settled",
        "mentions",
        "files_not_read",
        "written",
    ]
    .map(place);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{text}");
    // The text says the same.
    assert_eq!(
        run(&h, &["rename", "f", "start", "--dry-run"], 0).stdout,
        "a.py:f  1\n\
         a.py:g  1\n\
         b.py:h  1\n\
         c.py:k  1\n\
         pkg/__init__.py  1\n\
         files:\n\
         \x20 a.py  2\n\
         \x20 b.py  1\n\
         \x20 c.py  1\n\
         \x20 pkg/__init__.py  1\n\
         not settled: 0\n\
         mentions: 0\n\
         files not read: 0\n\
         dry run: a.py:f to start, 5 places in 4 files; nothing written\n"
    );
}

#[test]
fn an_alias_is_kept() {
    let files: &[(&str, &str)] = &[
        ("a.py", "def f():\n    return 1\n"),
        (
            "b.py",
            "from a import f as g\n\n\ndef h():\n    return g()\n",
        ),
    ];
    let h = planted(
        files,
        index(files)
            .refer_text("b.py", "f as g", 1, "a.py:f")
            .refer(At("b.py", "g", 2), "a.py:f"),
    );
    let v = dry_run(&h, "f", "start");
    // The imported name, inside the clause; not the alias, nor its use in `h`.
    assert_eq!(edits(&v), counted(&[("a.py:f", 1), ("b.py", 1)]));
}

#[test]
fn an_alias_spelled_as_the_old_name_is_renamed() {
    let files: &[(&str, &str)] = &[
        ("a.py", "def f():\n    return 1\n"),
        (
            "b.py",
            "from a import f as f\n\n\ndef h():\n    return f()\n",
        ),
    ];
    let h = planted(
        files,
        index(files)
            .refer_text("b.py", "f as f", 1, "a.py:f")
            .refer(At("b.py", "f", 3), "a.py:f"),
    );
    let v = dry_run(&h, "f", "start");
    assert_eq!(
        edits(&v),
        counted(&[("a.py:f", 1), ("b.py", 2), ("b.py:h", 1)])
    );
}

/// A property's second definition and the decorator that names it are references to the
/// first in the index. A property inside a class is a method, which this build refuses,
/// so the two definitions here are at the top of the module, in the property's shape.
#[test]
fn a_property_is_renamed_with_its_second_definition() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "@property\ndef size():\n    return 1\n\n\n@size.setter\ndef size(v):\n    pass\n\n\n\
         def use():\n    return size\n",
    )];
    let h = planted(
        files,
        index(files)
            .refer(At("a.py", "size", 2), "a.py:size")
            .refer(At("a.py", "size", 3), "a.py:size")
            .refer(At("a.py", "size", 4), "a.py:size"),
    );
    let v = dry_run(&h, "size", "extent");
    // Both definitions' own names and the decorator, in the two definitions of the
    // address; and the use.
    assert_eq!(edits(&v), counted(&[("a.py:size", 3), ("a.py:use", 1)]));
}

#[test]
fn a_constant_assigned_again_is_renamed_everywhere() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "X = 1\nX += 1\n\n\ndef f():\n    global X\n    X = 2\n    return X\n",
    )];
    let h = planted(
        files,
        index(files)
            .define(At("a.py", "X", 2), "a.py:X")
            .refer(At("a.py", "X", 3), "a.py:X")
            .define(At("a.py", "X", 4), "a.py:X")
            .refer(At("a.py", "X", 5), "a.py:X"),
    );
    let v = dry_run(&h, "X", "Y");
    assert_eq!(
        edits(&v),
        counted(&[("a.py", 1), ("a.py:X", 1), ("a.py:f", 3)])
    );
}

/// `pkg/a.py:f`, listed in its own module's export list, in that of `pkg`, which imports
/// it plainly, and in that of `star`, which imports it through a star; and `other.py`,
/// whose export list names an `f` of its own.
fn exported() -> History {
    let files: &[(&str, &str)] = &[
        (
            "pkg/a.py",
            "__all__ = [\"f\"]\n\n\ndef f():\n    return 1\n",
        ),
        ("pkg/__init__.py", "from .a import f\n\n__all__ = [\"f\"]\n"),
        ("pkg/star.py", "from .a import *\n\n__all__ = (\"f\",)\n"),
        (
            "other.py",
            "__all__ = [\"f\"]\n\n\ndef f():\n    return 2\n",
        ),
    ];
    planted(
        files,
        index(files).refer(At("pkg/__init__.py", "f", 1), "pkg/a.py:f"),
    )
}

#[test]
fn an_export_entry_is_an_edit_where_the_module_binds_the_name() {
    let v = dry_run(&exported(), "pkg/a.py:f", "start");
    // An entry belongs to the definition of the list, a constant of the module.
    assert_eq!(
        edits(&v),
        counted(&[
            ("pkg/__init__.py", 1),
            ("pkg/__init__.py:__all__", 1),
            ("pkg/a.py:__all__", 1),
            ("pkg/a.py:f", 1),
            ("pkg/star.py:__all__", 1),
        ])
    );
    assert_eq!(
        v["exports"],
        json!([
            {"path": "pkg/__init__.py", "line": 3},
            {"path": "pkg/a.py", "line": 1},
            {"path": "pkg/star.py", "line": 3},
        ])
    );
}

#[test]
fn an_export_entry_elsewhere_is_not() {
    let v = dry_run(&exported(), "pkg/a.py:f", "start");
    assert!(
        edits(&v).iter().all(|(a, _)| !a.starts_with("other.py")),
        "{v}"
    );
    assert!(
        v["files"]
            .as_array()
            .unwrap()
            .iter()
            .all(|f| f["path"] != "other.py"),
        "{v}"
    );
    // Renamed itself, `other.py:f` has its own entry, and none of `pkg`'s.
    let v = dry_run(&exported(), "other.py:f", "start");
    assert_eq!(
        edits(&v),
        counted(&[("other.py:__all__", 1), ("other.py:f", 1)])
    );
    assert_eq!(v["exports"], json!([{"path": "other.py", "line": 1}]));
}

#[test]
fn an_edit_is_only_ever_the_old_name() {
    let files: &[(&str, &str)] = &[
        ("a.py", "def f():\n    return 1\n"),
        (
            "b.py",
            "from a import f as g\n\n\nclass C:\n    pass\n\n\ndef h():\n    return g(), C()\n",
        ),
    ];
    let h = planted(
        files,
        index(files)
            .refer_text("b.py", "f as g", 1, "a.py:f")
            .refer(At("b.py", "g", 2), "a.py:f")
            .refer(At("b.py", "C", 2), "a.py:f"),
    );
    let v = dry_run(&h, "f", "start");
    // The use written under the alias and the class are not the old name.
    assert_eq!(edits(&v), counted(&[("a.py:f", 1), ("b.py", 1)]));
}

#[test]
fn a_name_after_wide_characters() {
    let files: &[(&str, &str)] = &[
        ("a.py", "def f():\n    return 1\n"),
        (
            "b.py",
            "from a import f\n\n\ndef h():\n    return \"\u{1d11e}\u{1d11e}\", f()\n",
        ),
    ];
    let h = planted(
        files,
        index(files)
            .refer(At("b.py", "f", 1), "a.py:f")
            .refer(At("b.py", "f", 2), "a.py:f"),
    );
    let v = dry_run(&h, "f", "start");
    // The use after the astral characters is an edit: its range holds the old name.
    assert_eq!(
        edits(&v),
        counted(&[("a.py:f", 1), ("b.py", 1), ("b.py:h", 1)])
    );
}

/// An occurrence of the target in a file the engine does not read is not an edit.
#[test]
fn an_occurrence_in_a_file_not_read_is_not_an_edit() {
    let files: &[(&str, &str)] = &[
        ("a.py", "def f():\n    return 1\n"),
        ("b.pyi", "from a import f\n"),
    ];
    let h = planted(files, index(files).refer(At("b.pyi", "f", 1), "a.py:f"));
    let v = dry_run(&h, "f", "start");
    assert_eq!(edits(&v), counted(&[("a.py:f", 1)]));
}

/// The tree of [`five_places`], with `star/__init__.py` star-importing `a` and `d.py`
/// writing `star.f`, at which the index says nothing.
fn five_places_and_a_star() -> History {
    let files: &[(&str, &str)] = &[
        ("a.py", A),
        ("pkg/__init__.py", PKG),
        ("b.py", B),
        ("c.py", C),
        ("star/__init__.py", "from a import *\n"),
        ("d.py", "import star\n\n\ndef m():\n    return star.f()\n"),
    ];
    planted(
        files,
        index(files)
            .refer(At("a.py", "f", 2), "a.py:f")
            .refer(At("pkg/__init__.py", "f", 1), "a.py:f")
            .refer(At("b.py", "f", 1), "a.py:f")
            .refer(At("c.py", "f", 1), "a.py:f")
            .refer(At("star/__init__.py", "a", 1), "a.py")
            .refer(At("d.py", "star", 2), "star/__init__.py"),
    )
}

#[test]
fn the_same_request_gives_the_same_bytes() {
    for h in [five_places(), five_places_and_a_star()] {
        for format in [&["--json"][..], &[]] {
            let mut args = vec!["rename", "f", "start", "--dry-run"];
            args.extend(format);
            let first = run(&h, &args, 0).stdout;
            assert_eq!(run(&h, &args, 0).stdout, first);
            let one = [("RAYON_NUM_THREADS", OsString::from("1"))];
            assert_eq!(run_env(&h, &args, 0, &one).stdout, first);
        }
    }
    // The name the engine settled is among the edits of the second tree.
    let v = dry_run(&five_places_and_a_star(), "f", "start");
    assert!(edits(&v).contains(&("d.py:m".to_string(), 1)), "{v}");
}

const STAR_A: &str = "__all__ = [\"f\"]\n\n\ndef f():\n    return 1\n";
const STAR_INIT: &str = "from ._a import *\n";
const STAR_TEST: &str = "import pkg\n\n\ndef test_f():\n    assert pkg.f() == 1\n";

/// `pkg/_a.py:f`, in its module's export list; `pkg` star-imports `_a`; the test calls
/// `pkg.f()`, at whose `f` the index says nothing, as the real indexer says nothing.
fn star_reexport() -> History {
    let files: &[(&str, &str)] = &[
        ("pkg/_a.py", STAR_A),
        ("pkg/__init__.py", STAR_INIT),
        ("tests/test_a.py", STAR_TEST),
    ];
    planted(
        files,
        index(files)
            .refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
            .refer(At("tests/test_a.py", "pkg", 2), "pkg/__init__.py"),
    )
}

#[test]
fn a_name_the_engine_settled_through_a_star_import_is_an_edit() {
    let v = dry_run(&star_reexport(), "f", "start");
    assert_eq!(
        edits(&v),
        counted(&[
            ("pkg/_a.py:__all__", 1),
            ("pkg/_a.py:f", 1),
            ("tests/test_a.py:test_f", 1),
        ])
    );
    assert_eq!(
        v["files"],
        json!([
            {"path": "pkg/_a.py", "places": 2},
            {"path": "tests/test_a.py", "places": 1},
        ])
    );
}

#[test]
fn a_bare_name_brought_by_a_star_import_is_an_edit() {
    let files: &[(&str, &str)] = &[
        ("pkg/__init__.py", ""),
        ("pkg/_a.py", "def f():\n    return 1\n"),
        (
            "u.py",
            "from pkg._a import *\n\n\ndef t():\n    return f()\n",
        ),
        (
            "v.py",
            "from pkg._a import *\n\n\ndef w():\n    return f()\n",
        ),
    ];
    // At `u.py`'s `f` the index says it is the module it star-imports; at `v.py`'s it
    // says nothing.
    let h = planted(
        files,
        index(files)
            .refer_text("u.py", "pkg._a", 1, "pkg/_a.py")
            .refer(At("u.py", "f", 1), "pkg/_a.py")
            .refer_text("v.py", "pkg._a", 1, "pkg/_a.py"),
    );
    let v = dry_run(&h, "f", "start");
    assert_eq!(edits(&v), counted(&[("pkg/_a.py:f", 1), ("u.py:t", 1)]));
}

/// Built on the graph's test of a name turned away: the index says `a.Response` is
/// `a.py:Request`, whose name it is not.
#[test]
fn a_name_the_engine_turned_away_is_not_an_edit() {
    let files: &[(&str, &str)] = &[
        ("a.py", "class Request:\n    pass\n"),
        (
            "b.py",
            "import a\n\n\ndef g():\n    return a.Response(zed)\n",
        ),
    ];
    let h = planted(
        files,
        index(files)
            .refer(At("b.py", "a", 2), "a.py")
            .refer(At("b.py", "Response", 1), "a.py:Request"),
    );
    let v = dry_run(&h, "Request", "Reply");
    assert_eq!(edits(&v), counted(&[("a.py:Request", 1)]));
}

#[test]
fn a_name_settled_on_the_target_and_another_definition_is_an_edit() {
    let files: &[(&str, &str)] = &[
        ("pkg/_a.py", "def f():\n    return 1\n"),
        ("pkg/_b.py", "def f():\n    return 2\n"),
        ("pkg/__init__.py", "from ._a import f\n"),
        ("u.py", "import pkg\n\n\ndef t():\n    return pkg.f()\n"),
    ];
    // The index makes `pkg/_b.py:f`'s own name a definition of `pkg/_a.py:f`'s symbol,
    // so the name `pkg` imports is both definitions, and so is `pkg.f` in `u.py`.
    let h = planted(
        files,
        index(files)
            .define(At("pkg/_b.py", "f", 1), "pkg/_a.py:f")
            .refer(At("pkg/__init__.py", "f", 1), "pkg/_a.py:f")
            .refer(At("u.py", "pkg", 2), "pkg/__init__.py"),
    );
    let v = dry_run(&h, "pkg/_a.py:f", "start");
    assert_eq!(
        edits(&v),
        counted(&[
            ("pkg/__init__.py", 1),
            ("pkg/_a.py:f", 1),
            ("pkg/_b.py:f", 1),
            ("u.py:t", 1),
        ])
    );
}

#[test]
fn a_file_with_an_engine_settled_edit_that_differs_from_head_is_refused() {
    let h = star_reexport();
    h.write("tests/test_a.py", format!("{STAR_TEST}# more\n"));
    let message = refused(&h, "f", "start");
    assert!(
        message.contains("differ from HEAD in the working folder: tests/test_a.py"),
        "{message}"
    );
}

#[test]
fn rename_without_dry_run_writes_nothing_yet() {
    let h = five_places();
    let out = run(&h, &["rename", "f", "start"], 1);
    assert_eq!(
        out.stderr,
        "leyline: rename writes nothing yet: pass --dry-run\n"
    );
}

#[test]
fn several_candidates_are_listed() {
    let files: &[(&str, &str)] = &[
        ("a.py", "def f():\n    return 1\n"),
        ("b.py", "def f():\n    return 2\n"),
    ];
    let h = planted(files, index(files));
    let message = refused_with(&h, "f", "start", 2);
    assert!(
        message.ends_with("f matches 2 definitions:\n  a.py:f\n  b.py:f\n"),
        "{message}"
    );
}

#[test]
fn no_such_definition() {
    let h = five_places();
    let message = refused_with(&h, "nothing", "start", 2);
    assert!(
        message.ends_with("no definition matches nothing\n"),
        "{message}"
    );
}

#[test]
fn a_module_is_refused() {
    let h = five_places();
    let message = refused(&h, "a.py", "start");
    assert!(message.contains("a.py is a module"), "{message}");
}

#[test]
fn a_new_name_that_is_no_identifier_is_refused() {
    let h = five_places();
    for new in ["2f", "a-b", "a.b", ""] {
        let message = refused(&h, "f", new);
        assert!(
            message.contains(&format!("{new:?} is not an identifier")),
            "{message}"
        );
    }
}

#[test]
fn the_old_name_is_refused_as_the_new() {
    let h = five_places();
    let message = refused(&h, "f", "f");
    assert!(message.contains("a.py:f is already named f"), "{message}");
}

#[test]
fn a_name_the_language_calls_is_refused() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "def f():\n    return 1\n\n\ndef __getattr__(name):\n    return name\n",
    )];
    let h = planted(files, index(files));
    let message = refused(&h, "__getattr__", "lookup");
    assert!(
        message.contains("__getattr__ is a name the language itself calls"),
        "{message}"
    );
    let message = refused(&h, "f", "__call__");
    assert!(
        message.contains("__call__ is a name the language itself calls"),
        "{message}"
    );
}

#[test]
fn a_target_with_a_stub_beside_it_is_refused() {
    let files: &[(&str, &str)] = &[
        ("pkg/a.py", "def f():\n    return 1\n"),
        ("pkg/a.pyi", "def f() -> int: ...\n"),
    ];
    let h = planted(files, index(&files[..1]));
    let message = refused(&h, "f", "start");
    assert!(message.contains("pkg/a.pyi"), "{message}");
    assert!(message.contains("stub beside pkg/a.py"), "{message}");
}

#[test]
fn a_target_the_indexer_did_not_read_is_refused() {
    let sources: &[(&str, &str)] = &[
        ("a.py", "def f():\n    return 1\n"),
        ("b.py", "from a import f\n"),
    ];
    let mut files = sources.to_vec();
    files.push((".fake-fails.pyi", "a.py\n"));
    let h = planted(&files, index(sources).refer(At("b.py", "f", 1), "a.py:f"));
    let picky = h.picky();
    let env = [
        ("LEYLINE_SCIP_PYTHON", picky.into_os_string()),
        ("LEYLINE_NODE", OsString::from("/bin/sh")),
    ];
    let out = run_in_env(
        &h.store(),
        &h.r,
        &["rename", "f", "start", "--dry-run", "--json"],
        1,
        &isolated(env.to_vec()),
    );
    assert!(out.stderr.contains("did not read a.py"), "{}", out.stderr);
    assert!(
        out.stderr.contains(sorcerer_leyline_testkit::PICKY_WHY),
        "{}",
        out.stderr
    );
}

#[test]
fn a_file_that_differs_from_head_is_refused() {
    let h = five_places();
    // Changed, gone, and held at HEAD's reading for a syntax error: each holds an edit.
    h.write("b.py", format!("{B}# more\n"));
    h.remove("c.py");
    h.write("pkg/__init__.py", "from a import f\ndef (:\n");
    // New, and holding no edit: not named.
    h.write("d.py", "x = 1\n");
    let message = refused(&h, "f", "start");
    assert!(message.contains("b.py, pkg/__init__.py"), "{message}");
    assert!(
        message.contains("missing from the working folder: c.py"),
        "{message}"
    );
    assert!(!message.contains("d.py"), "{message}");
    assert!(!message.contains("a.py"), "{message}");
}

#[test]
fn the_name_of_another_definition_in_the_container_is_refused() {
    let h = five_places();
    let message = refused(&h, "f", "g");
    assert!(message.contains("a.py:g"), "{message}");
}

#[test]
fn a_new_name_bound_at_the_top_of_the_module_is_refused() {
    let files: &[(&str, &str)] = &[
        ("pkg/a.py", "from .b import *\n\n\ndef f():\n    return 1\n"),
        ("pkg/b.py", "def g():\n    return 2\n"),
    ];
    let h = planted(files, index(files));
    let message = refused(&h, "f", "g");
    assert!(
        message.contains("g is already bound at the top of pkg/a.py"),
        "{message}"
    );
}

#[test]
fn a_file_that_imports_the_new_name_is_refused() {
    let files: &[(&str, &str)] = &[
        ("a.py", "def f():\n    return 1\n"),
        (
            "b.py",
            "from a import f\nfrom c import g\n\n\ndef h():\n    return f(), g()\n",
        ),
        ("c.py", "def g():\n    return 2\n"),
    ];
    let h = planted(
        files,
        index(files)
            .refer(At("b.py", "f", 1), "a.py:f")
            .refer(At("b.py", "f", 2), "a.py:f")
            .refer(At("b.py", "g", 1), "c.py:g")
            .refer(At("b.py", "g", 2), "c.py:g"),
    );
    let message = refused(&h, "f", "g");
    assert!(
        message.contains("b.py imports something under g"),
        "{message}"
    );
}

/// Every file of the working folder, outside the git directory, by path, with its
/// bytes.
fn folder_files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

#[test]
fn a_dry_run_writes_nothing() {
    let h = five_places();
    // The lineage store, made by another command.
    run(&h, &["defs"], 0);
    let store = std::fs::read(h.store()).unwrap();
    let files = folder_files(h.r.path());
    run(&h, &["rename", "f", "start", "--dry-run"], 0);
    run(&h, &["rename", "f", "start", "--dry-run", "--json"], 0);
    assert_eq!(folder_files(h.r.path()), files);
    assert_eq!(std::fs::read(h.store()).unwrap(), store);
    assert_eq!(h.r.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_dry_run_without_a_store_makes_none() {
    let h = five_places();
    assert!(!h.store().exists());
    run(&h, &["rename", "f", "start", "--dry-run"], 0);
    run(&h, &["rename", "f", "start", "--dry-run", "--json"], 0);
    assert!(!h.store().exists());
}

/// A target that no table holds, in a repository with a file of a language with no
/// indexer, is failed as `users` fails it, and no lineage store is made or written.
#[test]
fn a_target_no_table_holds_writes_no_store() {
    let sources: &[(&str, &str)] = &[("a.py", "def f():\n    return 1\n")];
    let mut files = sources.to_vec();
    files.push(("src/lib.rs", "fn helper() -> u32 {\n    1\n}\n"));
    let h = planted(&files, index(sources));
    let message = refused_with(&h, "nothing", "start", 2);
    assert!(
        message.ends_with("no definition matches nothing\n"),
        "{message}"
    );
    let message = refused_with(&h, "helper", "start", 2);
    assert!(
        message.ends_with(
            "leyline: src/lib.rs:helper is in a language with no indexer; this question needs \
             the dependency half\n"
        ),
        "{message}"
    );
    assert!(!h.store().exists());
    // With a store: unchanged.
    run(&h, &["defs"], 0);
    let store = std::fs::read(h.store()).unwrap();
    refused_with(&h, "nothing", "start", 2);
    refused_with(&h, "helper", "start", 2);
    assert_eq!(std::fs::read(h.store()).unwrap(), store);
}

/// The index puts the target on letters of longer names that hold the old name: the
/// first and the second `f` of `ff`, and the `f` of the keyword `def`. None is an edit.
#[test]
fn a_range_inside_a_longer_name_is_no_edit() {
    let files: &[(&str, &str)] = &[
        (
            "a.py",
            "def f():\n    return 1\n\n\ndef ff():\n    return 2\n",
        ),
        ("b.py", "import a\n\n\ndef h():\n    return a.ff()\n"),
    ];
    let h = planted(
        files,
        index(files)
            .refer_text("b.py", "f", 1, "a.py:f")
            .refer_text("b.py", "f", 2, "a.py:f")
            .refer_text("b.py", "f", 3, "a.py:f"),
    );
    let v = dry_run(&h, "a.py:f", "start");
    assert_eq!(edits(&v), counted(&[("a.py:f", 1)]));
}

/// The answer's `family`, as addresses.
fn family(v: &Value) -> Vec<String> {
    v["family"]
        .as_array()
        .unwrap_or_else(|| panic!("{v}"))
        .iter()
        .map(|a| a.as_str().unwrap().to_string())
        .collect()
}

/// `names` as owned addresses.
fn addresses(names: &[&str]) -> Vec<String> {
    names.iter().map(|a| a.to_string()).collect()
}

const FAMILY_A: &str = "class Base:\n    def run(self):\n        return 1\n\n\n\
                        class Child(Base):\n    def run(self):\n        return 2\n\n\n\
                        class Other(Base):\n    def run(self):\n        return 3\n";
const FAMILY_B: &str = "from a import Base, Child, Other\n\n\n\
                        def use():\n    return Base().run(), Child().run(), Other().run()\n";

/// `Base.run`, overridden by `Child.run` and by `Other.run`, each used once in `b.py`;
/// the index says which method implements which, and each class's base.
fn a_family() -> History {
    let files: &[(&str, &str)] = &[("a.py", FAMILY_A), ("b.py", FAMILY_B)];
    planted(
        files,
        index(files)
            .refer(At("a.py", "Base", 2), "a.py:Base")
            .refer(At("a.py", "Base", 3), "a.py:Base")
            .refer(At("b.py", "Base", 1), "a.py:Base")
            .refer(At("b.py", "Child", 1), "a.py:Child")
            .refer(At("b.py", "Other", 1), "a.py:Other")
            .refer(At("b.py", "Base", 2), "a.py:Base")
            .refer(At("b.py", "Child", 2), "a.py:Child")
            .refer(At("b.py", "Other", 2), "a.py:Other")
            .refer(At("b.py", "run", 1), "a.py:Base.run")
            .refer(At("b.py", "run", 2), "a.py:Child.run")
            .refer(At("b.py", "run", 3), "a.py:Other.run")
            .implements("a.py:Child", "a.py:Base")
            .implements("a.py:Other", "a.py:Base")
            .implements("a.py:Child.run", "a.py:Base.run")
            .implements("a.py:Other.run", "a.py:Base.run"),
    )
}

#[test]
fn a_method_is_renamed_with_what_it_overrides_and_what_overrides_it() {
    let h = a_family();
    let v = dry_run(&h, "Child.run", "go");
    assert_eq!(
        family(&v),
        addresses(&["a.py:Base.run", "a.py:Child.run", "a.py:Other.run"])
    );
    assert_eq!(
        edits(&v),
        counted(&[
            ("a.py:Base.run", 1),
            ("a.py:Child.run", 1),
            ("a.py:Other.run", 1),
            ("b.py:use", 3),
        ])
    );
    // The key directly after `new`.
    let text = run(&h, &["rename", "Child.run", "go", "--dry-run", "--json"], 0).stdout;
    let place = |key: &str| {
        text.find(&format!("\n  \"{key}\":"))
            .unwrap_or_else(|| panic!("{key}: {text}"))
    };
    let order = ["target", "new", "family", "edits"].map(place);
    assert!(order.windows(2).all(|w| w[0] < w[1]), "{text}");
    // The text names each member on a line of its own, before the edits.
    assert_eq!(
        run(&h, &["rename", "Child.run", "go", "--dry-run"], 0).stdout,
        "family:\n\
         \x20 a.py:Base.run\n\
         \x20 a.py:Child.run\n\
         \x20 a.py:Other.run\n\
         a.py:Base.run  1\n\
         a.py:Child.run  1\n\
         a.py:Other.run  1\n\
         b.py:use  3\n\
         files:\n\
         \x20 a.py  3\n\
         \x20 b.py  3\n\
         not settled: 0\n\
         mentions: 0\n\
         files not read: 0\n\
         dry run: a.py:Child.run to go, 6 places in 2 files; nothing written\n"
    );
    // Asked of the method overridden, the family is the same.
    assert_eq!(family(&dry_run(&h, "Base.run", "go")), family(&v));
}

#[test]
fn a_method_no_one_overrides_is_renamed_alone() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "class C:\n    def run(self):\n        return 1\n\n    def stop(self):\n        \
         return 0\n\n\ndef use():\n    return C().run()\n",
    )];
    let h = planted(
        files,
        index(files)
            .refer(At("a.py", "C", 2), "a.py:C")
            .refer(At("a.py", "run", 2), "a.py:C.run"),
    );
    let v = dry_run(&h, "C.run", "go");
    assert_eq!(family(&v), addresses(&["a.py:C.run"]));
    assert_eq!(edits(&v), counted(&[("a.py:C.run", 1), ("a.py:use", 1)]));
}

const ERR: &str = "class Err(Exception):\n    def with_traceback(self, tb):\n        return self\n\n\
                   \x20   def mine(self):\n        return 0\n";

/// `Err`, whose base is the language's own `Exception`; `Err.with_traceback` implements
/// a method of it, `Err.mine` nothing.
fn beside_a_library_base() -> History {
    let files: &[(&str, &str)] = &[("a.py", ERR)];
    planted(
        files,
        index(files)
            .outside(At("a.py", "Exception", 1), "builtins/Exception#")
            .implements_outside("a.py:Err", "builtins/Exception#")
            .implements_outside(
                "a.py:Err.with_traceback",
                "builtins/BaseException#with_traceback().",
            ),
    )
}

#[test]
fn a_family_that_reaches_outside_is_refused() {
    let message = refused(&beside_a_library_base(), "Err.with_traceback", "again");
    assert!(
        message.contains("builtins/BaseException#with_traceback()."),
        "{message}"
    );
    assert!(message.contains("a.py:Err.with_traceback"), "{message}");
}

#[test]
fn a_method_beside_a_library_base_that_it_does_not_implement_is_renamed() {
    let v = dry_run(&beside_a_library_base(), "Err.mine", "yours");
    assert_eq!(family(&v), addresses(&["a.py:Err.mine"]));
    assert_eq!(edits(&v), counted(&[("a.py:Err.mine", 1)]));
}

#[test]
fn a_base_that_is_not_settled_refuses() {
    // The base's name has no occurrence in the index: an installed package's class.
    let files: &[(&str, &str)] = &[(
        "a.py",
        "from lib import Thing\n\n\nclass C(Thing):\n    def run(self):\n        return 1\n",
    )];
    let h = planted(files, index(files));
    let message = refused(&h, "C.run", "go");
    assert!(message.contains("a.py:C"), "{message}");
    assert!(message.contains("Thing"), "{message}");

    // A base that is no name, nor a dotted path, nor a subscript of one.
    let files: &[(&str, &str)] = &[(
        "a.py",
        "def make():\n    return object\n\n\nclass C(make()):\n    def run(self):\n        \
         return 1\n",
    )];
    let h = planted(
        files,
        index(files).refer(At("a.py", "make", 2), "a.py:make"),
    );
    let message = refused(&h, "C.run", "go");
    assert!(message.contains("a.py:C"), "{message}");
    assert!(message.contains("make()"), "{message}");
}

/// A dotted base is its last name, a subscripted one the name of what is subscripted,
/// and a keyword argument is no base.
#[test]
fn the_name_a_base_designates_is_settled() {
    let files: &[(&str, &str)] = &[
        (
            "lib.py",
            "class Base:\n    pass\n\n\nclass Generic:\n    pass\n",
        ),
        (
            "a.py",
            "import lib\n\n\nclass C(lib.Base, lib.Generic[int], metaclass=type):\n    \
             def run(self):\n        return 1\n",
        ),
    ];
    let h = planted(
        files,
        index(files)
            .refer(At("a.py", "lib", 1), "lib.py")
            .refer(At("a.py", "lib", 2), "lib.py")
            .refer(At("a.py", "lib", 3), "lib.py")
            .refer(At("a.py", "Base", 1), "lib.py:Base")
            .refer(At("a.py", "Generic", 1), "lib.py:Generic")
            .implements("a.py:C", "lib.py:Base")
            .implements("a.py:C", "lib.py:Generic"),
    );
    let v = dry_run(&h, "C.run", "go");
    assert_eq!(family(&v), addresses(&["a.py:C.run"]));
}

#[test]
fn a_call_on_an_unknown_value_is_not_an_edit() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "class C:\n    def run(self):\n        return 1\n\n\n\
         def use(thing):\n    return thing.run(), C().run()\n",
    )];
    // The index says nothing at `thing.run`.
    let h = planted(
        files,
        index(files)
            .refer(At("a.py", "C", 2), "a.py:C")
            .refer(At("a.py", "run", 3), "a.py:C.run"),
    );
    let v = dry_run(&h, "C.run", "go");
    assert_eq!(edits(&v), counted(&[("a.py:C.run", 1), ("a.py:use", 1)]));
}

#[test]
fn the_new_name_in_a_members_class_refuses() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "class Base:\n    def run(self):\n        return 1\n\n\n\
         class Child(Base):\n    def run(self):\n        return 2\n\n    \
         def go(self):\n        return 3\n",
    )];
    let h = planted(
        files,
        index(files)
            .refer(At("a.py", "Base", 2), "a.py:Base")
            .implements("a.py:Child", "a.py:Base")
            .implements("a.py:Child.run", "a.py:Base.run"),
    );
    let message = refused(&h, "Base.run", "go");
    assert!(message.contains("a.py:Child.go"), "{message}");
}

#[test]
fn a_real_property_is_renamed_with_its_setter() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "class Base:\n    @property\n    def size(self):\n        return 1\n\n    \
         @size.setter\n    def size(self, value):\n        pass\n\n\n\
         class Sub(Base):\n    @property\n    def size(self):\n        return 2\n\n\n\
         def use(obj):\n    return obj.size\n",
    )];
    // The decorator's name and the use are references to the first definition.
    let h = planted(
        files,
        index(files)
            .refer(At("a.py", "size", 2), "a.py:Base.size")
            .refer(At("a.py", "Base", 2), "a.py:Base")
            .refer(At("a.py", "size", 5), "a.py:Base.size")
            .implements("a.py:Sub", "a.py:Base")
            .implements("a.py:Sub.size", "a.py:Base.size"),
    );
    let v = dry_run(&h, "Sub.size", "extent");
    assert_eq!(family(&v), addresses(&["a.py:Base.size", "a.py:Sub.size"]));
    assert_eq!(
        edits(&v),
        counted(&[("a.py:Base.size", 3), ("a.py:Sub.size", 1), ("a.py:use", 1)])
    );
}

/// `B` names a base from an installed package, which the index does not settle; `C`
/// derives from `B`, which defines no `run`. What `C.run` overrides cannot be said.
#[test]
fn a_base_two_levels_up_that_is_not_settled_refuses() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "from lib import Thing\n\n\nclass B(Thing):\n    pass\n\n\n\
         class C(B):\n    def run(self):\n        return 1\n",
    )];
    let h = planted(
        files,
        index(files)
            .refer(At("a.py", "B", 2), "a.py:B")
            .implements("a.py:C", "a.py:B"),
    );
    let message = refused(&h, "C.run", "go");
    assert!(message.contains("a.py:B names the base Thing"), "{message}");
    assert!(message.contains("a.py:C.run"), "{message}");
}

/// The test's class derives from `pkg.Base`, at whose `Base` the index says nothing; the
/// engine's graph settles it on the class `Base` through the star import.
#[test]
fn a_base_the_engine_settled_is_known() {
    let files: &[(&str, &str)] = &[
        (
            "pkg/_a.py",
            "class Base:\n    def run(self):\n        return 1\n",
        ),
        ("pkg/__init__.py", STAR_INIT),
        (
            "tests/test_a.py",
            "import pkg\n\n\nclass T(pkg.Base):\n    def run(self):\n        return 2\n",
        ),
    ];
    let h = planted(
        files,
        index(files)
            .refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
            .refer(At("tests/test_a.py", "pkg", 2), "pkg/__init__.py")
            .implements("tests/test_a.py:T", "pkg/_a.py:Base")
            .implements("tests/test_a.py:T.run", "pkg/_a.py:Base.run"),
    );
    let v = dry_run(&h, "T.run", "go");
    assert_eq!(
        family(&v),
        addresses(&["pkg/_a.py:Base.run", "tests/test_a.py:T.run"])
    );
}

/// The base's name is settled outside the repository, under another module than the
/// class's relation names: a base settled outside is known.
#[test]
fn a_base_labelled_under_another_package_is_known() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "import typing\n\n\nclass H(typing.MutableMapping):\n    def run(self):\n        \
         return 1\n",
    )];
    let h = planted(
        files,
        index(files)
            .outside(At("a.py", "MutableMapping", 1), "builtins/MutableMapping#")
            .implements_outside("a.py:H", "typing/MutableMapping#"),
    );
    let v = dry_run(&h, "H.run", "go");
    assert_eq!(family(&v), addresses(&["a.py:H.run"]));
}

/// The base's name is settled outside the repository, and the index gives no relation
/// from the class to it: a base settled outside is known.
#[test]
fn a_base_every_class_has_needs_no_relation() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "class Old(object):\n    def run(self):\n        return 1\n",
    )];
    let h = planted(
        files,
        index(files).outside(At("a.py", "object", 1), "builtins/object#"),
    );
    let v = dry_run(&h, "Old.run", "go");
    assert_eq!(family(&v), addresses(&["a.py:Old.run"]));
}

/// The index labels `Base` in `pkg.Base` with another class of the module, as the real
/// indexer does behind a star import; the engine's graph turns that away and settles
/// the name itself on `Base`.
#[test]
fn a_base_the_index_mislabels_is_read_from_the_graph() {
    let files: &[(&str, &str)] = &[
        (
            "pkg/_a.py",
            "class Base:\n    def run(self):\n        return 1\n\n\nclass Basic(Base):\n    \
             pass\n",
        ),
        ("pkg/__init__.py", STAR_INIT),
        (
            "tests/test_a.py",
            "import pkg\n\n\nclass T(pkg.Base):\n    def run(self):\n        return 2\n",
        ),
    ];
    let h = planted(
        files,
        index(files)
            .refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
            .refer(At("pkg/_a.py", "Base", 2), "pkg/_a.py:Base")
            .refer(At("tests/test_a.py", "pkg", 2), "pkg/__init__.py")
            .refer(At("tests/test_a.py", "Base", 1), "pkg/_a.py:Basic")
            .implements("pkg/_a.py:Basic", "pkg/_a.py:Base")
            .implements("tests/test_a.py:T", "pkg/_a.py:Base")
            .implements("tests/test_a.py:T.run", "pkg/_a.py:Base.run"),
    );
    let v = dry_run(&h, "Base.run", "go");
    assert_eq!(
        family(&v),
        addresses(&["pkg/_a.py:Base.run", "tests/test_a.py:T.run"])
    );
}

/// The index gives no relation from either class to its base, as the real index
/// sometimes does not; each base is settled at its name, so it is known.
#[test]
fn a_base_with_no_class_relation_is_known() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "class B:\n    pass\n\n\nclass C(B, Exception):\n    def run(self):\n        \
         return 1\n",
    )];
    let h = planted(
        files,
        index(files)
            .refer(At("a.py", "B", 2), "a.py:B")
            .outside(At("a.py", "Exception", 1), "builtins/Exception#"),
    );
    let v = dry_run(&h, "C.run", "go");
    assert_eq!(family(&v), addresses(&["a.py:C.run"]));
}

#[test]
fn a_base_settled_on_something_that_is_no_class_refuses() {
    let files: &[(&str, &str)] = &[(
        "a.py",
        "def make():\n    return object\n\n\nclass C(make):\n    def run(self):\n        \
         return 1\n",
    )];
    let h = planted(
        files,
        index(files).refer(At("a.py", "make", 2), "a.py:make"),
    );
    let message = refused(&h, "C.run", "go");
    assert!(message.contains("a.py:C names the base make"), "{message}");
    assert!(message.contains("a.py:make"), "{message}");
    assert!(!message.contains("did not settle"), "{message}");
    assert!(!message.contains("not settled"), "{message}");
}

// What was not updated: the three lists (design, decisions 4 and 8).

/// The answer's list at `key`, which every answer has.
fn list<'v>(v: &'v Value, key: &str) -> &'v Vec<Value> {
    v[key]
        .as_array()
        .unwrap_or_else(|| panic!("no list {key}: {v}"))
}

const FETCH_A: &str = "def fetch():\n    return 1\n";
const FETCH_B: &str = "from a import fetch\n\n\ndef use():\n    return fetch()\n";
const OTHER: &str = "def other():\n    return 0\n";

/// `a.py:fetch`, imported and called by `b.py`; `c.py`, which does not name it; and
/// `more`, planted beside them.
fn fetching(more: &[(&str, &str)]) -> History {
    let mut files: Vec<(&str, &str)> = vec![("a.py", FETCH_A), ("b.py", FETCH_B), ("c.py", OTHER)];
    files.extend(more);
    let sources: Vec<(&str, &str)> = files
        .iter()
        .copied()
        .filter(|(path, _)| path.ends_with(".py"))
        .collect();
    planted(
        &files,
        index(&sources)
            .refer(At("b.py", "fetch", 1), "a.py:fetch")
            .refer(At("b.py", "fetch", 2), "a.py:fetch"),
    )
}

#[test]
fn with_nothing_left_out_the_three_lists_are_empty() {
    let v = dry_run(&fetching(&[]), "fetch", "retrieve");
    for key in ["not_settled", "mentions", "files_not_read"] {
        assert_eq!(list(&v, key), &Vec::<Value>::new(), "{key}");
    }
}

#[test]
fn a_place_the_engine_did_not_settle_is_listed() {
    let h = fetching(&[("d.py", "def use(thing):\n    return thing.fetch()\n")]);
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(
        v["not_settled"],
        json!([{
            "path": "d.py",
            "line": 2,
            "definition": "d.py:use",
            "text": "fetch",
            "reason": "unresolved",
        }])
    );
}

#[test]
fn an_occurrence_of_the_target_that_is_no_edit_is_listed() {
    let files: &[(&str, &str)] = &[
        ("a.py", FETCH_A),
        ("c.py", OTHER),
        (
            "b.py",
            "from a import fetch as get\nfrom c import other\n\n\ndef h():\n    return get(), \
             other()\n",
        ),
    ];
    // The index puts the target on the name `b.py` imports from `c`: a name that binds,
    // in no list of `users`.
    let h = planted(
        files,
        index(files)
            .refer_text("b.py", "fetch as get", 1, "a.py:fetch")
            .refer(At("b.py", "get", 2), "a.py:fetch")
            .refer(At("b.py", "other", 1), "a.py:fetch"),
    );
    let v = dry_run(&h, "fetch", "retrieve");
    // The clause and the use under its alias are right as they stand; `other` is not.
    assert_eq!(
        v["not_settled"],
        json!([{
            "path": "b.py",
            "line": 2,
            "definition": "b.py",
            "text": "other",
            "reason": "the index gives the target here, under another text",
        }])
    );
}

/// A place `users` gives as not settled, and that is also an occurrence of the target in
/// the index that is no edit, is listed once, with the reason `users` gives.
#[test]
fn a_place_not_settled_and_in_the_index_is_listed_once() {
    let files: &[(&str, &str)] = &[
        ("a.py", FETCH_A),
        ("b.py", "class C:\n    pass\n\n\ndef h():\n    return C()\n"),
    ];
    let h = planted(files, index(files).refer(At("b.py", "C", 2), "a.py:fetch"));
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(
        v["not_settled"],
        json!([{
            "path": "b.py",
            "line": 6,
            "definition": "b.py:h",
            "text": "C",
            "reason": "turned away",
        }])
    );
}

/// The index puts the target on the letters of `fetcher`: no edit, and listed, with the
/// reason `users` gives a place that is no name.
#[test]
fn a_range_inside_a_longer_name_is_listed() {
    let files: &[(&str, &str)] = &[
        (
            "a.py",
            "def fetch():\n    return 1\n\n\ndef fetcher():\n    return 2\n",
        ),
        ("b.py", "import a\n\n\ndef h():\n    return a.fetcher()\n"),
    ];
    let h = planted(
        files,
        index(files).refer_text("b.py", "fetch", 1, "a.py:fetch"),
    );
    let v = dry_run(&h, "a.py:fetch", "retrieve");
    assert_eq!(edits(&v), counted(&[("a.py:fetch", 1)]));
    assert_eq!(
        v["not_settled"],
        json!([{
            "path": "b.py",
            "line": 5,
            "definition": "b.py:h",
            "text": "fetch",
            "reason": "on no name",
        }])
    );
}

#[test]
fn a_changed_file_that_writes_the_old_name_is_listed() {
    let h = fetching(&[]);
    h.write("c.py", "def other():\n    return fetch()\n");
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(
        v["not_settled"],
        json!([{
            "path": "c.py",
            "line": 2,
            "definition": "c.py:other",
            "text": "fetch",
            "reason": "not committed",
        }])
    );
}

#[test]
fn a_new_file_that_writes_the_new_name_is_listed() {
    let h = fetching(&[]);
    h.write("d.py", "def retrieve():\n    return 2\n");
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(
        v["not_settled"],
        json!([{
            "path": "d.py",
            "line": 1,
            "definition": "d.py:retrieve",
            "text": "retrieve",
            "reason": "not committed",
        }])
    );
}

#[test]
fn a_held_file_that_holds_the_old_name_is_listed_whole() {
    let h = fetching(&[]);
    h.write("c.py", "def other(:\n    return fetch()\n");
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(
        v["not_settled"],
        json!([{
            "path": "c.py",
            "text": "fetch",
            "reason": "not committed, and not parsed for a syntax error",
        }])
    );
}

#[test]
fn a_broken_file_that_holds_the_new_name_is_listed_whole() {
    let h = fetching(&[]);
    h.write("d.py", "def (:\n    retrieve\n");
    // A broken file that holds neither word is not listed.
    h.write("e.py", "def (:\n    other\n");
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(
        v["not_settled"],
        json!([{
            "path": "d.py",
            "text": "retrieve",
            "reason": "not committed, and not parsed for a syntax error",
        }])
    );
}

#[test]
fn a_string_of_the_language_is_a_mention() {
    let h = fetching(&[("d.py", "def name():\n    return \"fetch\"\n")]);
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(v["mentions"], json!([{"path": "d.py", "line": 2}]));
}

#[test]
fn a_comment_of_the_language_is_a_mention() {
    let h = fetching(&[(
        "d.py",
        "# Call fetch first.\n# Not prefetch, nor fetched.\ndef name():\n    return 3\n",
    )]);
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(v["mentions"], json!([{"path": "d.py", "line": 1}]));
}

#[test]
fn a_whole_word_in_another_file_is_a_mention() {
    let h = fetching(&[(
        "docs/guide.md",
        "# Guide\n\nCall `fetch()`, then fetch again.\nfetching is another word.\n",
    )]);
    let v = dry_run(&h, "fetch", "retrieve");
    // Two hits on one line are one item.
    assert_eq!(v["mentions"], json!([{"path": "docs/guide.md", "line": 3}]));
}

#[test]
fn an_export_entry_that_is_an_edit_is_not_a_mention() {
    let v = dry_run(&exported(), "pkg/a.py:f", "start");
    // The entries of `pkg` are edits; that of `other.py` names its own `f`.
    assert_eq!(v["mentions"], json!([{"path": "other.py", "line": 1}]));
}

#[test]
fn a_binary_file_over_the_limit_is_not_listed() {
    let mut big = String::from("\u{0}fetch\n");
    big.push_str(&"#".repeat(1_048_577 - big.len()));
    let h = fetching(&[("logo.png", &big)]);
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(list(&v, "mentions"), &Vec::<Value>::new());
    assert_eq!(list(&v, "files_not_read"), &Vec::<Value>::new());
}

/// The bytes of `d.py`: a comment with bytes that are not UTF-8, a comment that names
/// the old name, and a constant whose name starts six bytes after the comment's word,
/// where a search over the text with each bad byte replaced would put that word.
const NOT_UTF8: &[u8] = b"# \xff\xff\xff\n# fetch\nabcde = 1\n";

#[test]
fn a_mention_after_bytes_that_are_not_utf8_is_listed() {
    let sources: &[(&str, &str)] = &[("a.py", FETCH_A), ("b.py", FETCH_B)];
    let files: &[(&str, &[u8])] = &[
        ("a.py", FETCH_A.as_bytes()),
        ("b.py", FETCH_B.as_bytes()),
        ("d.py", NOT_UTF8),
    ];
    let h = planted(
        files,
        index(sources)
            .refer(At("b.py", "fetch", 1), "a.py:fetch")
            .refer(At("b.py", "fetch", 2), "a.py:fetch"),
    );
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(v["mentions"], json!([{"path": "d.py", "line": 2}]));
}

/// The index labels `Base` in `pkg.Base` with `Basic`, another class of the module, as
/// the real indexer does behind a star import; the engine's graph turns the label away
/// and settles the name on `Base`. Renaming `Basic`, that name is no edit and in no list.
#[test]
fn an_occurrence_the_engine_settled_on_another_definition_is_not_listed() {
    let files: &[(&str, &str)] = &[
        (
            "pkg/_a.py",
            "class Base:\n    pass\n\n\nclass Basic:\n    pass\n",
        ),
        ("pkg/__init__.py", STAR_INIT),
        (
            "tests/test_a.py",
            "import pkg\n\n\ndef test_b():\n    return pkg.Base()\n",
        ),
    ];
    let h = planted(
        files,
        index(files)
            .refer_text("pkg/__init__.py", "._a", 1, "pkg/_a.py")
            .refer(At("tests/test_a.py", "pkg", 2), "pkg/__init__.py")
            .refer(At("tests/test_a.py", "Base", 1), "pkg/_a.py:Basic"),
    );
    let v = dry_run(&h, "Basic", "Plain");
    assert_eq!(edits(&v), counted(&[("pkg/_a.py:Basic", 1)]));
    assert_eq!(list(&v, "not_settled"), &Vec::<Value>::new());
}

#[test]
fn a_binary_file_is_not_searched() {
    let h = fetching(&[("data.bin", "\u{0}fetch\n")]);
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(list(&v, "mentions"), &Vec::<Value>::new());
    assert_eq!(list(&v, "files_not_read"), &Vec::<Value>::new());
}

/// One byte over the limit on what the engine reads of a file.
fn over_the_limit(word: &str) -> String {
    let mut text = format!("{word}\n");
    text.push_str(&"#".repeat(1_048_577 - text.len()));
    text
}

#[test]
fn a_file_over_the_size_limit_is_not_searched() {
    let big = over_the_limit("fetch");
    let h = fetching(&[("big.txt", &big)]);
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(list(&v, "mentions"), &Vec::<Value>::new());
    assert_eq!(
        v["files_not_read"],
        json!([{"path": "big.txt", "reason": "over the size limit of 1048576 bytes"}])
    );
}

#[test]
fn a_file_of_the_language_the_engine_did_not_read_is_listed() {
    let big = over_the_limit("# fetch");
    let h = fetching(&[("big.py", &big)]);
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(
        v["files_not_read"],
        json!([{"path": "big.py", "reason": "over the size limit of 1048576 bytes"}])
    );
}

#[test]
fn a_file_the_indexer_did_not_analyse_is_listed() {
    let sources: &[(&str, &str)] = &[("a.py", FETCH_A), ("b.py", FETCH_B), ("c.py", OTHER)];
    let mut files = sources.to_vec();
    files.push((".fake-fails.pyi", "c.py\n"));
    let h = planted(
        &files,
        index(sources)
            .refer(At("b.py", "fetch", 1), "a.py:fetch")
            .refer(At("b.py", "fetch", 2), "a.py:fetch"),
    );
    let env = [
        ("LEYLINE_SCIP_PYTHON", h.picky().into_os_string()),
        ("LEYLINE_NODE", OsString::from("/bin/sh")),
    ];
    let out = run_in_env(
        &h.store(),
        &h.r,
        &["rename", "fetch", "retrieve", "--dry-run", "--json"],
        0,
        &isolated(env.to_vec()),
    );
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    assert_eq!(
        v["files_not_read"],
        json!([{
            "path": "c.py",
            "reason": format!(
                "the indexer did not analyse it: {}",
                sorcerer_leyline_testkit::PICKY_WHY
            ),
        }])
    );
}

#[test]
fn a_stub_with_an_occurrence_of_the_target_is_listed() {
    let files: &[(&str, &str)] = &[
        ("a.py", FETCH_A),
        ("b.py", FETCH_B),
        ("lib/b.pyi", "from a import fetch\n"),
    ];
    let h = planted(
        files,
        index(files)
            .refer(At("b.py", "fetch", 1), "a.py:fetch")
            .refer(At("b.py", "fetch", 2), "a.py:fetch")
            .refer(At("lib/b.pyi", "fetch", 1), "a.py:fetch"),
    );
    let v = dry_run(&h, "fetch", "retrieve");
    assert_eq!(
        v["files_not_read"],
        json!([{
            "path": "lib/b.pyi",
            "reason": "an occurrence of the target, in a file that is not read",
        }])
    );
    // A stub is a file of the tree that is no file of the language: a mention there too.
    assert_eq!(v["mentions"], json!([{"path": "lib/b.pyi", "line": 1}]));
}

#[test]
fn the_lists_are_sorted() {
    let h = fetching(&[
        ("z.md", "fetch\n\nfetch\n"),
        (
            "d.py",
            "def use(thing):\n    return thing.fetch(), \"fetch\"\n",
        ),
        (
            "e.py",
            "# fetch\ndef use(thing):\n    return thing.fetch()\n",
        ),
        ("docs/a.txt", "x\nfetch\n"),
    ]);
    h.write("c.py", "def retrieve():\n    return fetch()\n");
    h.write("aa.py", "def (:\n    fetch\n");
    let v = dry_run(&h, "fetch", "retrieve");
    let at = |item: &Value| {
        (
            item["path"].as_str().unwrap().to_string(),
            item["line"].as_u64(),
            item["text"].as_str().map(str::to_string),
        )
    };
    for key in ["not_settled", "mentions", "files_not_read"] {
        let items: Vec<_> = list(&v, key).iter().map(at).collect();
        let mut sorted = items.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(items, sorted, "{key}: {v}");
    }
    assert_eq!(
        list(&v, "not_settled").iter().map(at).collect::<Vec<_>>(),
        vec![
            ("aa.py".to_string(), None, Some("fetch".to_string())),
            ("c.py".to_string(), Some(1), Some("retrieve".to_string())),
            ("c.py".to_string(), Some(2), Some("fetch".to_string())),
            ("d.py".to_string(), Some(2), Some("fetch".to_string())),
            ("e.py".to_string(), Some(3), Some("fetch".to_string())),
        ]
    );
    assert_eq!(
        v["mentions"],
        json!([
            {"path": "d.py", "line": 2},
            {"path": "docs/a.txt", "line": 2},
            {"path": "e.py", "line": 1},
            {"path": "z.md", "line": 1},
            {"path": "z.md", "line": 3},
        ])
    );
    // The text heads each list with its count and gives it whole.
    let text = run(&h, &["rename", "fetch", "retrieve", "--dry-run"], 0).stdout;
    assert!(
        text.contains(
            "not settled: 5\n\
             \x20 aa.py  fetch  not committed, and not parsed for a syntax error\n\
             \x20 c.py:1  retrieve  c.py:retrieve  not committed\n\
             \x20 c.py:2  fetch  c.py:retrieve  not committed\n\
             \x20 d.py:2  fetch  d.py:use  unresolved\n\
             \x20 e.py:3  fetch  e.py:use  unresolved\n\
             mentions: 5\n\
             \x20 d.py:2\n\
             \x20 docs/a.txt:2\n\
             \x20 e.py:1\n\
             \x20 z.md:1\n\
             \x20 z.md:3\n\
             files not read: 0\n\
             dry run: a.py:fetch to retrieve, 3 places in 2 files; nothing written\n"
        ),
        "{text}"
    );
}
