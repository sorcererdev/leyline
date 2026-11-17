//! The semantic diff between two commits: each test scripts a history with `TestRepo`
//! and asserts every list of the diff exactly.

use std::collections::BTreeMap;

mod common;

use montjoie_history::{
    ChangedDef, CommitId, MovedDef, Options, Origin, PairedDef, ReorderedDef, Repo, SemanticDiff,
    Side, SideFile, UpdatedDef, index_history, lineages_at, match_commit, semantic_diff,
};
use montjoie_lang::{Budget, Renames, address, for_path, parse_file};
use montjoie_store::{EventKind, LineageId, SqliteStore};
use montjoie_testkit::TestRepo;

fn open_store(dir: &tempfile::TempDir) -> SqliteStore {
    let langs: Vec<(&str, u32, [u8; 32])> = montjoie_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    SqliteStore::open(&dir.path().join("store.db"), &langs).unwrap()
}

fn id(repo: &Repo, rev: &str) -> CommitId {
    repo.resolve(rev).unwrap()
}

/// The diff from `a` to `b` with a fresh store, every field of it.
fn full_diff(r: &TestRepo, a: &str, b: &str) -> SemanticDiff {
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

/// The lists of the diff from `a` to `b`: its pairs and renames left out, which the
/// tests of those assert themselves.
fn diff(r: &TestRepo, a: &str, b: &str) -> SemanticDiff {
    SemanticDiff {
        pairs: Vec::new(),
        renames: Renames::default(),
        ..full_diff(r, a, b)
    }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// A move whose content is identical: the two `shape` hashes are equal.
fn moved(from: &str, to: &str, guess: Option<f64>) -> MovedDef {
    MovedDef {
        from: from.to_string(),
        to: to.to_string(),
        references_updated: false,
        guess,
    }
}

/// A move whose content differs only by names renamed elsewhere.
fn moved_updated(from: &str, to: &str) -> MovedDef {
    MovedDef {
        references_updated: true,
        ..moved(from, to, None)
    }
}

/// Definitions whose references alone were updated, none of them paired by a guess.
fn updated(v: &[&str]) -> Vec<UpdatedDef> {
    v.iter()
        .map(|x| UpdatedDef {
            address: x.to_string(),
            guess: None,
        })
        .collect()
}

fn reordered(address: &str, from: Option<&str>) -> ReorderedDef {
    ReorderedDef {
        address: address.to_string(),
        from: from.map(str::to_string),
        guess: None,
    }
}

/// The guess `match_commit` gives each definition of `new_rev`'s `new_paths`, matched
/// against `old_rev`'s `old_paths` as one commit is matched against its parent: by
/// address at the new side.
fn commit_guesses(
    r: &TestRepo,
    (old_rev, old_paths): (&str, &[&str]),
    (new_rev, new_paths): (&str, &[&str]),
) -> BTreeMap<String, Option<f64>> {
    let read = |rev: &str, paths: &[&str]| -> Vec<(String, String)> {
        paths
            .iter()
            .map(|p| {
                (
                    p.to_string(),
                    r.git(&["show", &format!("{rev}:{p}")]) + "\n",
                )
            })
            .collect()
    };
    let (old_src, new_src) = (read(old_rev, old_paths), read(new_rev, new_paths));
    fn side(sources: &[(String, String)]) -> Side<'_> {
        Side {
            files: sources
                .iter()
                .map(|(path, text)| SideFile {
                    path: path.clone(),
                    parsed: parse_file(
                        for_path(path).unwrap(),
                        text.as_bytes(),
                        Budget::seconds(f64::INFINITY),
                    )
                    .unwrap(),
                    lineages: Vec::new(),
                })
                .collect(),
        }
    }
    let (old, new) = (side(&old_src), side(&new_src));
    let matching = match_commit(&old, &new).unwrap();
    matching
        .outcomes
        .iter()
        .map(|o| {
            let file = &new.files[o.file];
            let name = &file.parsed.defs().defs[o.index].name;
            let guess = match o.origin {
                Origin::Continues { guess, .. } => guess,
                Origin::Created { .. } => None,
            };
            (address(&file.path, name), guess)
        })
        .collect()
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
        // `c.py` only lost a member: `members_changed`, which is no change of content.
        changed: vec![body_changed("a.py:edit")],
        reordered: vec![reordered("b.py", None)],
        moved: vec![
            moved("a.py:helper", "a.py:assist", None),
            moved("c.py:mover", "d.py:mover", None),
        ],
        references_updated: updated(&["a.py:user"]),
        formatting_only_files: 0,
        ..SemanticDiff::default()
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
            moved: vec![moved("a.py:Ledger", "b.py:Ledger", None)],
            ..SemanticDiff::default()
        }
    );
}

