//! Changed through a dependency (design 8.7): two commits of a `TestRepo`, each with its
//! index named by `.fake-index.pyi`, the dependency half of each from `deps_at` with the
//! fake indexer, and the semantic diff between them.

mod common;

use std::path::Path;
use std::time::Duration;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{
    Affected, Ask, Cause, DepsConfig, Found, Through, TreeDeps, Unavailable, deps_at, find_in,
    through_dependency,
};
use sorcerer_leyline_history::{CommitId, Options, Repo, SemanticDiff, semantic_diff};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_lang::adapters::testing::ready;
use sorcerer_leyline_lang::{Budget, Renames, parse_file};
use sorcerer_leyline_store::{SqliteDepsStore, SqliteStore};
use sorcerer_leyline_testkit::{TestRepo, fake_indexer, helper_program};

use common::python;

/// A reference of the index: the leaf `text` numbered `n` in the file `path` refers to
/// the definition or module at the address.
type Ref<'a> = (&'a str, &'a str, usize, &'a str);

/// The files of one commit and the references of its index.
struct Tree<'a> {
    files: &'a [(&'a str, &'a str)],
    refs: &'a [Ref<'a>],
}

fn index(tree: &Tree) -> Vec<u8> {
    tree.refs
        .iter()
        .fold(
            FakeIndex::new(python(), tree.files),
            |index, &(path, text, n, to)| index.refer(At(path, text, n), to),
        )
        .scip()
}

/// What `through_dependency` says from `a` to `b`, the diff it read, and the dependency
/// half of each end.
struct Run {
    through: Through,
    diff: SemanticDiff,
    deps_a: TreeDeps,
    deps_b: TreeDeps,
}

impl Run {
    /// `from` is a definition at `a`, `to` one at `b`, and the two are compared: the
    /// diff pairs them, or they are one definition of a file that did not change. A
    /// test whose point is that nothing is listed asserts this first, so that a broken
    /// fixture cannot pass it.
    fn assert_compared(&self, from: &str, to: &str) {
        assert!(self.deps_a.graph.id(from).is_some(), "no {from} at a");
        assert!(self.deps_b.graph.id(to).is_some(), "no {to} at b");
        let paired = self
            .diff
            .pairs
            .iter()
            .any(|p| p.from == from && p.to == to && !p.changed);
        let path = |address: &str| address.split(':').next().unwrap().to_string();
        let blob = |deps: &TreeDeps| {
            deps.files
                .iter()
                .find(|(p, _)| *p == path(to))
                .map(|(_, b)| b.clone())
        };
        let unchanged =
            from == to && blob(&self.deps_a).is_some_and(|b| Some(b) == blob(&self.deps_b));
        assert!(
            paired || unchanged,
            "{from} and {to} are not compared: {:?}",
            self.diff.pairs
        );
    }
}

/// Which ends are asked with the diff's renames.
#[derive(Clone, Copy)]
enum Renamed {
    Both,
    /// Only the first: to show why both are.
    FirstOnly,
    /// Neither: to show that the renames are what keeps a result empty.
    Neither,
}

/// Commits `a`, then `b` (every file of `a` that `b` does not have removed), and runs
/// the diff and the dependency half of each end, both asked with the diff's renames.
fn run(a: &Tree, b: &Tree) -> Run {
    run_with(a, Some(b), Renamed::Both)
}

/// No definition of a file of `tree` is partial: each parses cleanly.
fn assert_not_partial(tree: &Tree) {
    for (path, text) in tree.files {
        let parsed = parse_file(ready("python"), text.as_bytes(), Budget::unlimited()).unwrap();
        for def in &parsed.defs().defs {
            assert!(!def.partial, "{path}: {} is partial in:\n{text}", def.name);
        }
    }
}

/// As [`run`], with the ends `renamed` says asked with the renames; without `b`, both
/// ends are the commit of `a`.
fn run_with(a: &Tree, b: Option<&Tree>, renamed: Renamed) -> Run {
    assert_not_partial(a);
    if let Some(b) = b {
        assert_not_partial(b);
    }
    let tools = tempfile::tempdir().unwrap();
    let mut indexes = vec![("a", index(a))];
    if let Some(b) = b {
        indexes.push(("b", index(b)));
    }
    let program = fake_indexer(tools.path(), &indexes);
    let node = helper_program(tools.path());
    let r = TestRepo::new();
    for (path, text) in a.files {
        r.write(path, text);
    }
    r.write(".fake-index.pyi", "a\n");
    let c1 = r.commit("a");
    let c2 = match b {
        None => c1.clone(),
        Some(b) => {
            for (path, _) in a.files {
                if !b.files.iter().any(|(p, _)| p == path) {
                    r.remove(path);
                }
            }
            for (path, text) in b.files {
                r.write(path, text);
            }
            r.write(".fake-index.pyi", "b\n");
            r.commit("b")
        }
    };
    let repo = Repo::discover(r.path()).unwrap();
    let (c1, c2) = (repo.resolve(&c1).unwrap(), repo.resolve(&c2).unwrap());
    let store_dir = tempfile::tempdir().unwrap();
    let mut store = open_store(store_dir.path());
    let diff = semantic_diff(&repo, &mut store, grammars(), &c1, &c2, &Options::default()).unwrap();
    let (at_a, at_b) = match renamed {
        Renamed::Both => (Some(&diff.renames), Some(&diff.renames)),
        Renamed::FirstOnly => (Some(&diff.renames), None),
        Renamed::Neither => (None, None),
    };
    let deps_a = deps(&repo, store_dir.path(), &program, &node, &c1, at_a);
    let deps_b = deps(&repo, store_dir.path(), &program, &node, &c2, at_b);
    // `through_dependency` takes ends asked alike: to show what asking only the first
    // with the renames would give, the second's plain hashes stand in for its renamed.
    let mut asked_b = deps_b.clone();
    if let Renamed::FirstOnly = renamed {
        asked_b.meanings_renamed = Some(asked_b.meanings.clone());
    }
    Run {
        through: through_dependency(&deps_a, &asked_b, &diff),
        diff,
        deps_a,
        deps_b,
    }
}

