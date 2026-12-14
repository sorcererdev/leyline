use std::sync::Once;

use sorcerer_leyline_history::{
    BlobId, Change, CommitId, Error, Folder, IgnoreSet, MAX_FILE_BYTES, Options, Repo,
};
use sorcerer_leyline_testkit::TestRepo;

/// Keeps the machine's git configuration and excludes files out of every read.
fn isolate() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let home = std::env::temp_dir().join(format!("leyline-folder-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        // SAFETY: runs once, before any test reads the environment.
        unsafe {
            std::env::set_var("HOME", &home);
            std::env::set_var("XDG_CONFIG_HOME", home.join("xdg"));
            std::env::set_var("GIT_CONFIG_GLOBAL", "/dev/null");
            std::env::set_var("GIT_CONFIG_SYSTEM", "/dev/null");
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        }
    });
}

const A: &str = "def one():\n    return 1\n\n\ndef two():\n    return 2\n";

fn setup() -> (TestRepo, CommitId) {
    isolate();
    let r = TestRepo::new();
    r.write("a.py", A);
    r.write("pkg/b.py", "def b():\n    return 3\n");
    r.write("notes.txt", "hello\n");
    let id = r.commit("one");
    let head = Repo::discover(r.path()).unwrap().resolve(&id).unwrap();
    (r, head)
}

fn read(r: &TestRepo, head: &CommitId) -> Folder {
    read_with(r, head, &Options::default())
}

fn read_with(r: &TestRepo, head: &CommitId, options: &Options) -> Folder {
    let repo = Repo::discover(r.path()).unwrap();
    Folder::read(&repo, head, options).unwrap()
}

fn paths(f: &Folder) -> Vec<String> {
    f.changes().into_iter().map(|c| c.path).collect()
}

fn head_blob(r: &TestRepo, path: &str) -> BlobId {
    let repo = Repo::discover(r.path()).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    repo.blob_at(&head, path).unwrap().unwrap()
}

#[test]
fn a_clean_folder_has_no_changes() {
    let (r, head) = setup();
    let f = read(&r, &head);
    assert!(f.changes().is_empty());
    assert!(f.held.is_empty());
    assert!(f.broken.is_empty());
    assert_eq!(f.base, head);
}

#[test]
fn an_edited_file_is_a_change() {
    let (r, head) = setup();
    let old = head_blob(&r, "a.py");
    r.write("a.py", "def one():\n    return 10\n");
    let f = read(&r, &head);
    let changes = f.changes();
    assert_eq!(changes.len(), 1);
    let c: &Change = &changes[0];
    assert_eq!(c.path, "a.py");
    assert_eq!(c.old, Some(old));
    let printed = r.git(&["hash-object", "a.py"]);
    let new = c.new.clone().unwrap();
    let hex: String = new.0.0.iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(hex, printed);
    assert_eq!(f.bytes(&new).unwrap(), b"def one():\n    return 10\n");
}

#[test]
fn a_deleted_file_is_a_change_with_no_new_side() {
    let (r, head) = setup();
    r.remove("a.py");
    let f = read(&r, &head);
    let changes = f.changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "a.py");
    assert!(changes[0].old.is_some());
    assert!(changes[0].new.is_none());
}

#[test]
fn an_untracked_file_is_read_unless_git_ignores_it() {
    let (r, head) = setup();
    r.write("new.py", "x = 1\n");
    r.write("skip.py", "y = 1\n");
    r.write(".gitignore", "skip.py\n");
    let f = read(&r, &head);
    assert_eq!(paths(&f), vec!["new.py"]);
    assert!(f.changes()[0].old.is_none());

    // The rule in the repository's own exclude file.
    let (r, head) = setup();
    r.write("new.py", "x = 1\n");
    r.write("skip.py", "y = 1\n");
    r.write(".git/info/exclude", "skip.py\n");
    assert_eq!(paths(&read(&r, &head)), vec!["new.py"]);

    // A `.gitignore` in a subdirectory.
    let (r, head) = setup();
    r.write("pkg/new.py", "x = 1\n");
    r.write("pkg/skip.py", "y = 1\n");
    r.write("top_skip.py", "y = 1\n");
    r.write("pkg/.gitignore", "skip.py\n");
    assert_eq!(paths(&read(&r, &head)), vec!["pkg/new.py", "top_skip.py"]);
}