const SHOP: &str = "\
class Shop:
    def compute(self, x):
        total = x * 2 + 1
        if total > 10:
            return total + self.helper(x)
        return total

    def other(self, y):
        value = y - 3
        while value > 0:
            value = value // 2
        return value
";

/// A method renamed in the commit that moves its file: the class and the method that
/// kept its name went with the file, which is the one listed; the renamed method is
/// listed itself, since its address changed by more than its container's.
#[test]
fn a_method_renamed_in_a_moved_file_is_listed() {
    let r = TestRepo::new();
    r.write("pkg/shop.py", SHOP);
    let c1 = r.commit("first");
    r.mv("pkg/shop.py", "pkg/store.py");
    r.write("pkg/store.py", SHOP.replace("compute", "calculate"));
    let c2 = r.commit("move the file, rename a method");
    let scores = commit_guesses(&r, (&c1, &["pkg/shop.py"]), (&c2, &["pkg/store.py"]));
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            moved: vec![
                moved("pkg/shop.py", "pkg/store.py", scores["pkg/store.py"]),
                moved(
                    "pkg/shop.py:Shop.compute",
                    "pkg/store.py:Shop.calculate",
                    scores["pkg/store.py:Shop.calculate"],
                ),
            ],
            ..SemanticDiff::default()
        }
    );
}

/// The same two edits in two commits, compared across both.
#[test]
fn a_method_renamed_after_its_file_moved_is_listed() {
    let r = TestRepo::new();
    r.write("pkg/shop.py", SHOP);
    let c1 = r.commit("first");
    r.mv("pkg/shop.py", "pkg/store.py");
    r.commit("move the file");
    r.write("pkg/store.py", SHOP.replace("compute", "calculate"));
    let c3 = r.commit("rename a method");
    assert_eq!(
        diff(&r, &c1, &c3),
        SemanticDiff {
            moved: vec![
                moved("pkg/shop.py", "pkg/store.py", None),
                moved(
                    "pkg/shop.py:Shop.compute",
                    "pkg/store.py:Shop.calculate",
                    None
                ),
            ],
            ..SemanticDiff::default()
        }
    );
}

/// A class and one of its methods renamed in one commit: both renames are listed; the
/// method that kept its name is not.
#[test]
fn a_method_renamed_with_its_class_is_listed() {
    let r = TestRepo::new();
    r.write("shop.py", SHOP);
    let c1 = r.commit("first");
    r.write(
        "shop.py",
        SHOP.replace("Shop", "Store")
            .replace("compute", "calculate"),
    );
    let c2 = r.commit("rename the class and a method");
    let scores = commit_guesses(&r, (&c1, &["shop.py"]), (&c2, &["shop.py"]));
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            moved: vec![
                moved("shop.py:Shop", "shop.py:Store", scores["shop.py:Store"]),
                moved(
                    "shop.py:Shop.compute",
                    "shop.py:Store.calculate",
                    scores["shop.py:Store.calculate"],
                ),
            ],
            ..SemanticDiff::default()
        }
    );
}

