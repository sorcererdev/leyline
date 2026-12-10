use std::collections::HashMap;

use sorcerer_leyline_history::{Change, CommitId, Repo, tree_reads_on_this_thread};
use sorcerer_leyline_testkit::TestRepo;

fn id(repo: &Repo, hex: &str) -> CommitId {
    repo.resolve(hex).unwrap()
}

fn paths(changes: &[Change]) -> Vec<(&str, bool, bool)> {
    changes
        .iter()
        .map(|c| (c.path.as_str(), c.old.is_some(), c.new.is_some()))
        .collect()
}

/// main: a - b - m (merge of f), f: a - c - d.
fn branchy() -> (TestRepo, String, String) {
    let r = TestRepo::new();
    r.write("a.txt", "a");
    r.commit("a");
    r.branch("feat");
    r.write("c.txt", "c");
    r.commit("c");
    r.write("d.txt", "d");
    let d = r.commit("d");
    r.switch("main");
    r.write("b.txt", "b");
    r.commit("b");
    let m = r.merge("feat", "merge");
    (r, d, m)
}

#[test]
fn walk_is_parents_first_and_deterministic() {
    let (r, d, m) = branchy();
    let repo = Repo::discover(r.path()).unwrap();
    let (tm, td) = (id(&repo, &m), id(&repo, &d));
    let order = repo.walk(std::slice::from_ref(&tm)).unwrap();
    assert_eq!(order.len(), 5);
    let pos: HashMap<_, _> = order.iter().enumerate().map(|(i, c)| (&c.id, i)).collect();
    for c in &order {
        for p in &c.parents {
            assert!(pos[p] < pos[&c.id], "parent after child");
        }
        assert!(!c.missing_parents);
    }
    let again = repo.walk(std::slice::from_ref(&tm)).unwrap();
    let ids = |v: &[sorcerer_leyline_history::CommitInfo]| {
        v.iter().map(|c| c.id.clone()).collect::<Vec<_>>()
    };
    assert_eq!(ids(&order), ids(&again));
    let ab = repo.walk(&[tm.clone(), td.clone()]).unwrap();
    let ba = repo.walk(&[td, tm]).unwrap();
    assert_eq!(ids(&ab), ids(&ba));
    assert_eq!(ids(&ab), ids(&order));
    // Author times are the fixed, advancing dates.
    assert_eq!(order[0].author_time, 1_767_225_600);
}

#[test]
fn walk_covers_every_tip_once() {
    let (r, d, m) = branchy();
    let repo = Repo::discover(r.path()).unwrap();
    let both = repo
        .walk(&[id(&repo, &d), id(&repo, &m), id(&repo, &d)])
        .unwrap();
    assert_eq!(both.len(), 5);
    let mut seen: Vec<_> = both.iter().map(|c| c.id.clone()).collect();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 5);
}

#[test]
fn changed_paths_lists_adds_edits_and_deletes() {
    let r = TestRepo::new();
    r.write("keep.txt", "k");
    r.write("edit.txt", "1");
    r.write("dir/gone.txt", "g");
    let c1 = r.commit("one");
    r.write("edit.txt", "2");
    r.write("dir/sub/new.txt", "n");
    r.remove("dir/gone.txt");
    let c2 = r.commit("two");
    let repo = Repo::discover(r.path()).unwrap();
    let ch = repo
        .changed_paths(Some(&id(&repo, &c1)), &id(&repo, &c2))
        .unwrap();
    assert_eq!(
        paths(&ch),
        vec![
            ("dir/gone.txt", true, false),
            ("dir/sub/new.txt", false, true),
            ("edit.txt", true, true),
        ]
    );
    assert_ne!(ch[2].old, ch[2].new);
}

#[test]
fn changed_paths_skips_unchanged_subtrees() {
    let r = TestRepo::new();
    for d in 0..40 {
        for f in 0..50 {
            r.write(&format!("d{d:02}/f{f:02}.txt"), format!("{d} {f}"));
        }
    }
    let c1 = r.commit("many");
    r.write("d17/f33.txt", "edited");
    let c2 = r.commit("edit");
    let repo = Repo::discover(r.path()).unwrap();
    let (a, b) = (id(&repo, &c1), id(&repo, &c2));
    let before = tree_reads_on_this_thread();
    let ch = repo.changed_paths(Some(&a), &b).unwrap();
    let reads = tree_reads_on_this_thread() - before;
    assert_eq!(paths(&ch), vec![("d17/f33.txt", true, true)]);
    // Both roots and both versions of d17: nothing else is opened.
    assert_eq!(reads, 4, "tree reads for 2,000 files");
}