#[test]
fn a_file_in_head_is_read_whatever_git_ignores() {
    let (r, head) = setup();
    r.write(".gitignore", "a.py\n");
    r.write("a.py", "def one():\n    return 10\n");
    assert_eq!(paths(&read(&r, &head)), vec!["a.py"]);
}

#[test]
fn the_staging_area_is_not_read() {
    let (r, head) = setup();
    r.write("a.py", "def one():\n    return 10\n");
    r.git(&["add", "a.py"]);
    r.write("a.py", A);
    assert!(read(&r, &head).changes().is_empty());
}

#[test]
fn a_file_no_language_claims_is_never_a_change() {
    let (r, head) = setup();
    r.write("notes.txt", "changed\n");
    r.write("other.txt", "new\n");
    assert!(read(&r, &head).changes().is_empty());
}

#[test]
fn the_engine_ignore_set_applies() {
    let (r, head) = setup();
    r.write("pkg/b.py", "def b():\n    return 30\n");
    let options = Options {
        ignore: IgnoreSet::parse("pkg/\n").unwrap(),
        ..Options::default()
    };
    assert!(read_with(&r, &head, &options).changes().is_empty());
}

#[cfg(unix)]
#[test]
fn a_link_is_not_followed() {
    let (r, head) = setup();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("t.py"), "def t():\n    return 0\n").unwrap();
    std::fs::create_dir(outside.path().join("d")).unwrap();
    std::fs::write(outside.path().join("d/x.py"), "x = 1\n").unwrap();
    r.remove("a.py");
    std::os::unix::fs::symlink(outside.path().join("t.py"), r.path().join("a.py")).unwrap();
    std::os::unix::fs::symlink(outside.path().join("d"), r.path().join("linked")).unwrap();
    let f = read(&r, &head);
    let changes = f.changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "a.py");
    assert!(changes[0].old.is_some());
    assert!(changes[0].new.is_none());
}

#[test]
fn another_repository_is_not_entered() {
    let (r, head) = setup();
    r.write("vendor/.git/HEAD", "ref: refs/heads/main\n");
    r.write("vendor/v.py", "v = 1\n");
    r.write(".git/hooks/x.py", "h = 1\n");
    assert!(read(&r, &head).changes().is_empty());
}

#[test]
fn bytes_are_read_as_they_are_on_disk() {
    let (r, head) = setup();
    r.write("a.py", A.replace('\n', "\r\n"));
    let f = read(&r, &head);
    let changes = f.changes();
    assert_eq!(changes.len(), 1);
    let bytes = f.bytes(changes[0].new.as_ref().unwrap()).unwrap();
    assert_eq!(bytes, A.replace('\n', "\r\n").as_bytes());
}

#[test]
fn a_file_over_the_limit_counts_as_absent() {
    let (r, head) = setup();
    let mut big = A.to_string();
    while (big.len() as u64) <= MAX_FILE_BYTES {
        big.push_str("# padding padding padding padding padding padding\n");
    }
    r.write("a.py", big);
    let changes = read(&r, &head).changes();
    assert_eq!(changes.len(), 1);
    assert!(changes[0].new.is_none());
}

#[test]
fn a_broken_file_head_has_is_held() {
    let (r, head) = setup();
    r.write("a.py", "def one(:\n    return (1\n");
    let f = read(&r, &head);
    assert!(f.changes().is_empty());
    assert_eq!(f.held, vec!["a.py"]);
    assert!(f.broken.is_empty());
}

#[test]
fn a_broken_file_head_lacks_is_not_read() {
    let (r, head) = setup();
    r.write("new.py", "def one(:\n    return (1\n");
    let f = read(&r, &head);
    assert!(f.changes().is_empty());
    assert!(f.held.is_empty());
    assert_eq!(f.broken, vec!["new.py"]);
}