fn open_store(dir: &Path) -> SqliteStore {
    let langs: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    SqliteStore::open(&dir.join("store.db"), &langs).unwrap()
}

/// The dependency half of `commit`, the indexer `program` asked to run with the helper
/// `node`.
fn deps(
    repo: &Repo,
    dir: &Path,
    program: &Path,
    node: &Path,
    commit: &CommitId,
    renames: Option<&Renames>,
) -> TreeDeps {
    let (program, node) = (program.as_os_str().to_owned(), node.as_os_str().to_owned());
    let env = move |name: &str| match name {
        "LEYLINE_SCIP_PYTHON" => Some(program.clone()),
        "LEYLINE_NODE" => Some(node.clone()),
        _ => None,
    };
    let find =
        |config: &DepsConfig| -> Result<Found, Unavailable> { find_in(config, None, &env, None) };
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    let mut store =
        SqliteDepsStore::open(&SqliteDepsStore::path_beside(&dir.join("store.db"))).unwrap();
    deps_at(
        repo,
        &mut store,
        dir,
        grammars(),
        commit,
        python(),
        &Options::default(),
        &ask,
    )
    .unwrap()
    .unwrap()
}

/// An affected definition whose address did not change, paired with certainty, whose
/// names resolve alike at the two ends, reached through the definition at `through`.
fn at(address: &str, direct: bool, through: Option<&str>) -> Affected {
    Affected {
        address: address.to_string(),
        from: None,
        direct,
        guess: None,
        resolves_differently: false,
        through: through.map(str::to_string),
    }
}

/// [`at`], unattributed, a name of which resolves differently at the two ends.
fn differently(address: &str) -> Affected {
    Affected {
        resolves_differently: true,
        ..at(address, false, None)
    }
}

fn cause(cause: &str, definitions: Vec<Affected>) -> Cause {
    Cause {
        cause: cause.to_string(),
        affected: definitions.len() as u32,
        direct: definitions.iter().filter(|d| d.direct).count() as u32,
        definitions,
    }
}

/// Nothing changed through a dependency.
fn nothing() -> Through {
    Through {
        total: 0,
        causes: Vec::new(),
        unattributed: Vec::new(),
    }
}

const F: &str = "def f():\n    return 1\n";
const F_EDITED: &str = "def f():\n    return 2\n";
const G: &str = "from a import f\n\n\ndef g():\n    return f()\n";
/// `g`'s call of `f`.
const G_CALLS_F: Ref = ("b.py", "f", 2, "a.py:f");

#[test]
fn a_caller_in_an_unchanged_file_is_listed_with_its_cause() {
    let refs = [G_CALLS_F];
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", G)],
            refs: &refs,
        },
        &Tree {
            files: &[("a.py", F_EDITED), ("b.py", G)],
            refs: &refs,
        },
    );
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: vec![cause("a.py:f", vec![at("b.py:g", true, Some("a.py:f"))])],
            unattributed: Vec::new(),
        }
    );
}

const H: &str = "from b import g\n\n\ndef h():\n    return g()\n";
const H_CALLS_G: Ref = ("c.py", "g", 2, "b.py:g");

#[test]
fn a_cause_two_steps_away() {
    let refs = [G_CALLS_F, H_CALLS_G];
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", G), ("c.py", H)],
            refs: &refs,
        },
        &Tree {
            files: &[("a.py", F_EDITED), ("b.py", G), ("c.py", H)],
            refs: &refs,
        },
    );
    assert_eq!(
        r.through,
        Through {
            total: 2,
            causes: vec![cause(
                "a.py:f",
                vec![
                    at("b.py:g", true, Some("a.py:f")),
                    at("c.py:h", false, Some("b.py:g"))
                ]
            )],
            unattributed: Vec::new(),
        }
    );
}

#[test]
fn two_causes_count_under_each_and_once_in_total() {
    let a = "def f1():\n    return 1\n\n\ndef f2():\n    return 2\n";
    let a_edited = "def f1():\n    return 10\n\n\ndef f2():\n    return 20\n";
    let b = "from a import f1, f2\n\n\ndef g():\n    return f1() + f2()\n\n\n\
             def h():\n    return f1()\n";
    let refs = [
        ("b.py", "f1", 2, "a.py:f1"),
        ("b.py", "f2", 2, "a.py:f2"),
        ("b.py", "f1", 3, "a.py:f1"),
    ];
    let r = run(
        &Tree {
            files: &[("a.py", a), ("b.py", b)],
            refs: &refs,
        },
        &Tree {
            files: &[("a.py", a_edited), ("b.py", b)],
            refs: &refs,
        },
    );
    assert_eq!(
        r.through,
        Through {
            total: 2,
            causes: vec![
                cause(
                    "a.py:f1",
                    vec![
                        at("b.py:g", true, Some("a.py:f1")),
                        at("b.py:h", true, Some("a.py:f1"))
                    ]
                ),
                cause("a.py:f2", vec![at("b.py:g", true, Some("a.py:f2"))]),
            ],
            unattributed: Vec::new(),
        }
    );
}