#[cfg(unix)]
#[test]
fn a_mode_change_or_submodule_bump_is_not_a_change() {
    let r = TestRepo::new();
    r.write("run.sh", "echo hi\n");
    r.git(&["add", "-A"]);
    let sub1 = "1".repeat(40);
    let sub2 = "2".repeat(40);
    r.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("160000,{sub1},vendor/lib"),
    ]);
    let c1 = r.commit_index("one");
    r.git(&["update-index", "--chmod=+x", "run.sh"]);
    r.git(&[
        "update-index",
        "--cacheinfo",
        &format!("160000,{sub2},vendor/lib"),
    ]);
    let c2 = r.commit_index("two");
    let repo = Repo::discover(r.path()).unwrap();
    let ch = repo
        .changed_paths(Some(&id(&repo, &c1)), &id(&repo, &c2))
        .unwrap();
    assert!(ch.is_empty(), "{:?}", paths(&ch));
    // A regular file replaced by a symlink is a delete of the file.
    r.git(&["rm", "--quiet", "--cached", "run.sh"]);
    let blob = r.git(&["hash-object", "-w", "--stdin"]); // empty stdin: a blob for the target
    r.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("120000,{blob},run.sh"),
    ]);
    let c3 = r.commit_index("three");
    let ch = repo
        .changed_paths(Some(&id(&repo, &c2)), &id(&repo, &c3))
        .unwrap();
    assert_eq!(paths(&ch), vec![("run.sh", true, false)]);
}

#[test]
fn a_root_commit_adds_everything() {
    let r = TestRepo::new();
    r.write("a.txt", "a");
    r.write("x/y/z.txt", "z");
    let c = r.commit("root");
    let repo = Repo::discover(r.path()).unwrap();
    let ch = repo.changed_paths(None, &id(&repo, &c)).unwrap();
    assert_eq!(
        paths(&ch),
        vec![("a.txt", false, true), ("x/y/z.txt", false, true)]
    );
    let w = repo.walk(&[id(&repo, &c)]).unwrap();
    assert_eq!(w.len(), 1);
    assert!(w[0].parents.is_empty() && !w[0].missing_parents);
}

#[test]
fn blob_at_finds_a_nested_file_and_misses_a_directory() {
    let r = TestRepo::new();
    r.write("a/b/c.txt", "c");
    let c = r.commit("one");
    let repo = Repo::discover(r.path()).unwrap();
    let c = id(&repo, &c);
    let got = repo.blob_at(&c, "a/b/c.txt").unwrap().unwrap();
    assert_eq!(repo.read_blob(&got).unwrap(), b"c");
    assert_eq!(repo.blob_at(&c, "a/b").unwrap(), None);
    assert_eq!(repo.blob_at(&c, "a/b/c.txt/x").unwrap(), None);
    assert_eq!(repo.blob_at(&c, "nope").unwrap(), None);
    assert_eq!(repo.blob_at(&c, "").unwrap(), None);
}

#[test]
fn a_shallow_clone_ends_at_its_boundary() {
    let r = TestRepo::new();
    for n in 0..4 {
        r.write("f.txt", n.to_string());
        r.commit(&format!("c{n}"));
    }
    let dest = tempfile::tempdir().unwrap();
    let clone = dest.path().join("clone");
    r.git(&[
        "clone",
        "--quiet",
        "--depth",
        "2",
        &format!("file://{}", r.path().display()),
        clone.to_str().unwrap(),
    ]);
    let repo = Repo::discover(&clone).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    let w = repo.walk(&[head]).unwrap();
    assert_eq!(w.len(), 2);
    assert!(!w[1].missing_parents);
    assert!(w[0].missing_parents && w[0].parents.is_empty());
    // The boundary commit's tree is still readable, as a root.
    assert_eq!(repo.changed_paths(None, &w[0].id).unwrap().len(), 1);
}

#[test]
fn an_octopus_merge_has_three_parents() {
    let r = TestRepo::new();
    r.write("a.txt", "a");
    r.commit("a");
    r.branch("b1");
    r.write("b1.txt", "1");
    r.commit("b1");
    r.switch("main");
    r.branch("b2");
    r.write("b2.txt", "2");
    r.commit("b2");
    r.switch("main");
    r.write("m.txt", "m");
    r.commit("m");
    let m = r.merge_resolved(&["b1", "b2"], "octopus", |_| {});
    let repo = Repo::discover(r.path()).unwrap();
    let w = repo.walk(&[id(&repo, &m)]).unwrap();
    assert_eq!(w.len(), 5);
    assert_eq!(w.last().unwrap().parents.len(), 3);
}