#[test]
fn a_file_moved_and_broken_is_gone_and_not_read() {
    let (r, head) = setup();
    r.remove("a.py");
    r.write("c.py", "def one(:\n    return (1\n");
    let f = read(&r, &head);
    let changes = f.changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "a.py");
    assert!(changes[0].new.is_none());
    assert_eq!(f.broken, vec!["c.py"]);
    assert!(f.held.is_empty());
}

#[test]
fn the_id_is_a_function_of_head_alone() {
    let (r, head) = setup();
    r.write("a.py", "def one():\n    return 10\n");
    let first = read(&r, &head);
    r.write("new.py", "z = 1\n");
    let second = read(&r, &head);
    assert_eq!(first.id, second.id);
    assert_ne!(first.id, head);
    assert_eq!(first.id.0.0.len(), head.0.0.len());
    let repo = Repo::discover(r.path()).unwrap();
    assert!(repo.resolve(&hex(&first.id)).is_err());
    r.commit("two");
    let next = repo.resolve("HEAD").unwrap();
    assert_ne!(read(&r, &next).id, first.id);
}

fn hex(id: &CommitId) -> String {
    id.0.0.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn a_bare_repository_has_no_folder() {
    isolate();
    let (r, head) = setup();
    let bare = tempfile::tempdir().unwrap();
    r.git(&[
        "clone",
        "--bare",
        "--quiet",
        ".",
        bare.path().to_str().unwrap(),
    ]);
    let repo = Repo::discover(bare.path()).unwrap();
    let err = Folder::read(&repo, &head, &Options::default())
        .err()
        .unwrap();
    assert!(matches!(err, Error::NoWorkingFolder), "{err}");
}

#[test]
fn sparse_checkout_is_refused() {
    let (r, head) = setup();
    r.git(&["config", "core.sparseCheckout", "true"]);
    let repo = Repo::discover(r.path()).unwrap();
    let err = Folder::read(&repo, &head, &Options::default())
        .err()
        .unwrap();
    assert!(matches!(err, Error::SparseCheckout), "{err}");
}

#[test]
fn a_linked_working_tree_reads_its_own_folder() {
    let (r, head) = setup();
    let parent = tempfile::tempdir().unwrap();
    let linked = parent.path().join("linked");
    r.git(&[
        "worktree",
        "add",
        "--quiet",
        "-b",
        "other",
        linked.to_str().unwrap(),
    ]);
    std::fs::write(linked.join("a.py"), "def one():\n    return 10\n").unwrap();
    let there = Repo::discover(&linked).unwrap();
    let f = Folder::read(&there, &head, &Options::default()).unwrap();
    assert_eq!(paths(&f), vec!["a.py"]);
    assert!(read(&r, &head).changes().is_empty());
}

#[cfg(unix)]
#[test]
fn a_linked_directory_is_not_read_through() {
    let (r, head) = setup();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("b.py"), "def other():\n    return 99\n").unwrap();
    std::fs::remove_dir_all(r.path().join("pkg")).unwrap();
    std::os::unix::fs::symlink(outside.path(), r.path().join("pkg")).unwrap();
    let f = read(&r, &head);
    let changes = f.changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "pkg/b.py");
    assert!(changes[0].old.is_some());
    assert!(changes[0].new.is_none());
}

#[test]
fn a_tracked_directory_that_became_a_repository_is_not_entered() {
    let (r, head) = setup();
    r.write("pkg/.git/HEAD", "ref: refs/heads/main\n");
    r.write("pkg/b.py", "def b():\n    return 30\n");
    let changes = read(&r, &head).changes();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].path, "pkg/b.py");
    assert!(changes[0].new.is_none());
}

#[test]
fn a_broken_file_whose_head_version_is_over_the_limit_is_not_read() {
    isolate();
    let r = TestRepo::new();
    let mut big = A.to_string();
    while (big.len() as u64) <= MAX_FILE_BYTES {
        big.push_str("# padding padding padding padding padding padding\n");
    }
    r.write("big.py", big);
    let id = r.commit("one");
    let head = Repo::discover(r.path()).unwrap().resolve(&id).unwrap();
    r.write("big.py", "def one(:\n    return (1\n");
    let f = read(&r, &head);
    assert!(f.held.is_empty());
    assert_eq!(f.broken, vec!["big.py"]);
}