/// A second definition of a name, carried by its class to another file where it is the
/// only one: its address changed by more than its container's (`f#2` is now `f`), so
/// it is listed.
#[test]
fn a_carried_definition_whose_ordinal_changed_is_listed() {
    let first =
        "    def f(self, x):\n        total = x * 2 + 1\n        return total - self.base\n";
    let second = "    def f(self, y):\n        value = [y, y + 1, y + 2]\n        return len(value) * self.scale\n";
    let last = "    def g(self):\n        self.count += 1\n        return self.count\n";
    let r = TestRepo::new();
    r.write(
        "a.py",
        format!("{STAYS}\n\nclass C:\n{first}\n{second}\n{last}"),
    );
    let c1 = r.commit("first");
    r.write("a.py", STAYS);
    r.write("b.py", format!("class C:\n{second}\n{last}"));
    let c2 = r.commit("move the class without its first f");
    let scores = commit_guesses(&r, (&c1, &["a.py"]), (&c2, &["a.py", "b.py"]));
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            added: s(&["b.py"]),
            removed: s(&["a.py:C.f"]),
            moved: vec![
                moved("a.py:C", "b.py:C", scores["b.py:C"]),
                moved("a.py:C.f#2", "b.py:C.f", scores["b.py:C.f"]),
            ],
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
    // The scores the commit's own matching gave, which its events recorded.
    let scores = commit_guesses(&r, (&c1, &["a.py"]), (&c2, &["a.py", "b.py"]));
    let (class_guess, method_guess) = (scores["b.py:Ledger"], scores["b.py:Ledger.add"]);
    // The class follows its members, so its link is a guess; so is the edited method's.
    assert!(
        class_guess.is_some_and(|g| g > 0.0 && g <= 1.0),
        "{scores:?}"
    );
    assert!(
        method_guess.is_some_and(|g| g > 0.0 && g < 1.0),
        "{scores:?}"
    );
    let d = diff(&r, &c1, &c2);
    assert_eq!(
        d,
        SemanticDiff {
            added: s(&["b.py"]),
            changed: vec![ChangedDef {
                address: "b.py:Ledger.add".to_string(),
                from: Some("a.py:Ledger.add".to_string()),
                kind: EventKind::BodyChanged,
                renaming: Vec::new(),
                guess: method_guess,
            }],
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
    let mut reversed: Vec<MovedDef> = forward
        .moved
        .iter()
        .map(|m| MovedDef {
            from: m.to.clone(),
            to: m.from.clone(),
            ..m.clone()
        })
        .collect();
    reversed.sort_by(|x, y| x.to.cmp(&y.to));
    assert_eq!(
        back,
        SemanticDiff {
            added: forward.removed.clone(),
            removed: forward.added.clone(),
            // Body changes read the same both ways; `c.py` gaining its member back is
            // no change of content either way; no address changed.
            changed: forward.changed.clone(),
            reordered: forward.reordered.clone(),
            moved: reversed,
            references_updated: forward.references_updated.clone(),
            formatting_only_files: forward.formatting_only_files,
            ..SemanticDiff::default()
        }
    );
    assert_eq!(
        back.moved,
        vec![
            moved("a.py:assist", "a.py:helper", None),
            moved("d.py:mover", "c.py:mover", None),
        ]
    );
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
    // The score the matcher gives the two trees, with nothing paired beforehand.
    let guess = commit_guesses(&r, (&c1, &["a.py"]), (&c3, &["a.py"]))["a.py:handle"];
    assert!(guess.is_some_and(|g| g > 0.0 && g < 1.0), "{guess:?}");
    let d = diff(&r, &c1, &c3);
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

const FOO: &str = "class Foo:\n    def one(self):\n        return self.a + 1\n\n    \
                   def two(self):\n        return self.b * 2\n";
const FOO_SWAPPED: &str = "class Foo:\n    def two(self):\n        return self.b * 2\n\n    \
                           def one(self):\n        return self.a + 1\n";
const KEEP: &str = "def keep():\n    return 0\n";

/// P1: a class renamed with its members swapped is reordered, and the rename is shown.
#[test]
fn a_renamed_reordered_class_shows_where_it_was() {
    let r = TestRepo::new();
    r.write("a.py", format!("{KEEP}\n\n{FOO}"));
    let c1 = r.commit("first");
    r.write(
        "a.py",
        format!("{KEEP}\n\n{}", FOO_SWAPPED.replace("Foo", "Bar")),
    );
    let c2 = r.commit("rename and swap");
    let d = diff(&r, &c1, &c2);
    let guess = commit_guesses(&r, (&c1, &["a.py"]), (&c2, &["a.py"]))["a.py:Bar"];
    assert_eq!(
        d,
        SemanticDiff {
            reordered: vec![ReorderedDef {
                guess,
                ..reordered("a.py:Bar", Some("a.py:Foo"))
            }],
            ..SemanticDiff::default()
        }
    );
}

/// P2: a file moved with its definitions swapped: its module is reordered, and where it
/// was is shown.
#[test]
fn a_moved_reordered_module_shows_where_it_was() {
    let f = "def f(x):\n    return x + 1\n";
    let g = "def g(y):\n    return y * 2\n";
    let r = TestRepo::new();
    r.write("a.py", format!("{f}\n\n{g}"));
    let c1 = r.commit("first");
    r.remove("a.py");
    r.write("b.py", format!("{g}\n\n{f}"));
    let c2 = r.commit("move and swap");
    let d = diff(&r, &c1, &c2);
    let guess = commit_guesses(&r, (&c1, &["a.py"]), (&c2, &["b.py"]))["b.py"];
    assert_eq!(
        d,
        SemanticDiff {
            reordered: vec![ReorderedDef {
                guess,
                ..reordered("b.py", Some("a.py"))
            }],
            ..SemanticDiff::default()
        }
    );
}

/// P8: a class moved to another file with its members swapped.
#[test]
fn a_moved_reordered_class_shows_where_it_was() {
    let r = TestRepo::new();
    r.write("a.py", format!("{KEEP}\n\n{FOO}"));
    let c1 = r.commit("first");
    r.write("a.py", KEEP);
    r.write("b.py", FOO_SWAPPED);
    let c2 = r.commit("move and swap");
    let d = diff(&r, &c1, &c2);
    let guess = commit_guesses(&r, (&c1, &["a.py"]), (&c2, &["a.py", "b.py"]))["b.py:Foo"];
    assert_eq!(
        d,
        SemanticDiff {
            added: s(&["b.py"]),
            reordered: vec![ReorderedDef {
                guess,
                ..reordered("b.py:Foo", Some("a.py:Foo"))
            }],
            ..SemanticDiff::default()
        }
    );
}

/// P3: a caller moved to another file whose call follows a rename is moved, with the
/// flag set.
#[test]
fn a_moved_caller_of_a_renamed_function_is_moved_with_references_updated() {
    let helper = "def helper(x):\n    y = x + 1\n    return y * 2\n";
    let user = "def user():\n    return helper(3)\n";
    let r = TestRepo::new();
    r.write("a.py", format!("{helper}\n\n{user}"));
    let c1 = r.commit("first");
    r.write("a.py", helper.replace("helper", "assist"));
    r.write("z.py", user.replace("helper", "assist"));
    let c2 = r.commit("rename helper, move its caller");
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            added: s(&["z.py"]),
            moved: vec![
                moved("a.py:helper", "a.py:assist", None),
                moved_updated("a.py:user", "z.py:user"),
            ],
            ..SemanticDiff::default()
        }
    );
}

/// P6: renaming `compute` to `run` also renames the method it calls; the syntax cannot
/// tell whether that is the same method, so the move is flagged.
#[test]
fn a_rename_that_also_renames_a_call_is_flagged() {
    let other = "def other():\n    return 5\n";
    let r = TestRepo::new();
    r.write(
        "a.py",
        format!("def compute(x):\n    y = x.compute()\n    return y + 1\n\n\n{other}"),
    );
    let c1 = r.commit("first");
    r.write(
        "a.py",
        format!("def run(x):\n    y = x.run()\n    return y + 1\n\n\n{other}"),
    );
    let c2 = r.commit("rename");
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            moved: vec![moved_updated("a.py:compute", "a.py:run")],
            ..SemanticDiff::default()
        }
    );
}

