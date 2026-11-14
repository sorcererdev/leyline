use montjoie_history::{Error, Repo};
use montjoie_testkit::TestRepo;

#[test]
fn commit_ids_are_reproducible() {
    let make = || {
        let r = TestRepo::new();
        r.write("a.py", "def f(): pass\n");
        r.commit("one");
        r.write("b.py", "x = 1\n");
        r.commit("two")
    };
    assert_eq!(make(), make());
}

#[cfg(unix)]
#[test]
fn files_at_lists_regular_files_sorted() {
    let r = TestRepo::new();
    r.write("b.py", "def b(): pass\n");
    r.write("a/z.py", "z = 1\n");
    r.write("a/y.txt", "hello");
    std::os::unix::fs::symlink("b.py", r.path().join("link.py")).unwrap();
    let id = r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    let listing = repo.files_at(&repo.resolve(&id).unwrap()).unwrap();
    let paths: Vec<&str> = listing.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a/y.txt", "a/z.py", "b.py"]);
    let sizes: Vec<u64> = listing.files.iter().map(|f| f.size).collect();
    assert_eq!(sizes, [5, 6, 14]);
    assert_eq!(listing.skipped_non_utf8, 0);
}

#[test]
fn resolve_accepts_head_branch_and_abbreviated_ids() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    let id = r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    assert_eq!(repo.resolve("HEAD").unwrap().0, id);
    assert_eq!(repo.resolve("main").unwrap().0, id);
    assert_eq!(repo.resolve(&id[..8]).unwrap().0, id);
}

#[test]
fn read_blob_returns_the_committed_bytes() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    let id = r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    let listing = repo.files_at(&repo.resolve(&id).unwrap()).unwrap();
    assert_eq!(repo.read_blob(&listing.files[0].blob).unwrap(), b"x = 1\n");
}

// Review Focus 2
#[test]
fn outside_a_repository_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let err = Repo::discover(dir.path()).err().unwrap();
    assert!(matches!(err, Error::NotARepository(_)), "{err:?}");
}

#[test]
fn a_repository_with_no_commits_is_an_error() {
    let r = TestRepo::new();
    let repo = Repo::discover(r.path()).unwrap();
    let err = repo.resolve("HEAD").unwrap_err();
    assert!(matches!(err, Error::EmptyRepository), "{err:?}");
}

#[test]
fn an_unknown_revision_is_an_error() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    let err = repo.resolve("nope").unwrap_err();
    assert!(matches!(err, Error::UnknownRevision(_)), "{err:?}");
}

#[test]
fn a_linked_worktree_shares_the_store_path() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    r.commit("c");
    let holder = tempfile::tempdir().unwrap();
    let wt = holder.path().join("wt");
    r.git(&["worktree", "add", wt.to_str().unwrap()]);
    let main = Repo::discover(r.path()).unwrap().default_store_path();
    let linked = Repo::discover(&wt).unwrap().default_store_path();
    assert_eq!(main, linked);
}

#[test]
fn resolve_succeeds_on_another_branch_when_head_is_unborn() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    let id = r.commit("c");
    r.git(&["checkout", "--quiet", "--orphan", "fresh"]);
    let repo = Repo::discover(r.path()).unwrap();
    assert_eq!(repo.resolve("main").unwrap().0, id);
    let err = repo.resolve("HEAD").unwrap_err();
    assert!(matches!(err, Error::EmptyRepository), "{err:?}");
}

#[test]
fn a_tree_containing_a_submodule_lists_the_other_files() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    r.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000,1111111111111111111111111111111111111111,sub",
    ]);
    let id = r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    let listing = repo.files_at(&repo.resolve(&id).unwrap()).unwrap();
    let paths: Vec<&str> = listing.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.py"]);
}

#[test]
fn a_bare_repository_can_be_read() {
    let r = TestRepo::new();
    r.write("a.py", "def f():\n    return 1\n");
    r.commit("c");
    let holder = tempfile::tempdir().unwrap();
    let bare = holder.path().join("bare.git");
    r.git(&["clone", "--quiet", "--bare", ".", bare.to_str().unwrap()]);
    let repo = Repo::discover(&bare).unwrap();
    let commit = repo.resolve("HEAD").unwrap();
    let listing = repo.files_at(&commit).unwrap();
    assert_eq!(listing.files.len(), 1);
    assert!(
        repo.default_store_path()
            .starts_with(bare.canonicalize().unwrap())
    );
}

#[test]
fn a_very_deep_tree_does_not_overflow_the_stack() {
    let r = TestRepo::new();
    r.write("blob.txt", "x = 1\n");
    let blob = r.git(&["hash-object", "-w", "blob.txt"]);
    let path = format!("{}f.py", "d/".repeat(2000));
    r.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        &format!("100644,{blob},{path}"),
    ]);
    let tree = r.git(&["write-tree"]);
    let commit = r.git(&["commit-tree", &tree, "-m", "deep"]);
    r.git(&["update-ref", "refs/heads/main", &commit]);
    let repo_path = r.path().to_path_buf();
    std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(move || {
            let repo = Repo::discover(&repo_path).unwrap();
            let listing = repo.files_at(&repo.resolve("main").unwrap()).unwrap();
            assert_eq!(listing.files.len(), 1);
            assert_eq!(listing.files[0].path, path);
        })
        .unwrap()
        .join()
        .unwrap();
}