const KEEP: &str = "def keep():\n    return 0\n";

#[test]
fn a_new_definition_is_a_cause() {
    let new_f = "def f(items, scale):\n    out = []\n    for item in items:\n        \
                 out.append(item * scale)\n    return sorted(out)\n";
    let a_file = format!("{F}\n\n{KEEP}");
    let r = run(
        &Tree {
            files: &[("a.py", &a_file), ("b.py", G)],
            refs: &[G_CALLS_F],
        },
        &Tree {
            files: &[("a.py", KEEP), ("b.py", G), ("c.py", new_f)],
            refs: &[("b.py", "f", 2, "c.py:f")],
        },
    );
    assert!(r.diff.added.contains(&"c.py:f".to_string()), "{:?}", r.diff);
    assert!(
        r.diff.removed.contains(&"a.py:f".to_string()),
        "{:?}",
        r.diff
    );
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: vec![cause("c.py:f", vec![at("b.py:g", true, Some("c.py:f"))])],
            unattributed: Vec::new(),
        }
    );
}

#[test]
fn a_removed_dependency_is_unattributed() {
    let a_file = format!("{F}\n\n{KEEP}");
    let r = run(
        &Tree {
            files: &[("a.py", &a_file), ("b.py", G)],
            refs: &[G_CALLS_F],
        },
        // The call resolves to nothing now.
        &Tree {
            files: &[("a.py", KEEP), ("b.py", G)],
            refs: &[],
        },
    );
    // Nothing else changed, but the index has nothing at the call any more: what was a
    // reference is unresolved, so the engine says a name resolves differently.
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: Vec::new(),
            unattributed: vec![differently("b.py:g")],
        }
    );
}

/// `F` with `f` renamed `f2`, and `G` with its import and call following.
fn renamed_f() -> (String, String) {
    (
        F.replace("def f(", "def f2("),
        G.replace("import f\n", "import f2\n")
            .replace("f()", "f2()"),
    )
}

#[test]
fn a_rename_lists_nothing() {
    let (f2, g2) = renamed_f();
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", G)],
            refs: &[G_CALLS_F],
        },
        &Tree {
            files: &[("a.py", &f2), ("b.py", &g2)],
            refs: &[("b.py", "f2", 2, "a.py:f2")],
        },
    );
    r.assert_compared("a.py:f", "a.py:f2");
    r.assert_compared("b.py:g", "b.py:g");
    assert!(
        r.diff
            .moved
            .iter()
            .any(|m| m.from == "a.py:f" && m.to == "a.py:f2"),
        "{:?}",
        r.diff
    );
    assert_eq!(r.through, nothing());
}

/// `k`'s call is resolved at neither end, so it is written as its text: `f` at the
/// first, `f2` at the second.
#[test]
fn a_rename_lists_nothing_with_a_reference_left_unresolved() {
    let k = "\n\ndef k():\n    return f() + 1\n";
    let b = format!("{G}{k}");
    let (f2, g2) = renamed_f();
    let b2 = format!("{g2}{}", k.replace("f()", "f2()"));
    let ends = |renamed: Renamed| {
        run_with(
            &Tree {
                files: &[("a.py", F), ("b.py", &b)],
                refs: &[G_CALLS_F],
            },
            Some(&Tree {
                files: &[("a.py", &f2), ("b.py", &b2)],
                refs: &[("b.py", "f2", 2, "a.py:f2")],
            }),
            renamed,
        )
    };
    let r = ends(Renamed::Both);
    assert_eq!(
        r.diff.renames.names.get("f").map(String::as_str),
        Some("f2")
    );
    r.assert_compared("b.py:g", "b.py:g");
    r.assert_compared("b.py:k", "b.py:k");
    assert_eq!(r.through, nothing());
    // Without the renames, `k`'s two texts differ: the renames are what keep it out.
    assert_eq!(
        ends(Renamed::Neither).through,
        Through {
            total: 1,
            causes: Vec::new(),
            unattributed: vec![at("b.py:k", false, None)],
        }
    );
}

/// A file that did not change holds unresolved names spelled like the old and the new
/// name of a renamed definition: its text is the same at both ends, and so must be what
/// is written for it.
#[test]
fn an_unchanged_file_with_a_name_spelled_like_a_renamed_one_lists_nothing() {
    let other = "def h(x):\n    return x.f() + x.f2()\n";
    let (f2, g2) = renamed_f();
    let ends = |renamed: Renamed| {
        run_with(
            &Tree {
                files: &[("a.py", F), ("b.py", G), ("c.py", other)],
                refs: &[G_CALLS_F],
            },
            Some(&Tree {
                files: &[("a.py", &f2), ("b.py", &g2), ("c.py", other)],
                refs: &[("b.py", "f2", 2, "a.py:f2")],
            }),
            renamed,
        )
    };
    let r = ends(Renamed::Both);
    assert_eq!(
        r.diff.renames.names.get("f").map(String::as_str),
        Some("f2")
    );
    r.assert_compared("c.py:h", "c.py:h");
    assert_eq!(r.through, nothing());
    // Hashing only the first end under the renames writes `f` for `f2` there and `f2`
    // here.
    assert_eq!(
        ends(Renamed::FirstOnly).through,
        Through {
            total: 1,
            causes: Vec::new(),
            unattributed: vec![at("c.py:h", false, None)],
        }
    );
}