/// A nested class carried by its moved container, with its own members swapped, is
/// reported as reordered.
#[test]
fn a_carried_container_with_reordered_members_is_reported() {
    let outer = |inner: &str| {
        format!(
            "class Outer:\n    LIMIT = 3\n\n{}",
            inner
                .lines()
                .map(|l| if l.is_empty() {
                    String::new()
                } else {
                    format!("    {l}")
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        )
    };
    let inner = FOO.replace("Foo", "Inner");
    let swapped = FOO_SWAPPED.replace("Foo", "Inner");
    let r = TestRepo::new();
    r.write("a.py", format!("{KEEP}\n\n{}", outer(&inner)));
    let c1 = r.commit("first");
    r.write("a.py", KEEP);
    r.write("b.py", outer(&swapped));
    let c2 = r.commit("move the class, swap the inner class's members");
    let d = diff(&r, &c1, &c2);
    let scores = commit_guesses(&r, (&c1, &["a.py"]), (&c2, &["a.py", "b.py"]));
    assert_eq!(
        d,
        SemanticDiff {
            added: s(&["b.py"]),
            reordered: vec![ReorderedDef {
                guess: scores["b.py:Outer.Inner"],
                ..reordered("b.py:Outer.Inner", Some("a.py:Outer.Inner"))
            }],
            moved: vec![moved("a.py:Outer", "b.py:Outer", scores["b.py:Outer"])],
            ..SemanticDiff::default()
        }
    );
}

/// A method carried by its moved class, whose call follows a rename, is counted under
/// references updated.
#[test]
fn a_carried_definition_with_updated_references_is_counted() {
    let helper = "def helper(x):\n    y = x + 1\n    return y * 2\n";
    let svc = "class Svc:\n    def run(self):\n        return helper(self.n)\n\n    \
               def stop(self):\n        self.n = 0\n        return self.n\n";
    let r = TestRepo::new();
    r.write("a.py", format!("{helper}\n\n{svc}"));
    let c1 = r.commit("first");
    r.write("a.py", helper.replace("helper", "assist"));
    r.write("b.py", svc.replace("helper", "assist"));
    let c2 = r.commit("rename helper, move the class");
    let d = diff(&r, &c1, &c2);
    let scores = commit_guesses(&r, (&c1, &["a.py"]), (&c2, &["a.py", "b.py"]));
    assert_eq!(
        d,
        SemanticDiff {
            added: s(&["b.py"]),
            moved: vec![
                moved("a.py:helper", "a.py:assist", None),
                moved("a.py:Svc", "b.py:Svc", scores["b.py:Svc"]),
            ],
            references_updated: updated(&["b.py:Svc.run"]),
            ..SemanticDiff::default()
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
        return True

    def label(self):
        return fmt(self)
";

const FMT: &str = "\
def fmt(thing):
    text = str(thing)
    if len(text) > 20:
        text = text[:20] + \"...\"
    return text.strip()
";

/// A class renamed, moved to another file and edited in one method, in a commit that
/// also renames a function one of its other methods calls: the class is linked by its
/// members, as a guess, and so is every member that link carries.
fn guessed_class() -> (TestRepo, String, String) {
    let r = TestRepo::new();
    r.write("pkg/a.py", ALPHA);
    r.write("pkg/util.py", FMT);
    let c1 = r.commit("first");
    r.mv("pkg/a.py", "lib/b.py");
    r.write(
        "lib/b.py",
        ALPHA
            .replace("Alpha", "Beta")
            .replace("x * 2 + 1", "x * 5 - 7")
            .replace("total + helper(x)", "total - other(x, x)")
            .replace("fmt", "format_thing"),
    );
    r.write("pkg/util.py", FMT.replace("fmt", "format_thing"));
    let c2 = r.commit("rename, move and edit the class; rename fmt");
    (r, c1, c2)
}

/// A method whose only change is a reference to something renamed is under
/// `references_updated` with the score of the guess its pairing rests on.
#[test]
fn a_guessed_pair_under_references_updated_carries_its_score() {
    let (r, c1, c2) = guessed_class();
    let scores = commit_guesses(
        &r,
        (&c1, &["pkg/a.py", "pkg/util.py"]),
        (&c2, &["lib/b.py", "pkg/util.py"]),
    );
    let label = scores["lib/b.py:Beta.label"];
    assert!(label.is_some_and(|g| g > 0.0 && g < 1.0), "{scores:?}");
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            changed: vec![ChangedDef {
                address: "lib/b.py:Beta.one".to_string(),
                from: Some("pkg/a.py:Alpha.one".to_string()),
                kind: EventKind::BodyChanged,
                renaming: Vec::new(),
                guess: scores["lib/b.py:Beta.one"],
            }],
            moved: vec![
                moved("pkg/a.py", "lib/b.py", scores["lib/b.py"]),
                moved("pkg/a.py:Alpha", "lib/b.py:Beta", scores["lib/b.py:Beta"]),
                moved("pkg/util.py:fmt", "pkg/util.py:format_thing", None),
            ],
            references_updated: vec![UpdatedDef {
                address: "lib/b.py:Beta.label".to_string(),
                guess: label,
            }],
            ..SemanticDiff::default()
        }
    );
}

/// The two properties of the diff (see `common::diff_is_complete`), on the scripted
/// histories of this file, in both directions.
#[test]
fn the_scripted_histories_keep_the_diff_properties() {
    let method_renamed = |two_commits: bool, class_too: bool| {
        let r = TestRepo::new();
        r.write("pkg/shop.py", SHOP);
        let c1 = r.commit("first");
        r.mv("pkg/shop.py", "pkg/store.py");
        if two_commits {
            r.commit("move the file");
        }
        let mut text = SHOP.replace("compute", "calculate");
        if class_too {
            text = text.replace("Shop", "Store");
        }
        r.write("pkg/store.py", text);
        let c2 = r.commit("rename");
        (r, c1, c2)
    };
    let histories = [
        every_category(),
        branches(),
        guessed_class(),
        method_renamed(false, false),
        method_renamed(true, false),
        method_renamed(false, true),
    ];
    for (n, (r, a, b)) in histories.iter().enumerate() {
        let repo = Repo::discover(r.path()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let mut store = open_store(&dir);
        let (a, b) = (id(&repo, a), id(&repo, b));
        for (from, to) in [(&a, &b), (&b, &a)] {
            index_history(
                &repo,
                &mut store,
                &[from.clone(), to.clone()],
                &Options::default(),
            )
            .unwrap();
            if let Err(e) =
                common::diff_is_complete(&repo, &mut store, from, to, &Options::default())
            {
                panic!("history {n}: {e}");
            }
        }
    }
}

// ---- event precision ----

#[test]
fn a_file_that_gains_a_function_is_not_listed_as_changed() {
    let r = TestRepo::new();
    r.write("a.py", STAYS);
    let c1 = r.commit("first");
    r.write(
        "a.py",
        format!("{STAYS}\n\ndef extra(n):\n    return n * 7\n"),
    );
    let c2 = r.commit("add a function");
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            added: s(&["a.py:extra"]),
            ..SemanticDiff::default()
        }
    );
}

#[test]
fn a_guessed_rename_does_not_hide_a_reference_change() {
    let old = "def total(obj):\n    s = obj.a + obj.b\n    s += obj.tax\n    return s * 2\n\n\n\
               def show(obj):\n    print(obj.total)\n";
    let new = "def net_total(obj):\n    s = obj.a + obj.b\n    s += obj.tax\n    return s * 2 - obj.c\n\n\n\
               def show(obj):\n    print(obj.net_total)\n";
    let r = TestRepo::new();
    r.write("a.py", old);
    let c1 = r.commit("first");
    r.write("a.py", new);
    let c2 = r.commit("rename and edit total");
    let guess = commit_guesses(&r, (&c1, &["a.py"]), (&c2, &["a.py"]))["a.py:net_total"];
    assert!(guess.is_some(), "the rename must be a guess");
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            changed: vec![
                ChangedDef {
                    address: "a.py:net_total".to_string(),
                    from: Some("a.py:total".to_string()),
                    kind: EventKind::BodyChanged,
                    renaming: Vec::new(),
                    guess,
                },
                ChangedDef {
                    address: "a.py:show".to_string(),
                    from: None,
                    kind: EventKind::IdentifiersChanged,
                    renaming: vec![("total".to_string(), "net_total".to_string())],
                    guess: None,
                },
            ],
            ..SemanticDiff::default()
        }
    );
}