#[test]
fn several_roots_and_an_empty_tree_are_walked() {
    let r = TestRepo::new();
    r.write("a.txt", "a");
    let a = r.commit("a");
    r.orphan("other");
    r.write("o.txt", "o");
    let o = r.commit("o");
    let repo = Repo::discover(r.path()).unwrap();
    let w = repo.walk(&[id(&repo, &a), id(&repo, &o)]).unwrap();
    assert_eq!(w.len(), 2);
    assert!(w.iter().all(|c| c.parents.is_empty()));
    r.orphan("empty");
    let e = r.commit("empty");
    let e = id(&repo, &e);
    assert!(repo.changed_paths(None, &e).unwrap().is_empty());
    assert!(
        repo.changed_paths(Some(&id(&repo, &a)), &e)
            .unwrap()
            .iter()
            .all(|c| c.new.is_none())
    );
}

#[test]
fn a_diamond_with_unequal_path_lengths_is_parents_first() {
    let r = TestRepo::new();
    r.write("r.txt", "r");
    r.commit("root");
    r.branch("left");
    r.write("b.txt", "b");
    r.commit("b");
    r.write("a.txt", "a");
    r.commit("a");
    r.switch("main");
    r.write("c.txt", "c");
    r.commit("c");
    let tip = r.merge("left", "tip");
    let repo = Repo::discover(r.path()).unwrap();
    let w = repo.walk(&[id(&repo, &tip)]).unwrap();
    assert_eq!(w.len(), 5);
    let pos: HashMap<_, _> = w.iter().enumerate().map(|(i, c)| (&c.id, i)).collect();
    for c in &w {
        for p in &c.parents {
            assert!(pos[p] < pos[&c.id]);
        }
    }
    assert_eq!(w.last().unwrap().id, id(&repo, &tip));
}