/// The reviewer's chain: `a.py:f` became `f2` and `c.py:f2` became `f3`, and `b.py:k`'s
/// unresolved `x.f()` was updated to `x.f2()`. The map is `{f: f2, f2: f3}`: applied
/// once, it wrote `f2` at the first end and `f3` at the second.
#[test]
fn a_chain_of_renames_lists_nothing() {
    let k = "def k(x):\n    return x.f()\n";
    let k2 = k.replace("x.f()", "x.f2()");
    let c = "def f2():\n    return 20\n";
    let c3 = c.replace("def f2(", "def f3(");
    let f2 = F.replace("def f(", "def f2(");
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", k), ("c.py", c)],
            refs: &[],
        },
        &Tree {
            files: &[("a.py", &f2), ("b.py", &k2), ("c.py", &c3)],
            refs: &[],
        },
    );
    assert_eq!(
        r.diff.renames.names,
        [
            ("f".to_string(), "f2".to_string()),
            ("f2".to_string(), "f3".to_string())
        ]
        .into()
    );
    assert!(
        r.diff
            .references_updated
            .iter()
            .any(|u| u.address == "b.py:k"),
        "{:?}",
        r.diff
    );
    r.assert_compared("b.py:k", "b.py:k");
    assert_eq!(r.through, nothing());
}

/// A swap: `a.py:f` became `h` and `c.py:h` became `f`, and `b.py:k`'s unresolved
/// `x.f()` was updated to `x.h()`.
#[test]
fn a_swap_of_renames_lists_nothing() {
    let k = "def k(x):\n    return x.f()\n";
    let k2 = k.replace("x.f()", "x.h()");
    let c = "def h():\n    return 20\n";
    let c2 = c.replace("def h(", "def f(");
    let h = F.replace("def f(", "def h(");
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", k), ("c.py", c)],
            refs: &[],
        },
        &Tree {
            files: &[("a.py", &h), ("b.py", &k2), ("c.py", &c2)],
            refs: &[],
        },
    );
    assert_eq!(
        r.diff.renames.names,
        [
            ("f".to_string(), "h".to_string()),
            ("h".to_string(), "f".to_string())
        ]
        .into()
    );
    r.assert_compared("b.py:k", "b.py:k");
    assert_eq!(r.through, nothing());
}

/// A name that is only a value of the rename map, `f2` while `f` became `f2`, unchanged
/// at both ends in a file that did not change.
#[test]
fn a_name_that_is_only_renamed_to_lists_nothing() {
    let other = "def h(x):\n    return x.f2()\n";
    let (f2, g2) = renamed_f();
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", G), ("c.py", other)],
            refs: &[G_CALLS_F],
        },
        &Tree {
            files: &[("a.py", &f2), ("b.py", &g2), ("c.py", other)],
            refs: &[("b.py", "f2", 2, "a.py:f2")],
        },
    );
    assert_eq!(
        r.diff.renames.names.get("f").map(String::as_str),
        Some("f2")
    );
    r.assert_compared("c.py:h", "c.py:h");
    assert_eq!(r.through, nothing());
}

#[test]
fn a_moved_module_lists_nothing() {
    let g_new = G.replace("from a import", "from c import");
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", G)],
            refs: &[G_CALLS_F],
        },
        &Tree {
            files: &[("c.py", F), ("b.py", &g_new)],
            refs: &[("b.py", "f", 2, "c.py:f")],
        },
    );
    r.assert_compared("a.py:f", "c.py:f");
    r.assert_compared("b.py:g", "b.py:g");
    assert_eq!(r.through, nothing());
}

#[test]
fn a_changed_definition_is_not_listed_as_affected() {
    let g_edited = G.replace("return f()", "return f() + 1");
    let refs_a = [G_CALLS_F, H_CALLS_G];
    let refs_b = [G_CALLS_F, H_CALLS_G];
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", G), ("c.py", H)],
            refs: &refs_a,
        },
        &Tree {
            files: &[("a.py", F_EDITED), ("b.py", &g_edited), ("c.py", H)],
            refs: &refs_b,
        },
    );
    let changed: Vec<&str> = r.diff.changed.iter().map(|c| c.address.as_str()).collect();
    assert_eq!(changed, ["a.py:f", "b.py:g"]);
    // `g` changed itself: it is a cause, never affected.
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: vec![cause("b.py:g", vec![at("c.py:h", true, Some("b.py:g"))])],
            unattributed: Vec::new(),
        }
    );
}

#[test]
fn a_moved_definition_can_also_be_affected() {
    let b = format!("{G}\n\n{KEEP}");
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", &b)],
            refs: &[G_CALLS_F],
        },
        &Tree {
            files: &[("a.py", F_EDITED), ("b.py", KEEP), ("d.py", G)],
            refs: &[("d.py", "f", 2, "a.py:f")],
        },
    );
    assert!(
        r.diff
            .moved
            .iter()
            .any(|m| m.from == "b.py:g" && m.to == "d.py:g"),
        "{:?}",
        r.diff
    );
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: vec![cause(
                "a.py:f",
                vec![Affected {
                    from: Some("b.py:g".to_string()),
                    ..at("d.py:g", true, Some("a.py:f"))
                }]
            )],
            unattributed: Vec::new(),
        }
    );
}