#[test]
fn a_moved_class_that_gained_a_method_is_moved_and_not_flagged() {
    let r = TestRepo::new();
    r.write("a.py", format!("{STAYS}\n\n{LEDGER}"));
    let c1 = r.commit("first");
    r.write("a.py", STAYS);
    r.write(
        "b.py",
        format!("{LEDGER}\n    def clear(self):\n        self.entries = []\n"),
    );
    let c2 = r.commit("move the class, add a method");
    let guess = commit_guesses(&r, (&c1, &["a.py"]), (&c2, &["a.py", "b.py"]))["b.py:Ledger"];
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            added: s(&["b.py", "b.py:Ledger.clear"]),
            moved: vec![moved("a.py:Ledger", "b.py:Ledger", guess)],
            ..SemanticDiff::default()
        }
    );
}

#[test]
fn a_statement_moved_across_a_function_is_listed_as_changed() {
    let old = "import registry\ndef first(): return registry.lookup(\"first\") + 1\ndef second(): return registry.lookup(\"second\") + 2\nregistry.register(second)\ndef third(): return registry.lookup(\"third\") + 3\n";
    let new = "import registry\ndef first(): return registry.lookup(\"first\") + 1\nregistry.register(second)\ndef second(): return registry.lookup(\"second\") + 2\ndef third(): return registry.lookup(\"third\") + 3\n";
    let r = TestRepo::new();
    r.write("a.py", old);
    let c1 = r.commit("first");
    r.write("a.py", new);
    let c2 = r.commit("move the registration");
    assert_eq!(
        diff(&r, &c1, &c2),
        SemanticDiff {
            changed: vec![body_changed("a.py")],
            formatting_only_files: 0,
            ..SemanticDiff::default()
        }
    );
}

