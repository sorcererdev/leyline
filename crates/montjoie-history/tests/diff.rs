//! The semantic diff between two commits: each test scripts a history with `TestRepo`
//! and asserts every list of the diff exactly.

use montjoie_history::{
    ChangedDef, CommitId, MovedDef, Options, Repo, SemanticDiff, index_history, lineages_at,
    semantic_diff,
};
use montjoie_store::{EventKind, LineageId, SqliteStore};
use montjoie_testkit::TestRepo;

fn open_store(dir: &tempfile::TempDir) -> SqliteStore {
    let langs: Vec<(&str, u32)> = montjoie_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version))
        .collect();
    SqliteStore::open(&dir.path().join("store.db"), &langs).unwrap()
}

fn id(repo: &Repo, rev: &str) -> CommitId {
    repo.resolve(rev).unwrap()
}

/// The diff from `a` to `b` with a fresh store.
fn diff(r: &TestRepo, a: &str, b: &str) -> SemanticDiff {
    let repo = Repo::discover(r.path()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut store = open_store(&dir);
    semantic_diff(
        &repo,
        &mut store,
        &id(&repo, a),
        &id(&repo, b),
        &Options::default(),
    )
    .unwrap()
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

fn moved(from: &str, to: &str, guess: Option<f64>) -> MovedDef {
    MovedDef {
        from: from.to_string(),
        to: to.to_string(),
        guess,
    }
}

fn body_changed(address: &str) -> ChangedDef {
    ChangedDef {
        address: address.to_string(),
        from: None,
        kind: EventKind::BodyChanged,
        renaming: Vec::new(),
        guess: None,
    }
}

const A1: &str = "\
def keep():
    return 1


def edit(x):
    return x + 1


def gone(items):
    for item in items:
        print(item)


def helper(x):
    y = x + 1
    return y * 2


def user():
    return helper(3)
";

/// `edit` edited, `gone` replaced by `fresh`, `helper` renamed `assist` and its caller
/// updated: the module keeps five members in the same order.
const A2: &str = "\
def keep():
    return 1


def edit(x):
    return x + 2


def fresh():
    return {\"key\": \"value\"}


def assist(x):
    y = x + 1
    return y * 2


def user():
    return assist(3)
";

const B1: &str = "\
def first():
    return 10


def second():
    return 20
";

const B2: &str = "\
def second():
    return 20


def first():
    return 10
";

const MOVER: &str = "def mover(a, b):\n    total = a * b\n    return total + 7\n";
const STAY: &str = "def stay():\n    return 9\n";

/// A history whose second commit exercises every category; returns both commits.
fn every_category() -> (TestRepo, String, String) {
    let r = TestRepo::new();
    r.write("a.py", A1);
    r.write("b.py", B1);
    r.write("c.py", format!("{STAY}\n\n{MOVER}"));
    let c1 = r.commit("first");
    r.write("a.py", A2);
    r.write("b.py", B2);
    r.write("c.py", STAY);
    r.write("d.py", MOVER);
    let c2 = r.commit("second");
    (r, c1, c2)
}

fn every_category_expected() -> SemanticDiff {
    SemanticDiff {
        added: s(&["a.py:fresh", "d.py"]),
        removed: s(&["a.py:gone"]),
        // `c.py` lost a member: its module's own text changed.
        changed: vec![body_changed("a.py:edit"), body_changed("c.py")],
        reordered: s(&["b.py"]),
        moved: vec![
            moved("a.py:helper", "a.py:assist", None),
            moved("c.py:mover", "d.py:mover", None),
        ],
        references_updated: s(&["a.py:user"]),
        formatting_only_files: 0,
    }
}

#[test]
fn each_category_gets_its_definitions() {
    let (r, c1, c2) = every_category();
    assert_eq!(diff(&r, &c1, &c2), every_category_expected());
}

#[test]
fn a_reformatted_file_counts_as_formatting_only() {
    let r = TestRepo::new();
    r.write("a.py", "x = 'a'\n\n\n\ndef f():\n    return 'b'\n");
    let c1 = r.commit("first");
    r.write("a.py", "x = \"a\"\n\n\ndef f():\n\n    return \"b\"\n");
    let c2 = r.commit("reformat");
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            formatting_only_files: 1,
            ..SemanticDiff::default()
        }
    );
}

#[test]
fn a_docstring_only_change_is_formatting_only() {
    let r = TestRepo::new();
    r.write("a.py", "def f():\n    return 1\n");
    let c1 = r.commit("first");
    r.write("a.py", "def f():\n    \"\"\"Say one.\"\"\"\n    return 1\n");
    let c2 = r.commit("document");
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            formatting_only_files: 1,
            ..SemanticDiff::default()
        }
    );
}