const ALPHA: &str = "\
class Alpha:
    def one(self, x):
        total = x * 2 + 1
        if total > 10:
            return total + helper(x)
        return total

    def two(self, y):
        value = y - 3
        while value > 0:
            value = value // 2
        return value

    def three(self, z):
        items = [z, z + 1, z + 2]
        for item in items:
            record(item)
        return len(items)

    def flag(self):
        return check()
";

const CHECK: &str = "def check():\n    return True\n";

/// A class renamed, moved to another file and edited in one method is linked by its
/// members, as a guess, and so is every member that link carries: `flag`, unchanged,
/// calls a function that changed.
#[test]
fn a_guessed_pair_carries_its_score() {
    let beta = ALPHA
        .replace("Alpha", "Beta")
        .replace("x * 2 + 1", "x * 5 - 7")
        .replace("total + helper(x)", "total - other(x, x)");
    let r = run(
        &Tree {
            files: &[("pkg/a.py", ALPHA), ("pkg/util.py", CHECK)],
            refs: &[("pkg/a.py", "check", 1, "pkg/util.py:check")],
        },
        &Tree {
            files: &[
                ("lib/b.py", &beta),
                ("pkg/util.py", &CHECK.replace("True", "False")),
            ],
            refs: &[("lib/b.py", "check", 1, "pkg/util.py:check")],
        },
    );
    let pair = r
        .diff
        .pairs
        .iter()
        .find(|p| p.to == "lib/b.py:Beta.flag")
        .unwrap_or_else(|| panic!("{:?}", r.diff.pairs));
    assert!(!pair.changed);
    let guess = pair.guess;
    assert!(guess.is_some_and(|g| g > 0.0 && g < 1.0), "{pair:?}");
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: vec![cause(
                "pkg/util.py:check",
                vec![Affected {
                    address: "lib/b.py:Beta.flag".to_string(),
                    from: Some("pkg/a.py:Alpha.flag".to_string()),
                    direct: true,
                    guess,
                    resolves_differently: false,
                    through: Some("pkg/util.py:check".to_string()),
                }]
            )],
            unattributed: Vec::new(),
        }
    );
}

#[test]
fn the_same_tree_lists_nothing() {
    let r = run_with(
        &Tree {
            files: &[("a.py", F), ("b.py", G)],
            refs: &[G_CALLS_F],
        },
        None,
        Renamed::Both,
    );
    r.assert_compared("a.py:f", "a.py:f");
    r.assert_compared("b.py:g", "b.py:g");
    assert_eq!(r.through, nothing());
}

const SHAPES: &str = "\
class Base:
    size = 1


class Shape(Base):
    def area(self):
        return 0
";
const USER: &str = "from a import Shape\n\n\ndef make():\n    return Shape()\n";

/// `make`'s mention of `Shape`, and `Shape`'s of its base.
const SHAPE_REFS: [Ref; 2] = [
    ("b.py", "Shape", 2, "a.py:Shape"),
    ("a.py", "Base", 2, "a.py:Base"),
];

const GAINED: &str = "\n    def perimeter(self):\n        return 4\n";

#[test]
fn a_class_that_gains_a_method_lists_nothing() {
    let gained = format!("{SHAPES}{GAINED}");
    let refs = SHAPE_REFS;
    let r = run(
        &Tree {
            files: &[("a.py", SHAPES), ("b.py", USER)],
            refs: &refs,
        },
        &Tree {
            files: &[("a.py", &gained), ("b.py", USER)],
            refs: &refs,
        },
    );
    assert_eq!(r.diff.added, ["a.py:Shape.perimeter"]);
    r.assert_compared("a.py:Shape", "a.py:Shape");
    r.assert_compared("a.py:Base", "a.py:Base");
    r.assert_compared("b.py:make", "b.py:make");
    assert_eq!(r.through, nothing());
}

#[test]
fn a_class_that_gains_a_method_and_whose_base_was_edited_is_listed_under_the_base() {
    let edited = format!("{SHAPES}{GAINED}").replace("size = 1", "size = 2");
    let refs = SHAPE_REFS;
    let r = run(
        &Tree {
            files: &[("a.py", SHAPES), ("b.py", USER)],
            refs: &refs,
        },
        &Tree {
            files: &[("a.py", &edited), ("b.py", USER)],
            refs: &refs,
        },
    );
    let changed: Vec<&str> = r.diff.changed.iter().map(|c| c.address.as_str()).collect();
    assert_eq!(changed, ["a.py:Base"]);
    assert_eq!(
        r.through,
        Through {
            total: 2,
            causes: vec![cause(
                "a.py:Base",
                vec![
                    at("a.py:Shape", true, Some("a.py:Base")),
                    at("b.py:make", false, Some("a.py:Shape"))
                ]
            )],
            unattributed: Vec::new(),
        }
    );
}

const AB: &str = "def f():\n    return 1\n\n\ndef g():\n    return 2\n";
const EXPLICIT: &str = "from a import f, g\n\n\ndef h():\n    return f() + g()\n";
const STAR: &str = "from a import *\n\n\ndef h():\n    return f() + g()\n";
/// Refers to the module `m` by name.
const MODULE_USER: &str = "import m\n\n\ndef k():\n    return m.h()\n";