const THREE: &str = "\
def edited():
    return 1


def untouched():
    return 2


def old_name(x):
    total = x * 3
    return total + 4
";

/// `THREE` with `edited` edited and `old_name` renamed.
fn three_edited() -> (TestRepo, String, String) {
    let r = TestRepo::new();
    r.write("a.py", THREE);
    let c1 = r.commit("first");
    r.write(
        "a.py",
        THREE
            .replace("return 1", "return 5")
            .replace("old_name", "new_name"),
    );
    let c2 = r.commit("edit one, rename one");
    (r, c1, c2)
}

fn paired(from: &str, to: &str, changed: bool) -> PairedDef {
    PairedDef {
        from: from.to_string(),
        to: to.to_string(),
        guess: None,
        changed,
        members_changed: false,
    }
}

#[test]
fn pairs_list_every_continuing_definition() {
    let (r, c1, c2) = three_edited();
    let d = full_diff(&r, &c1, &c2);
    let functions: Vec<PairedDef> = d.pairs.iter().filter(|p| p.to != "a.py").cloned().collect();
    assert_eq!(
        functions,
        vec![
            paired("a.py:edited", "a.py:edited", true),
            paired("a.py:old_name", "a.py:new_name", false),
            paired("a.py:untouched", "a.py:untouched", false),
        ]
    );
    // The module continues too.
    assert!(
        d.pairs.contains(&paired("a.py", "a.py", false)),
        "{:?}",
        d.pairs
    );
}

