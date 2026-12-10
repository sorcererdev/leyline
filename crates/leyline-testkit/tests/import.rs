use sorcerer_leyline_testkit::{Snapshot, TestRepo};

fn snapshot(parents: &[usize], files: &[(&str, &str)]) -> Snapshot {
    Snapshot {
        parents: parents.to_vec(),
        files: files
            .iter()
            .map(|(p, c)| (p.to_string(), c.to_string()))
            .collect(),
    }
}

#[test]
fn an_imported_history_has_the_given_trees_and_parents() {
    let r = TestRepo::new();
    let ids = r.import(&[
        snapshot(&[], &[("a.txt", "base\n"), ("dir/b.txt", "b\n")]),
        snapshot(&[0], &[("a.txt", "one\n"), ("dir/b.txt", "b\n")]),
        snapshot(&[0], &[("a.txt", "base\n")]),
        // A merge whose tree is neither parent's; its first parent is commit 2.
        snapshot(&[2, 1], &[("a.txt", "merged\n"), ("c.txt", "")]),
        // A second root.
        snapshot(&[], &[("z.txt", "z\n")]),
    ]);
    assert_eq!(ids.len(), 5);
    let parents = |n: usize| -> Vec<String> {
        r.git(&["rev-list", "--parents", "-n1", &ids[n]])
            .split(' ')
            .skip(1)
            .map(str::to_string)
            .collect()
    };
    assert!(parents(0).is_empty());
    assert_eq!(parents(1), [ids[0].clone()]);
    assert_eq!(parents(3), [ids[2].clone(), ids[1].clone()]);
    assert!(parents(4).is_empty());
    let files = |n: usize| r.git(&["ls-tree", "-r", "--name-only", &ids[n]]);
    assert_eq!(files(0), "a.txt\ndir/b.txt");
    assert_eq!(files(2), "a.txt");
    assert_eq!(files(3), "a.txt\nc.txt");
    assert_eq!(r.git(&["show", &format!("{}:a.txt", ids[3])]), "merged");
    assert_eq!(r.git(&["rev-parse", "imported"]), ids[4]);
    // One hour per commit, from 2026-01-01T00:00:00Z.
    assert_eq!(
        r.git(&["show", "-s", "--format=%at", &ids[1]]),
        "1767229200"
    );
}

#[test]
fn the_ids_depend_on_the_history_alone() {
    let history = || {
        [
            snapshot(&[], &[("a.txt", "base\n")]),
            snapshot(&[0], &[("a.txt", "one\n")]),
        ]
    };
    let other = [snapshot(&[], &[("b.txt", "b\n")])];
    let alone = TestRepo::new().import(&history());
    // After other commits, a second time, and beside another history in one run.
    let r = TestRepo::new();
    r.write("x.txt", "x");
    r.commit("x");
    assert_eq!(r.import(&history()), alone);
    assert_eq!(r.import(&history()), alone);
    let both = r.import_all(&[&other, &history()]);
    assert_eq!(both[1], alone);
    assert_eq!(both[0].len(), 1);
    assert_eq!(r.git(&["ls-tree", "--name-only", &both[0][0]]), "b.txt");
    assert_eq!(r.git(&["rev-list", "--count", &both[1][1]]), "2");
}