/// A module whose import lines were rewritten, explicit names against `*`, every use
/// resolving to the same definitions: the module is in the diff's `changed` list, and
/// its users, in a file that did not change, are compared and not listed.
#[test]
fn a_module_whose_imports_were_rewritten_lists_none_of_its_users() {
    let user = [("c.py", "m", 2, "m.py"), ("c.py", "h", 1, "m.py:h")];
    let explicit = [
        user[0],
        user[1],
        ("m.py", "f", 2, "a.py:f"),
        ("m.py", "g", 2, "a.py:g"),
    ];
    let star = [
        user[0],
        user[1],
        ("m.py", "f", 1, "a.py:f"),
        ("m.py", "g", 1, "a.py:g"),
    ];
    let r = run(
        &Tree {
            files: &[("a.py", AB), ("m.py", EXPLICIT), ("c.py", MODULE_USER)],
            refs: &explicit,
        },
        &Tree {
            files: &[("a.py", AB), ("m.py", STAR), ("c.py", MODULE_USER)],
            refs: &star,
        },
    );
    let changed: Vec<&str> = r.diff.changed.iter().map(|c| c.address.as_str()).collect();
    assert_eq!(changed, ["m.py"]);
    r.assert_compared("m.py:h", "m.py:h");
    r.assert_compared("c.py:k", "c.py:k");
    r.assert_compared("c.py", "c.py");
    assert_eq!(r.through, nothing());
}

/// The same text of a user, its use resolved elsewhere because an import line now
/// names another module: it is listed, under the new target when that is added or
/// changed, and unattributed when it is neither.
#[test]
fn a_use_that_resolves_elsewhere_after_an_import_change_is_listed() {
    let user = |module: &str| format!("from {module} import f\n\n\ndef g():\n    return f()\n");
    let (from_a, from_b) = (user("a"), user("b"));
    let calls = |module: &'static str| -> [Ref<'static>; 1] {
        [(
            "c.py",
            "f",
            2,
            if module == "a" { "a.py:f" } else { "b.py:f" },
        )]
    };
    let ends = |b_after: &str| {
        run(
            &Tree {
                files: &[("a.py", F), ("b.py", F_EDITED), ("c.py", &from_a)],
                refs: &calls("a"),
            },
            &Tree {
                files: &[("a.py", F), ("b.py", b_after), ("c.py", &from_b)],
                refs: &calls("b"),
            },
        )
    };
    // `b.py:f` did not change: the use resolves elsewhere, and no change explains it.
    let r = ends(F_EDITED);
    r.assert_compared("c.py:g", "c.py:g");
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: Vec::new(),
            unattributed: vec![at("c.py:g", false, None)],
        }
    );
    // `b.py:f` changed too: it is the cause.
    let r = ends("def f():\n    return 3\n");
    r.assert_compared("c.py:g", "c.py:g");
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: vec![cause("b.py:f", vec![at("c.py:g", true, Some("b.py:f"))])],
            unattributed: Vec::new(),
        }
    );
}

/// A module with a top-level statement and a function, at two values of each.
fn module_a(top: &str, body: &str) -> String {
    format!("print({top})\n\n\ndef f():\n    return {body}\n")
}

/// `g` refers to the module `a` and to its function `f`.
const G_THROUGH_A: &str = "import a\n\n\ndef g():\n    return a.f()\n";
const G_THROUGH_A_REFS: [Ref; 2] = [("b.py", "a", 2, "a.py"), ("b.py", "f", 1, "a.py:f")];

#[test]
fn a_module_whose_top_level_code_changed_lists_none_of_its_users() {
    let (a1, a2) = (module_a("1", "1"), module_a("2", "1"));
    let r = run(
        &Tree {
            files: &[("a.py", &a1), ("b.py", G_THROUGH_A)],
            refs: &G_THROUGH_A_REFS,
        },
        &Tree {
            files: &[("a.py", &a2), ("b.py", G_THROUGH_A)],
            refs: &G_THROUGH_A_REFS,
        },
    );
    assert!(
        r.diff.changed.iter().any(|c| c.address == "a.py"),
        "{:?}",
        r.diff.changed
    );
    r.assert_compared("b.py:g", "b.py:g");
    assert_eq!(r.through, nothing());
}

/// A module is never a cause and is not walked through: `g`, affected because `f`
/// changed, also mentions the module `a`, whose top-level code changed too, and is
/// listed under `f` only.
#[test]
fn a_changed_module_is_no_cause_beside_the_definition_that_affected() {
    let (a1, a2) = (module_a("1", "1"), module_a("2", "2"));
    let r = run(
        &Tree {
            files: &[("a.py", &a1), ("b.py", G_THROUGH_A)],
            refs: &G_THROUGH_A_REFS,
        },
        &Tree {
            files: &[("a.py", &a2), ("b.py", G_THROUGH_A)],
            refs: &G_THROUGH_A_REFS,
        },
    );
    assert!(
        r.diff.changed.iter().any(|c| c.address == "a.py"),
        "{:?}",
        r.diff.changed
    );
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: vec![cause("a.py:f", vec![at("b.py:g", true, Some("a.py:f"))])],
            unattributed: Vec::new(),
        }
    );
}