#[test]
fn commits_ready_together_come_in_raw_id_order() {
    let r = TestRepo::new();
    r.write("r.txt", "r");
    let root = r.commit("root");
    let mut tips = Vec::new();
    for n in 0..6 {
        r.switch("main");
        r.branch(&format!("b{n}"));
        r.write(&format!("{n}.txt"), "x");
        tips.push(r.commit(&format!("b{n}")));
    }
    r.switch("main");
    let names: Vec<String> = (0..6).map(|n| format!("b{n}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let m = r.merge_resolved(&refs, "octopus", |_| {});
    let repo = Repo::discover(r.path()).unwrap();
    let w = repo.walk(&[id(&repo, &m)]).unwrap();
    let got: Vec<CommitId> = w.iter().map(|c| c.id.clone()).collect();
    let mut siblings: Vec<CommitId> = tips.iter().map(|t| id(&repo, t)).collect();
    siblings.sort_by(|a, b| a.0.0.cmp(&b.0.0));
    let mut expected = vec![id(&repo, &root)];
    expected.extend(siblings);
    expected.push(id(&repo, &m));
    assert_eq!(got, expected);
}

#[cfg(unix)]
#[test]
fn one_missing_and_one_present_parent() {
    let r = TestRepo::new();
    r.write("a.txt", "a");
    r.commit("a");
    r.branch("feat");
    r.write("c.txt", "c");
    let c = r.commit("c");
    r.switch("main");
    r.write("b.txt", "b");
    r.commit("b");
    let m = r.merge("feat", "merge");
    // Delete the loose object of `c`, as a partial copy of the history would lack it.
    let obj = r.path().join(".git/objects").join(&c[..2]).join(&c[2..]);
    std::fs::remove_file(&obj).expect("c is a loose object");
    let repo = Repo::discover(r.path()).unwrap();
    let w = repo.walk(&[id(&repo, &m)]).unwrap();
    assert_eq!(w.len(), 3);
    let tip = w.last().unwrap();
    assert!(tip.missing_parents);
    assert_eq!(tip.parents.len(), 1);
    assert!(w.iter().filter(|c| c.missing_parents).count() == 1);
}

fn two_commits(
    before: impl FnOnce(&TestRepo),
    after: impl FnOnce(&TestRepo),
) -> (TestRepo, CommitId, CommitId) {
    let r = TestRepo::new();
    before(&r);
    let c1 = r.commit("one");
    after(&r);
    let c2 = r.commit("two");
    let repo = Repo::discover(r.path()).unwrap();
    let (a, b) = (id(&repo, &c1), id(&repo, &c2));
    (r, a, b)
}

#[test]
fn a_file_replaced_by_a_directory_and_back() {
    let (r, a, b) = two_commits(
        |r| {
            r.write("x", "file");
        },
        |r| {
            r.remove("x");
            r.write("x/y.txt", "y");
        },
    );
    let repo = Repo::discover(r.path()).unwrap();
    let ch = repo.changed_paths(Some(&a), &b).unwrap();
    assert_eq!(
        paths(&ch),
        vec![("x", true, false), ("x/y.txt", false, true)]
    );
    let back = repo.changed_paths(Some(&b), &a).unwrap();
    assert_eq!(
        paths(&back),
        vec![("x", false, true), ("x/y.txt", true, false)]
    );
}

#[test]
fn a_renamed_directory_is_deletes_plus_adds() {
    let (r, a, b) = two_commits(
        |r| {
            r.write("old/one.txt", "1");
            r.write("old/deep/two.txt", "2");
            r.write("keep.txt", "k");
        },
        |r| {
            r.mv("old", "new");
        },
    );
    let repo = Repo::discover(r.path()).unwrap();
    let ch = repo.changed_paths(Some(&a), &b).unwrap();
    assert_eq!(
        paths(&ch),
        vec![
            ("new/deep/two.txt", false, true),
            ("new/one.txt", false, true),
            ("old/deep/two.txt", true, false),
            ("old/one.txt", true, false),
        ]
    );
}

#[test]
fn a_file_beside_a_directory_of_the_same_prefix_sorts_by_path() {
    // Git orders a tree's entries `a.b`, then the directory `a` (compared as `a/`), and
    // the paths `a.b` and `a/c` sort the same way: the result is in path order.
    let (r, a, b) = two_commits(
        |r| {
            r.write("a.b", "1");
            r.write("a/c", "1");
        },
        |r| {
            r.write("a.b", "2");
            r.write("a/c", "2");
        },
    );
    let repo = Repo::discover(r.path()).unwrap();
    let ch = repo.changed_paths(Some(&a), &b).unwrap();
    assert_eq!(paths(&ch), vec![("a.b", true, true), ("a/c", true, true)]);
}

/// A commit object written by hand, with these author and committer lines as given;
/// returns its id. The index must hold the tree to commit.
fn raw_commit(r: &TestRepo, parent: &str, author: &str, committer: &str) -> String {
    let tree = r.git(&["write-tree"]);
    let text = format!("tree {tree}\nparent {parent}\n{author}\n{committer}\n\nwritten by hand\n");
    // Inside `.git`, so that it is no file of the working tree.
    r.write(".git/raw-commit", text);
    r.git(&[
        "hash-object",
        "-t",
        "commit",
        "-w",
        "--literally",
        ".git/raw-commit",
    ])
}

/// The author time is only displayed. A commit whose author line cannot be read is
/// walked with its committer's time, and with 0 when that cannot be read either: one
/// such commit does not fail every command that walks history.
#[test]
fn a_malformed_author_line_does_not_fail_the_walk() {
    let good = "Test <test@example.invalid> 1767232800 +0000";
    let r = TestRepo::new();
    r.write("a.py", "def f():\n    return 1\n");
    let c1 = r.commit("c1");
    r.write("a.py", "def f():\n    return 2\n");
    r.git(&["add", "-A"]);
    let c2 = raw_commit(
        &r,
        &c1,
        "author Broken Author",
        &format!("committer {good}"),
    );
    r.write("a.py", "def f():\n    return 3\n");
    r.git(&["add", "-A"]);
    let c3 = raw_commit(&r, &c2, "author Broken Author", "committer Nobody");
    r.write("a.py", "def f():\n    return 4\n");
    r.git(&["add", "-A"]);
    // A time that is not a number, on a line that is otherwise well formed.
    let c4 = raw_commit(
        &r,
        &c3,
        "author Test <test@example.invalid> soon +0000",
        &format!("committer {good}"),
    );
    r.write("a.py", "def f():\n    return 5\n");
    r.git(&["add", "-A"]);
    let c5 = raw_commit(
        &r,
        &c4,
        &format!("author {good}"),
        &format!("committer {good}"),
    );
    let repo = Repo::discover(r.path()).unwrap();
    let order = repo.walk(&[id(&repo, &c5)]).unwrap();
    let times: Vec<i64> = order.iter().map(|c| c.author_time).collect();
    assert_eq!(
        times,
        [
            1_767_225_600,
            1_767_232_800,
            0,
            1_767_232_800,
            1_767_232_800
        ]
    );
    assert_eq!(order.len(), 5);
    assert!(order.iter().all(|c| !c.missing_parents));
    assert_eq!(order[4].parents, [id(&repo, &c4)]);
}