fn lineage_of(r: &TestRepo, commit: &str, path: &str, name: &str) -> LineageId {
    let repo = Repo::discover(r.path()).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut store = open_store(&dir);
    let c = id(&repo, commit);
    index_history(
        &repo,
        &mut store,
        std::slice::from_ref(&c),
        &Options::default(),
    )
    .unwrap();
    lineages_at(&repo, &store, &c, &Options::default())
        .unwrap()
        .into_iter()
        .find(|t| t.def.path == path && t.def.def.name == name)
        .unwrap()
        .lineage
}

#[test]
fn deleted_then_restored_is_unchanged_between_the_ends() {
    let f = "def f(x):\n    return x * 3\n";
    let g = "def g():\n    return 4\n";
    let r = TestRepo::new();
    r.write("a.py", format!("{f}\n\n{g}"));
    let c1 = r.commit("first");
    r.write("a.py", g);
    r.commit("delete f");
    // Restored with a comment, so the file differs from the first commit's.
    r.write("a.py", format!("# back\n{f}\n\n{g}"));
    let c3 = r.commit("restore f");
    assert_ne!(
        lineage_of(&r, &c1, "a.py", "f"),
        lineage_of(&r, &c3, "a.py", "f")
    );
    assert_eq!(
        diff(&r, &c1, &c3),
        SemanticDiff {
            formatting_only_files: 1,
            ..SemanticDiff::default()
        }
    );
}

#[test]
fn renamed_across_several_commits_is_one_moved_pair() {
    let body = "(x):\n    y = x * 2\n    return y - 1\n";
    let other = "def other():\n    return 5\n";
    let r = TestRepo::new();
    r.write("a.py", format!("def alpha{body}\n\n{other}"));
    let c1 = r.commit("first");
    r.write("a.py", format!("def beta{body}\n\n{other}"));
    r.commit("rename");
    r.write("a.py", format!("def gamma{body}\n\n{other}"));
    let c3 = r.commit("rename again");
    assert_eq!(
        diff(&r, &c1, &c3),
        SemanticDiff {
            moved: vec![moved("a.py:alpha", "a.py:gamma", None)],
            ..SemanticDiff::default()
        }
    );
}

const LEDGER: &str = "\
class Ledger:
    def add(self, amount):
        self.entries.append(amount)
        return len(self.entries)

    def total(self):
        result = 0
        for entry in self.entries:
            result += entry
        return result
";

const STAYS: &str = "def stays():\n    return 0\n";

#[test]
fn a_moved_class_reports_the_class_not_its_methods() {
    let r = TestRepo::new();
    r.write("a.py", format!("{STAYS}\n\n{LEDGER}"));
    let c1 = r.commit("first");
    r.write("a.py", STAYS);
    r.write("b.py", LEDGER);
    let c2 = r.commit("move the class");
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            added: s(&["b.py"]),
            changed: vec![body_changed("a.py")],
            moved: vec![moved("a.py:Ledger", "b.py:Ledger", None)],
            ..SemanticDiff::default()
        }
    );
}

#[test]
fn a_moved_class_with_one_edited_method_reports_both() {
    let r = TestRepo::new();
    r.write("a.py", format!("{STAYS}\n\n{LEDGER}"));
    let c1 = r.commit("first");
    r.write("a.py", STAYS);
    r.write(
        "b.py",
        LEDGER.replace("return len(self.entries)", "return amount"),
    );
    let c2 = r.commit("move the class, edit a method");
    let d = diff(&r, &c1, &c2);
    // The class follows its members, so its link is a guess.
    let class_guess = d.moved.first().and_then(|m| m.guess);
    assert!(class_guess.is_some_and(|g| g > 0.0 && g <= 1.0), "{d:?}");
    let method_guess = d
        .changed
        .iter()
        .find(|c| c.address == "b.py:Ledger.add")
        .and_then(|c| c.guess);
    assert_eq!(
        d,
        SemanticDiff {
            added: s(&["b.py"]),
            changed: vec![
                body_changed("a.py"),
                ChangedDef {
                    address: "b.py:Ledger.add".to_string(),
                    from: Some("a.py:Ledger.add".to_string()),
                    kind: EventKind::BodyChanged,
                    renaming: Vec::new(),
                    guess: method_guess,
                },
            ],
            moved: vec![moved("a.py:Ledger", "b.py:Ledger", class_guess)],
            ..SemanticDiff::default()
        }
    );
}