/// `g` mentions the module `a`, whose top-level code changed, and its `k`, imported
/// from `a` by name, resolves at the first end and is a reference by another name at
/// the second: its `meaning` differs because a name resolves differently, the changed
/// module is no cause, and it is unattributed. (`k` is a bare name, not `a.k`: after
/// the module, the engine would look `k` up in `a` and find it.)
#[test]
fn a_definition_linked_only_by_a_changed_module_is_unattributed() {
    let a = |top: &str| format!("{}\n\ndef k():\n    return 1\n", module_a(top, "1"));
    let (a1, a2) = (a("1"), a("2"));
    let user = "import a\nfrom a import k\n\n\ndef g():\n    return a.f(k)\n";
    let r = run(
        &Tree {
            files: &[("a.py", &a1), ("b.py", user)],
            refs: &[
                ("b.py", "a", 3, "a.py"),
                ("b.py", "f", 1, "a.py:f"),
                ("b.py", "k", 2, "a.py:k"),
            ],
        },
        &Tree {
            files: &[("a.py", &a2), ("b.py", user)],
            refs: &[
                ("b.py", "a", 3, "a.py"),
                ("b.py", "f", 1, "a.py:f"),
                ("b.py", "k", 2, "a.py:f"),
            ],
        },
    );
    assert!(
        r.diff.changed.iter().any(|c| c.address == "a.py"),
        "{:?}",
        r.diff.changed
    );
    assert_eq!(r.deps_b.graph.distrusted, 1);
    // `k` is a reference at the first end and unresolved at the second: a name resolves
    // differently.
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: Vec::new(),
            unattributed: vec![differently("b.py:g")],
        }
    );
}

#[test]
fn a_distrusted_reference_is_no_cause() {
    let a1 = "def f():\n    return 1\n\n\ndef k():\n    return 1\n";
    let a2 = "def f():\n    return 2\n\n\ndef k():\n    return 1\n";
    let user = "from a import k\n\n\ndef g():\n    return k()\n";
    // The index says `g`'s `k` is `f`.
    let refs = [("b.py", "k", 2, "a.py:f")];
    let r = run(
        &Tree {
            files: &[("a.py", a1), ("b.py", user)],
            refs: &refs,
        },
        &Tree {
            files: &[("a.py", a2), ("b.py", user)],
            refs: &refs,
        },
    );
    assert_eq!(r.deps_b.graph.distrusted, 1);
    r.assert_compared("b.py:g", "b.py:g");
    assert_eq!(r.through, nothing());
}

/// Ends asked differently, one under renames and the other not, are a caller's error.
#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "both ends are asked with the same renames")]
fn ends_asked_differently_are_refused() {
    let tree = Tree {
        files: &[("a.py", F), ("b.py", G)],
        refs: &[G_CALLS_F],
    };
    let r = run_with(&tree, None, Renamed::Neither);
    let mut a = r.deps_a.clone();
    a.meanings_renamed = Some(a.meanings.clone());
    through_dependency(&a, &r.deps_b, &r.diff);
}

#[test]
fn a_recovered_name_carries_a_change() {
    let init = "from ._a import *\n";
    let a1 = "def alpha():\n    return 1\n\n\ndef beta():\n    return 2\n";
    let a2 = "def alpha():\n    return 1\n\n\ndef beta():\n    return 3\n";
    let user = "import pkg\n\n\ndef g():\n    return pkg.beta()\n";
    // The star-imported module is named in its statement; the index says `g`'s `beta`
    // is `alpha`.
    let refs = [
        ("pkg/__init__.py", "_a", 1, "pkg/_a.py"),
        ("b.py", "pkg", 2, "pkg/__init__.py"),
        ("b.py", "beta", 1, "pkg/_a.py:alpha"),
    ];
    let r = run(
        &Tree {
            files: &[("pkg/__init__.py", init), ("pkg/_a.py", a1), ("b.py", user)],
            refs: &refs,
        },
        &Tree {
            files: &[("pkg/__init__.py", init), ("pkg/_a.py", a2), ("b.py", user)],
            refs: &refs,
        },
    );
    assert_eq!(r.deps_b.graph.recovered, 1);
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: vec![cause(
                "pkg/_a.py:beta",
                vec![at("b.py:g", true, Some("pkg/_a.py:beta"))]
            )],
            unattributed: Vec::new(),
        }
    );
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

/// Each call of the tree "Chains". The first leaf of a name is its own definition, but
/// for `q`, which `p` calls before it is defined.
const CHAINS_REFS: [Ref; 7] = [
    ("c.py", "c", 2, "c.py:c"),
    ("c.py", "c", 3, "c.py:c"),
    ("c.py", "m1", 2, "c.py:m1"),
    ("c.py", "m2", 2, "c.py:m2"),
    ("c.py", "q", 1, "c.py:q"),
    ("c.py", "p", 2, "c.py:p"),
    ("c.py", "c", 4, "c.py:c"),
];

/// The tree "Chains" in two commits that differ only in what `c` returns.
fn chains() -> Through {
    let edited = CHAINS.replace("return 1", "return 2");
    run(
        &Tree {
            files: &[("c.py", CHAINS)],
            refs: &CHAINS_REFS,
        },
        &Tree {
            files: &[("c.py", &edited)],
            refs: &CHAINS_REFS,
        },
    )
    .through
}

/// Each definition under `cause` with the address of the one before it.
fn befores(cause: &Cause) -> std::collections::BTreeMap<&str, Option<&str>> {
    cause
        .definitions
        .iter()
        .map(|d| (d.address.as_str(), d.through.as_deref()))
        .collect()
}