#[test]
fn a_pair_that_gained_or_lost_members_says_so() {
    let (r, c1, c2) = every_category();
    let d = full_diff(&r, &c1, &c2);
    // `c.py` lost `mover`; `a.py` replaced `gone` by `fresh` in its place, which leaves
    // its text as it was.
    let members_changed: Vec<&str> = d
        .pairs
        .iter()
        .filter(|p| p.members_changed)
        .map(|p| p.to.as_str())
        .collect();
    assert_eq!(members_changed, ["c.py"]);
}

#[test]
fn renames_are_the_sure_ones() {
    let (r, c1, c2) = three_edited();
    let d = full_diff(&r, &c1, &c2);
    assert_eq!(
        d.renames.names.get("old_name").map(String::as_str),
        Some("new_name"),
        "{:?}",
        d.renames
    );
    // The class is linked by a guess, which supplies no rename; the function beside it
    // is renamed with certainty.
    let (r, c1, c2) = guessed_class();
    let d = full_diff(&r, &c1, &c2);
    assert_eq!(
        d.renames.names.get("fmt").map(String::as_str),
        Some("format_thing"),
        "{:?}",
        d.renames
    );
    assert!(!d.renames.names.contains_key("Alpha"), "{:?}", d.renames);
    // Its pair carries the guess.
    let beta = d.pairs.iter().find(|p| p.to == "lib/b.py:Beta").unwrap();
    assert_eq!(beta.from, "pkg/a.py:Alpha");
    assert!(beta.guess.is_some_and(|g| g > 0.0 && g < 1.0), "{beta:?}");
}

#[test]
fn the_lists_are_what_they_were() {
    let (r, c1, c2) = every_category();
    let d = full_diff(&r, &c1, &c2);
    assert!(!d.pairs.is_empty());
    assert_eq!(
        SemanticDiff {
            pairs: Vec::new(),
            renames: Renames::default(),
            ..d
        },
        every_category_expected()
    );
}
