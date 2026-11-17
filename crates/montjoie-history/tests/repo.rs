use montjoie_history::{Error, IgnoreSet, Repo};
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
    let listing = repo
        .files_at(&repo.resolve(&id).unwrap(), &IgnoreSet::empty())
        .unwrap();
    let paths: Vec<&str> = listing.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a/y.txt", "a/z.py", "b.py"]);
    let sizes: Vec<u64> = listing.files.iter().map(|f| f.size).collect();
    assert_eq!(sizes, [5, 6, 14]);
    assert_eq!(listing.skipped_non_utf8, 0);
    assert_eq!(listing.skipped_symlinks, 1);
    assert_eq!(listing.skipped_submodules, 0);
}

#[test]
fn resolve_accepts_head_branch_and_abbreviated_ids() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    let id = r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    assert_eq!(repo.resolve("HEAD").unwrap().0.to_hex(), id);
    assert_eq!(repo.resolve("main").unwrap().0.to_hex(), id);
    assert_eq!(repo.resolve(&id[..8]).unwrap().0.to_hex(), id);
}

#[test]
fn read_blob_returns_the_committed_bytes() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    let id = r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    let listing = repo
        .files_at(&repo.resolve(&id).unwrap(), &IgnoreSet::empty())
        .unwrap();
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
    assert_eq!(repo.resolve("main").unwrap().0.to_hex(), id);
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
    r.git(&["add", "a.py"]);
    let id = r.commit_index("c");
    let repo = Repo::discover(r.path()).unwrap();
    let listing = repo
        .files_at(&repo.resolve(&id).unwrap(), &IgnoreSet::empty())
        .unwrap();
    let paths: Vec<&str> = listing.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["a.py"]);
    assert_eq!(listing.skipped_submodules, 1);
    assert_eq!(listing.skipped_symlinks, 0);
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
    let listing = repo.files_at(&commit, &IgnoreSet::empty()).unwrap();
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
            let listing = repo
                .files_at(&repo.resolve("main").unwrap(), &IgnoreSet::empty())
                .unwrap();
            assert_eq!(listing.files.len(), 1);
            assert_eq!(listing.files[0].path, path);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn a_repository_gix_cannot_open_is_a_git_error_not_a_missing_repository() {
    let dir = tempfile::tempdir().unwrap();
    let out = std::process::Command::new("git")
        .args(["init", "--quiet", "--object-format=sha256"])
        .arg(dir.path())
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    if !out.status.success() {
        println!(
            "skipped: this git cannot create a SHA-256 repository: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
        return;
    }
    match Repo::discover(dir.path()) {
        Err(Error::Git(message)) => assert!(!message.is_empty()),
        Err(other) => panic!("expected a git error, got {other:?}"),
        Ok(_) => panic!("a SHA-256 repository opened, but only SHA-1 is supported"),
    }
}

#[cfg(unix)]
#[test]
fn export_writes_regular_files_only() {
    use std::os::unix::fs::PermissionsExt;
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    r.write("pkg/sub/b.py", "y = 2\n");
    r.write("run.sh", "#!/bin/sh\necho hi\n");
    std::fs::set_permissions(
        r.path().join("run.sh"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    std::os::unix::fs::symlink("a.py", r.path().join("link.py")).unwrap();
    r.git(&["add", "-A"]);
    r.git(&[
        "update-index",
        "--add",
        "--cacheinfo",
        "160000,1111111111111111111111111111111111111111,sub",
    ]);
    let id = r.commit_index("c");
    let repo = Repo::discover(r.path()).unwrap();
    let holder = tempfile::tempdir().unwrap();
    let out = holder.path().join("deeper").join("tree");
    let written = repo.export_tree(&repo.resolve(&id).unwrap(), &out).unwrap();
    assert_eq!(written, 3);
    assert_eq!(std::fs::read(out.join("a.py")).unwrap(), b"x = 1\n");
    assert_eq!(std::fs::read(out.join("pkg/sub/b.py")).unwrap(), b"y = 2\n");
    assert_eq!(
        std::fs::read(out.join("run.sh")).unwrap(),
        b"#!/bin/sh\necho hi\n"
    );
    for file in ["a.py", "pkg/sub/b.py", "run.sh"] {
        let mode = std::fs::metadata(out.join(file))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0, "{file} is executable: {mode:o}");
    }
    assert!(std::fs::symlink_metadata(out.join("link.py")).is_err());
    assert!(std::fs::symlink_metadata(out.join("sub")).is_err());
    let mut top: Vec<String> = std::fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    top.sort();
    assert_eq!(top, ["a.py", "pkg", "run.sh"]);
}

#[test]
fn export_refuses_a_directory_that_is_not_empty() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    let id = r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    let commit = repo.resolve(&id).unwrap();
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("old.txt"), "old").unwrap();
    assert!(repo.export_tree(&commit, out.path()).is_err());
    assert!(!out.path().join("a.py").exists());
    // An empty directory is accepted.
    std::fs::remove_file(out.path().join("old.txt")).unwrap();
    assert_eq!(repo.export_tree(&commit, out.path()).unwrap(), 1);
}

#[test]
fn export_refuses_a_crafted_name() {
    let r = TestRepo::new();
    r.write("blob.txt", "escaped\n");
    let blob = r.git(&["hash-object", "-w", "blob.txt"]);
    // A tree `{ "..": { "escaped.txt": blob } }`, which a naive export writes beside
    // the directory it was given.
    let inner = mktree(&r, &format!("100644 blob {blob}\tescaped.txt\n"));
    let outer = literal_tree(&r, &[(b"40000", b"..", &inner)]);
    let commit = r.git(&["commit-tree", &outer, "-m", "crafted"]);
    let repo = Repo::discover(r.path()).unwrap();
    let holder = tempfile::tempdir().unwrap();
    let out = holder.path().join("tree");
    let result = repo
        .resolve(&commit)
        .and_then(|c| repo.export_tree(&c, &out));
    assert!(
        matches!(result, Err(Error::Git(_))),
        "{:?}",
        result.map(|_| ())
    );
    let around: Vec<_> = std::fs::read_dir(holder.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .filter(|n| n != "tree")
        .collect();
    assert!(
        around.is_empty(),
        "written outside the directory: {around:?}"
    );
}

/// `git mktree` of the given listing; returns the tree's id.
fn mktree(r: &TestRepo, listing: &str) -> String {
    use std::io::Write;
    let mut child = std::process::Command::new("git")
        .args(["mktree"])
        .current_dir(r.path())
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(listing.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A tree object written as given, bypassing git's checks of entry names; returns its id.
fn literal_tree(r: &TestRepo, entries: &[(&[u8], &[u8], &str)]) -> String {
    let mut bytes = Vec::new();
    for (mode, name, id) in entries {
        bytes.extend_from_slice(mode);
        bytes.push(b' ');
        bytes.extend_from_slice(name);
        bytes.push(0);
        for i in (0..id.len()).step_by(2) {
            bytes.push(u8::from_str_radix(&id[i..i + 2], 16).unwrap());
        }
    }
    let file = r.path().join("tree.bin");
    std::fs::write(&file, bytes).unwrap();
    r.git(&["hash-object", "-w", "-t", "tree", "--literally", "tree.bin"])
}
