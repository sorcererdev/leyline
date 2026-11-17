//! Changed through a dependency (design 8.7): two commits of a `TestRepo`, each with its
//! index named by `.fake-index`, the dependency half of each from `deps_at` with the
//! fake indexer, and the semantic diff between them.
#![cfg(unix)]

mod common;

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use montjoie_deps::testing::{At, FakeIndex};
use montjoie_deps::{
    Affected, Ask, Cause, DepsConfig, Found, Through, TreeDeps, Unavailable, deps_at, find_in,
    through_dependency,
};
use montjoie_history::{CommitId, Options, Repo, SemanticDiff, semantic_diff};
use montjoie_lang::Renames;
use montjoie_store::{SqliteDepsStore, SqliteStore};
use montjoie_testkit::{TestRepo, fake_indexer};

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

/// What `through_dependency` says from `a` to `b`, and the diff it read.
struct Run {
    through: Through,
    diff: SemanticDiff,
}

/// Commits `a`, then `b` (every file of `a` that `b` does not have removed), and runs
/// the diff and the dependency half of each end.
fn run(a: &Tree, b: &Tree) -> Run {
    run_with(a, Some(b))
}

/// As [`run`]; without `b`, both ends are the commit of `a`.
fn run_with(a: &Tree, b: Option<&Tree>) -> Run {
    let tools = tempfile::tempdir().unwrap();
    let mut indexes = vec![("a", index(a))];
    if let Some(b) = b {
        indexes.push(("b", index(b)));
    }
    let program = fake_indexer(tools.path(), &indexes);
    let r = TestRepo::new();
    for (path, text) in a.files {
        r.write(path, text);
    }
    r.write(".fake-index", "a\n");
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
            r.write(".fake-index", "b\n");
            r.commit("b")
        }
    };
    let repo = Repo::discover(r.path()).unwrap();
    let (c1, c2) = (repo.resolve(&c1).unwrap(), repo.resolve(&c2).unwrap());
    let store_dir = tempfile::tempdir().unwrap();
    let mut store = open_store(store_dir.path());
    let diff = semantic_diff(&repo, &mut store, &c1, &c2, &Options::default()).unwrap();
    let deps_a = deps(&repo, store_dir.path(), &program, &c1, Some(&diff.renames));
    let deps_b = deps(&repo, store_dir.path(), &program, &c2, None);
    Run {
        through: through_dependency(&deps_a, &deps_b, &diff),
        diff,
    }
}

fn open_store(dir: &Path) -> SqliteStore {
    let langs: Vec<(&str, u32, [u8; 32])> = montjoie_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    SqliteStore::open(&dir.join("store.db"), &langs).unwrap()
}

/// The dependency half of `commit`, the indexer asked to run.
fn deps(
    repo: &Repo,
    dir: &Path,
    program: &Path,
    commit: &CommitId,
    renames: Option<&Renames>,
) -> TreeDeps {
    let program = program.as_os_str().to_owned();
    let env = move |name: &str| match name {
        "MONTJOIE_SCIP_PYTHON" => Some(program.clone()),
        "MONTJOIE_NODE" => Some(OsString::from("/bin/sh")),
        _ => None,
    };
    let find = |config: &DepsConfig| -> Result<Found, Unavailable> { find_in(config, &env, None) };
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames,
        find: &find,
    };
    let mut store =
        SqliteDepsStore::open(&SqliteDepsStore::path_beside(&dir.join("store.db"))).unwrap();
    deps_at(
        repo,
        &mut store,
        dir,
        commit,
        python(),
        &Options::default(),
        &ask,
    )
    .unwrap()
    .unwrap()
}

/// An affected definition whose address did not change, paired with certainty.
fn at(address: &str, direct: bool) -> Affected {
    Affected {
        address: address.to_string(),
        from: None,
        direct,
        guess: None,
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
            causes: vec![cause("a.py:f", vec![at("b.py:g", true)])],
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
                vec![at("b.py:g", true), at("c.py:h", false)]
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
                cause("a.py:f1", vec![at("b.py:g", true), at("b.py:h", true)]),
                cause("a.py:f2", vec![at("b.py:g", true)]),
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
            causes: vec![cause("c.py:f", vec![at("b.py:g", true)])],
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
    assert_eq!(
        r.through,
        Through {
            total: 1,
            causes: Vec::new(),
            unattributed: vec![at("b.py:g", false)],
        }
    );
}

#[test]
fn a_rename_lists_nothing() {
    let renamed = F.replace("def f", "def f2");
    let b_new = G.replace("f", "f2");
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", G)],
            refs: &[G_CALLS_F],
        },
        &Tree {
            files: &[("a.py", &renamed), ("b.py", &b_new)],
            refs: &[("b.py", "f2", 2, "a.py:f2")],
        },
    );
    assert!(!r.diff.moved.is_empty(), "{:?}", r.diff);
    assert_eq!(r.through, nothing());
}

#[test]
fn a_rename_lists_nothing_with_a_reference_left_unresolved() {
    // `k`'s call is written as its text at both ends.
    let b = format!("{G}\n\ndef k():\n    return f() + 1\n");
    let renamed = F.replace("def f", "def f2");
    let b_new = b.replace("f", "f2");
    let r = run(
        &Tree {
            files: &[("a.py", F), ("b.py", &b)],
            refs: &[G_CALLS_F],
        },
        &Tree {
            files: &[("a.py", &renamed), ("b.py", &b_new)],
            refs: &[("b.py", "f2", 2, "a.py:f2")],
        },
    );
    assert_eq!(
        r.diff.renames.names.get("f").map(String::as_str),
        Some("f2")
    );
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
    assert!(!r.diff.moved.is_empty(), "{:?}", r.diff);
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
            causes: vec![cause("b.py:g", vec![at("c.py:h", true)])],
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
                    ..at("d.py:g", true)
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
    );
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
                vec![at("a.py:Shape", true), at("b.py:make", false)]
            )],
            unattributed: Vec::new(),
        }
    );
}