#[test]
fn each_definition_reached_names_the_one_before_it() {
    let through = chains();
    assert_eq!(through.causes.len(), 1, "{through:?}");
    assert_eq!(through.causes[0].cause, "c.py:c");
    assert_eq!(
        befores(&through.causes[0]),
        [
            ("c.py:m1", Some("c.py:c")),
            ("c.py:m2", Some("c.py:c")),
            ("c.py:p", Some("c.py:q")),
            ("c.py:q", Some("c.py:c")),
            ("c.py:top", Some("c.py:m1")),
        ]
        .into()
    );
}

#[test]
fn following_the_one_before_ends_at_the_cause() {
    let through = chains();
    assert!(!through.causes.is_empty());
    for cause in &through.causes {
        let before = befores(cause);
        // Some definition is reached through another than the cause itself.
        assert!(before.values().any(|&b| b != Some(cause.cause.as_str())));
        for &start in before.keys() {
            let mut at = start;
            let mut steps = 0;
            while at != cause.cause {
                at = before[at].unwrap_or_else(|| panic!("{at} names none"));
                steps += 1;
                assert!(
                    steps <= cause.definitions.len(),
                    "{start} loops: {before:?}"
                );
            }
        }
    }
}

#[test]
fn every_definition_on_the_way_is_under_the_same_cause() {
    let through = chains();
    assert!(!through.causes.is_empty());
    for cause in &through.causes {
        let before = befores(cause);
        // Some definition is reached through another than the cause itself.
        assert!(before.values().any(|&b| b != Some(cause.cause.as_str())));
        for (d, b) in &before {
            let b = b.unwrap_or_else(|| panic!("{d} names none"));
            assert!(
                b == cause.cause || before.contains_key(b),
                "{d} is reached through {b}, not under {}",
                cause.cause
            );
        }
    }
}

#[test]
fn an_unattributed_definition_names_none() {
    // At the second commit no call of `c` resolves: nothing is under a cause.
    let edited = CHAINS.replace("return 1", "return 2");
    let refs_b: Vec<Ref> = CHAINS_REFS
        .into_iter()
        .filter(|r| r.3 != "c.py:c")
        .collect();
    let through = run(
        &Tree {
            files: &[("c.py", CHAINS)],
            refs: &CHAINS_REFS,
        },
        &Tree {
            files: &[("c.py", &edited)],
            refs: &refs_b,
        },
    )
    .through;
    assert!(!through.unattributed.is_empty(), "{through:?}");
    for d in &through.unattributed {
        assert_eq!(d.through, None, "{d:?}");
    }
}

#[test]
fn a_module_under_the_cause_is_before_nothing() {
    // `c.py` calls `c` at its top level, so the module is under `c` at step 1 beside `m1`;
    // `r` uses the module and `m1`, and the module's address is the smaller.
    let c = format!("{CHAINS}\nc()\n");
    let edited = c.replace("return 1", "return 2");
    let e = "import c\n\n\ndef r():\n    return c.m1()\n";
    let mut refs = CHAINS_REFS.to_vec();
    refs.extend([
        ("c.py", "c", 5, "c.py:c"),
        ("e.py", "c", 2, "c.py"),
        ("e.py", "m1", 1, "c.py:m1"),
    ]);
    let through = run(
        &Tree {
            files: &[("c.py", &c), ("e.py", e)],
            refs: &refs,
        },
        &Tree {
            files: &[("c.py", &edited), ("e.py", e)],
            refs: &refs,
        },
    )
    .through;
    assert_eq!(through.causes.len(), 1, "{through:?}");
    let before = befores(&through.causes[0]);
    assert_eq!(before.get("c.py"), Some(&Some("c.py:c")), "{before:?}");
    assert_eq!(before.get("e.py:r"), Some(&Some("c.py:m1")), "{before:?}");
    assert!(!before.values().any(|&b| b == Some("c.py")), "{before:?}");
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

const TIE_REFS: [Ref; 4] = [
    ("t.py", "c", 2, "t.py:c"),
    ("t.py", "c", 3, "t.py:c"),
    ("t.py", "y", 2, "t.py:y"),
    ("t.py", "x", 2, "t.py:x"),
];

#[test]
fn of_two_before_at_one_step_the_smaller_address_is_kept() {
    let edited = TIE.replace("return 1", "return 2");
    let got = run(
        &Tree {
            files: &[("t.py", TIE)],
            refs: &TIE_REFS,
        },
        &Tree {
            files: &[("t.py", &edited)],
            refs: &TIE_REFS,
        },
    );
    let id = |address: &str| got.deps_b.graph.id(address).unwrap();
    assert!(
        id("t.py:y") < id("t.py:x"),
        "the fixture is as meant: y has the smaller id"
    );
    let through = &got.through;
    assert_eq!(through.causes.len(), 1, "{through:?}");
    assert_eq!(through.causes[0].cause, "t.py:c");
    // `t` is reached at step 2 through `y` and `x`, both at step 1: `x`, the smaller
    // address, is kept, not `y`, the smaller id.
    assert_eq!(
        befores(&through.causes[0]),
        [
            ("t.py:t", Some("t.py:x")),
            ("t.py:x", Some("t.py:c")),
            ("t.py:y", Some("t.py:c")),
        ]
        .into()
    );
}
