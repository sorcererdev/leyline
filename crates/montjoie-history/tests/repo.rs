use montjoie_history::{BlobId, Error, Repo};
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
    let _: &BlobId = &listing.files[0].blob;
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
    let wt = r.path().parent().unwrap().join(format!(
        "wt-{}",
        r.path().file_name().unwrap().to_string_lossy()
    ));
    r.git(&["worktree", "add", wt.to_str().unwrap()]);
    let main = Repo::discover(r.path()).unwrap().default_store_path();
    let linked = Repo::discover(&wt).unwrap().default_store_path();
    std::fs::remove_dir_all(&wt).unwrap();
    assert_eq!(main, linked);
}