/// The categories' history on two branches from a common base: the diff runs from one
/// branch's tip to the other's.
fn branches() -> (TestRepo, String, String) {
    let r = TestRepo::new();
    r.write("a.py", A1);
    r.write("b.py", B1);
    r.write("c.py", format!("{STAY}\n\n{MOVER}"));
    r.commit("base");
    r.branch("left");
    r.write("a.py", A2);
    r.commit("left a");
    r.write("c.py", STAY);
    r.write("d.py", MOVER);
    let left = r.commit("left c");
    r.switch("main");
    r.write("b.py", B2);
    r.commit("main b");
    r.write("a.py", A1.replace("return 1", "return 100"));
    let main = r.commit("main a");
    (r, left, main)
}

#[test]
fn the_diff_is_the_same_in_either_indexing_order() {
    let (r, left, main) = branches();
    let repo = Repo::discover(r.path()).unwrap();
    let (a, b) = (id(&repo, &left), id(&repo, &main));
    let run = |tips: &[&[CommitId]]| {
        let dir = tempfile::tempdir().unwrap();
        let mut store = open_store(&dir);
        for t in tips {
            index_history(&repo, &mut store, t, &Options::default()).unwrap();
        }
        semantic_diff(&repo, &mut store, &a, &b, &Options::default()).unwrap()
    };
    let (sa, sb) = (std::slice::from_ref(&a), std::slice::from_ref(&b));
    let never = run(&[]);
    let a_first = run(&[sa, sb]);
    let b_first = run(&[sb, sa]);
    let together = run(&[&[a.clone(), b.clone()]]);
    assert_ne!(never, SemanticDiff::default());
    assert_eq!(a_first, never);
    assert_eq!(b_first, never);
    assert_eq!(together, never);
}

#[test]
fn diffing_a_commit_with_itself_is_empty() {
    let (r, _, c2) = every_category();
    assert_eq!(diff(&r, &c2, &c2), SemanticDiff::default());
}

#[test]
fn b_before_a_is_the_mirror_image() {
    let (r, c1, c2) = every_category();
    let forward = every_category_expected();
    let back = diff(&r, &c2, &c1);
    assert_eq!(back.added, forward.removed);
    assert_eq!(back.removed, forward.added);
    let mut reversed: Vec<MovedDef> = forward
        .moved
        .iter()
        .map(|m| moved(&m.to, &m.from, m.guess))
        .collect();
    reversed.sort_by(|x, y| x.to.cmp(&y.to));
    assert_eq!(back.moved, reversed);
}

/// Ruling on guesses: a pair the diff's own matching guesses carries the matcher's
/// score, though no lineage links the two versions.
#[test]
fn a_pair_the_diff_matches_by_similarity_is_a_guess() {
    let old = "def process(items):\n    out = []\n    for item in items:\n        if not item:\n            \
               raise ValueError(item)\n        out.append(item.strip())\n    total = len(out)\n    \
               return out, total\n";
    let new = old
        .replace("def process", "def handle")
        .replace("raise ValueError(item)", "raise TypeError(item.name)");
    let other = "def other():\n    return 5\n";
    let r = TestRepo::new();
    r.write("a.py", format!("{old}\n\n{other}"));
    let c1 = r.commit("first");
    r.write("a.py", other);
    r.commit("delete");
    r.write("a.py", format!("{new}\n\n{other}"));
    let c3 = r.commit("bring it back, renamed and edited");
    assert_ne!(
        lineage_of(&r, &c1, "a.py", "process"),
        lineage_of(&r, &c3, "a.py", "handle")
    );
    let d = diff(&r, &c1, &c3);
    let guess = d.changed.first().and_then(|c| c.guess);
    assert!(guess.is_some_and(|g| g > 0.0 && g < 1.0), "{d:?}");
    assert_eq!(
        d,
        SemanticDiff {
            changed: vec![ChangedDef {
                address: "a.py:handle".to_string(),
                from: Some("a.py:process".to_string()),
                kind: EventKind::BodyChanged,
                renaming: Vec::new(),
                guess,
            }],
            ..SemanticDiff::default()
        }
    );
}

/// Ruling on guesses: a guess made before both ends carried nothing between them.
#[test]
fn a_guess_older_than_both_ends_is_not_shown() {
    let r = TestRepo::new();
    r.write("a.py", format!("{STAYS}\n\n{LEDGER}"));
    r.commit("first");
    r.write("a.py", STAYS);
    let edited = LEDGER.replace("return len(self.entries)", "return amount");
    r.write("b.py", &edited);
    let c2 = r.commit("move the class, edit a method, by a guess");
    r.write("b.py", edited.replace("return amount", "return amount * 2"));
    let c3 = r.commit("edit the guessed method again");
    assert_eq!(
        diff(&r, &c2, &c3),
        SemanticDiff {
            changed: vec![body_changed("b.py:Ledger.add")],
            ..SemanticDiff::default()
        }
    );
}
