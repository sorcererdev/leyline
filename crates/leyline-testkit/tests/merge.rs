use sorcerer_leyline_testkit::TestRepo;

fn two_branches() -> TestRepo {
    let r = TestRepo::new();
    r.write("f.txt", "base\n");
    r.commit("base");
    r.branch("feat");
    r.write("f.txt", "feat\n");
    r.commit("feat");
    r.switch("main");
    r.write("f.txt", "main\n");
    r.commit("main");
    r
}

#[test]
#[should_panic(expected = "no merge")]
fn merging_a_branch_that_does_not_exist_panics() {
    let r = two_branches();
    r.merge_resolved(&["feta"], "oops", |_| {});
}

#[test]
#[should_panic(expected = "no merge")]
fn merging_a_branch_already_merged_panics() {
    let r = TestRepo::new();
    r.write("a.txt", "a");
    r.commit("a");
    r.branch("old");
    r.switch("main");
    r.write("b.txt", "b");
    r.commit("b");
    // `old` is an ancestor of main: there is nothing to merge.
    r.merge("old", "nothing");
}

#[test]
fn a_conflict_resolved_by_the_closure_is_a_two_parent_merge() {
    let r = two_branches();
    let m = r.merge_resolved(&["feat"], "resolve", |r| {
        r.write("f.txt", "resolved\n");
    });
    assert_eq!(
        r.git(&["rev-list", "--parents", "-n1", &m])
            .split(' ')
            .count(),
        3
    );
    assert_eq!(r.git(&["show", &format!("{m}:f.txt")]), "resolved");
}
