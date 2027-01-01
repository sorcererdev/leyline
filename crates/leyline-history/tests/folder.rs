use std::path::Path;
use std::sync::Once;

use sorcerer_leyline_history::{
    BlobId, Change, CommitId, Error, Folder, IgnoreSet, MAX_FILE_BYTES, Options, Repo,
};
use sorcerer_leyline_lang::adapters::testing::grammars;
use sorcerer_leyline_platform::{files, paths, testing};
use sorcerer_leyline_testkit::{TestRepo, empty_git_config};

/// Keeps the machine's git configuration and excludes files out of every read.
fn isolate() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let home = std::env::temp_dir().join(format!("leyline-folder-home-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        // SAFETY: runs once, before any test reads the environment.
        unsafe {
            for (name, value) in testing::user_home_vars(&home) {
                std::env::set_var(name, value);
            }
            std::env::set_var("XDG_CONFIG_HOME", home.join("xdg"));
            std::env::set_var("GIT_CONFIG_GLOBAL", empty_git_config());
            std::env::set_var("GIT_CONFIG_SYSTEM", empty_git_config());
            std::env::set_var("GIT_CONFIG_NOSYSTEM", "1");
        }
    });
}

/// Makes `link` a link to `target`. Where this machine cannot make one, says so (and fails
/// when tools are required) and answers false.
fn linked(test: &str, target: &Path, link: &Path) -> bool {
    match testing::link_to(target, link) {
        Ok(()) => true,
        Err(e) => {
            testing::not_run(test, &format!("this machine cannot make a link: {e}"));
            false
        }
    }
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
    Folder::read(&repo, grammars(), head, options).unwrap()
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

/// The names the engine gives what it makes for a tree, in this test.
fn made_by_the_engine(name: &str) -> bool {
    name.starts_with("export-0")
}

#[test]
fn what_the_engine_made_is_passed_over_unless_committed() {
    isolate();
    let r = TestRepo::new();
    r.write("a.py", A);
    r.write("data/export-0kept/k.py", "def k():\n    return 1\n");
    let id = r.commit("one");
    let head = Repo::discover(r.path()).unwrap().resolve(&id).unwrap();
    r.write("data/export-0kept/k.py", "def k():\n    return 10\n");
    r.write("data/export-0new/n.py", "def n():\n    return 2\n");
    r.write("data/export-other/o.py", "def o():\n    return 3\n");
    let data = paths::canonical(&r.path().join("data")).unwrap();
    let options = Options {
        engine_made: Some((data, made_by_the_engine)),
        ..Options::default()
    };
    let folder = read_with(&r, &head, &options);
    let mut paths: Vec<String> = folder.changes().iter().map(|c| c.path.clone()).collect();
    paths.sort();
    assert_eq!(paths, ["data/export-0kept/k.py", "data/export-other/o.py"]);
    assert!(!folder.walked().iter().any(|d| d.contains("export-0new")));
    // Without it, everything is read.
    let all = read_with(&r, &head, &Options::default());
    assert_eq!(all.changes().len(), 3);
}

#[test]
fn a_link_is_not_followed() {
    let (r, head) = setup();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("t.py"), "def t():\n    return 0\n").unwrap();
    std::fs::create_dir(outside.path().join("d")).unwrap();
    std::fs::write(outside.path().join("d/x.py"), "x = 1\n").unwrap();
    r.remove("a.py");
    let test = "a_link_is_not_followed";
    if !linked(test, &outside.path().join("t.py"), &r.path().join("a.py"))
        || !linked(test, &outside.path().join("d"), &r.path().join("linked"))
    {
        return;
    }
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
    let err = Folder::read(&repo, grammars(), &head, &Options::default())
        .err()
        .unwrap();
    assert!(matches!(err, Error::NoWorkingFolder), "{err}");
}

#[test]
fn sparse_checkout_is_refused() {
    let (r, head) = setup();
    r.git(&["config", "core.sparseCheckout", "true"]);
    let repo = Repo::discover(r.path()).unwrap();
    let err = Folder::read(&repo, grammars(), &head, &Options::default())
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
    let f = Folder::read(&there, grammars(), &head, &Options::default()).unwrap();
    assert_eq!(paths(&f), vec!["a.py"]);
    assert!(read(&r, &head).changes().is_empty());
}

#[test]
fn a_linked_directory_is_not_read_through() {
    let (r, head) = setup();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("b.py"), "def other():\n    return 99\n").unwrap();
    std::fs::remove_dir_all(r.path().join("pkg")).unwrap();
    if !linked(
        "a_linked_directory_is_not_read_through",
        outside.path(),
        &r.path().join("pkg"),
    ) {
        return;
    }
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
    let id = r.git(&["hash-object", "-w", "-t", "tree", "--literally", "tree.bin"]);
    std::fs::remove_file(&file).unwrap();
    id
}

/// A repository whose HEAD is a commit of a tree holding `a.py` (on disk as in HEAD)
/// and the entry `crafted`, a tree holding `inner`, a tree holding `x.py` with
/// `bytes`; `inner` left out when empty. Made without a checkout.
fn crafted_head(crafted: &[u8], inner: &str, bytes: &str) -> (TestRepo, CommitId) {
    isolate();
    let r = TestRepo::new();
    r.write("a.py", A);
    r.write("x.py", bytes);
    let a = r.git(&["hash-object", "-w", "a.py"]);
    let x = r.git(&["hash-object", "-w", "x.py"]);
    r.remove("x.py");
    let mut tree = mktree(&r, &format!("100644 blob {x}\tx.py\n"));
    if !inner.is_empty() {
        tree = mktree(&r, &format!("040000 tree {tree}\t{inner}\n"));
    }
    let a_tree = (b"100644".as_slice(), b"a.py".as_slice(), a.as_str());
    let c_tree = (b"40000".as_slice(), crafted, tree.as_str());
    let mut entries = vec![a_tree, c_tree];
    entries.sort_by(|x, y| x.1.cmp(y.1));
    let outer = literal_tree(&r, &entries);
    let commit = r.git(&["commit-tree", &outer, "-m", "crafted"]);
    r.git(&["update-ref", "refs/heads/main", &commit]);
    let head = Repo::discover(r.path()).unwrap().resolve("HEAD").unwrap();
    (r, head)
}

/// The id git gives `bytes` as a blob.
fn blob_of(r: &TestRepo, bytes: &str) -> BlobId {
    r.write("probe.txt", bytes);
    let hex = r.git(&["hash-object", "probe.txt"]);
    r.remove("probe.txt");
    let oid: Vec<u8> = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect();
    BlobId(sorcerer_leyline_store::Oid(oid))
}

#[test]
fn a_tree_entry_named_dotdot_is_not_read() {
    // A file beside the repository, which HEAD's tree names through `..`.
    let beside = tempfile::tempdir().unwrap();
    let name = beside.path().file_name().unwrap().to_str().unwrap();
    let secret = "def secret():\n    return 'outside'\n";
    std::fs::write(beside.path().join("x.py"), secret).unwrap();
    let (r, head) = crafted_head(b"..", name, "def x():\n    return 0\n");
    assert_eq!(
        paths::canonical(r.path().parent().unwrap()).unwrap(),
        paths::canonical(beside.path().parent().unwrap()).unwrap()
    );
    let f = read(&r, &head);
    let path = format!("../{name}/x.py");
    let outside = blob_of(&r, secret);
    assert!(f.bytes(&outside).is_none());
    for c in f.changes() {
        assert_ne!(c.new.as_ref(), Some(&outside), "{}", c.path);
    }
    // The path counts as gone.
    let changes = f.changes();
    let c = changes
        .iter()
        .find(|c| c.path == path)
        .expect("the path is gone");
    assert!(c.new.is_none());
}

#[test]
fn a_tree_entry_named_dot_git_is_not_read() {
    for crafted in [b".git".as_slice(), b".GIT"] {
        let (r, head) = crafted_head(crafted, "", "def x():\n    return 0\n");
        // The repository's own directory holds a file at the path the tree names.
        let inside = "def x():\n    return 'from the git directory'\n";
        r.write(".git/x.py", inside);
        let f = read(&r, &head);
        let held = blob_of(&r, inside);
        assert!(f.bytes(&held).is_none());
        for c in f.changes() {
            assert!(c.new.is_none(), "{} read", c.path);
        }
    }
}

#[test]
fn a_held_file_keeps_the_bytes_read() {
    let (r, head) = setup();
    let broken = "def one(:\n    return (1\n";
    r.write("a.py", broken);
    let f = read(&r, &head);
    assert_eq!(f.held, vec!["a.py"]);
    // Changed on disk after the read: the folder answers with what it read.
    r.write("a.py", "def one():\n    return 1\n");
    assert_eq!(f.held_bytes("a.py"), Some(broken.as_bytes()));
    assert_eq!(f.held_bytes("pkg/b.py"), None);
}

/// The listing of the folder: its files' paths, its counts of what was skipped, and
/// the language paths not read, sorted.
fn folder_listing(
    r: &TestRepo,
    head: &CommitId,
    options: &Options,
) -> (Vec<String>, [u32; 4], Vec<String>) {
    let repo = Repo::discover(r.path()).unwrap();
    let folder = Folder::read(&repo, grammars(), head, options).unwrap();
    let id = folder.id.clone();
    let repo = repo.with_folder(folder);
    let listing = repo.files_at(&id, &options.ignore).unwrap();
    let counts = [
        listing.skipped_non_utf8,
        listing.skipped_symlinks,
        listing.skipped_ignored,
        listing.skipped_submodules,
    ];
    let files = listing.files.into_iter().map(|f| f.path).collect();
    let unread = sorcerer_leyline_history::language_files(&repo, &id, options)
        .unwrap()
        .unread;
    (files, counts, unread)
}

#[test]
fn a_refused_path_is_among_the_paths_not_read() {
    let beside = tempfile::tempdir().unwrap();
    let name = beside
        .path()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap()
        .to_string();
    std::fs::write(beside.path().join("x.py"), "s = 1\n").unwrap();
    let (r, head) = crafted_head(b"..", &name, "def x():\n    return 0\n");
    let (files, counts, unread) = folder_listing(&r, &head, &Options::default());
    let path = format!("../{name}/x.py");
    assert!(!files.contains(&path), "{files:?}");
    assert_eq!(counts, [0, 0, 0, 0]);
    assert_eq!(unread, vec![path]);
}

#[test]
fn a_file_the_engine_ignores_is_counted_as_ignored() {
    let (r, head) = setup();
    r.write("gen/new.py", "x = 1\n");
    let options = Options {
        ignore: IgnoreSet::parse("gen/\n").unwrap(),
        ..Options::default()
    };
    let (files, counts, unread) = folder_listing(&r, &head, &options);
    assert_eq!(files, vec!["a.py", "notes.txt", "pkg/b.py"]);
    assert_eq!(counts, [0, 0, 1, 0]);
    assert_eq!(unread, vec!["gen/new.py"]);
    // A clean folder lists as HEAD does.
    let (r, head) = setup();
    let (files, counts, unread) = folder_listing(&r, &head, &Options::default());
    assert_eq!(files, vec!["a.py", "notes.txt", "pkg/b.py"]);
    assert_eq!(counts, [0, 0, 0, 0]);
    assert!(unread.is_empty());
}

#[test]
fn a_path_that_is_not_utf8_is_counted() {
    let test = "a_path_that_is_not_utf8_is_counted";
    let (r, head) = setup();
    let Some(name) = files::os_str_of(b"bad\xff.py") else {
        testing::cannot_here(test, "a file name must be UTF-8");
        return;
    };
    if let Err(e) = std::fs::write(r.path().join(name), "x = 1\n") {
        testing::cannot_here(test, &format!("this file system refuses the name ({e})"));
        return;
    }
    let (files, counts, unread) = folder_listing(&r, &head, &Options::default());
    assert_eq!(files, vec!["a.py", "notes.txt", "pkg/b.py"]);
    assert_eq!(counts, [1, 0, 0, 0]);
    assert_eq!(unread, vec!["bad\u{fffd}.py"]);
}

#[test]
fn the_excludes_file_of_the_repository_configuration_applies() {
    let holder = tempfile::tempdir().unwrap();
    let excludes = holder.path().join("excludes");
    std::fs::write(&excludes, "local_only.py\n").unwrap();
    // Set in the repository's own configuration, then through an include.
    let included = holder.path().join("included.config");
    // Git reads the value inside double quotes, where `\` and `"` are escapes.
    let quoted = excludes
        .to_str()
        .unwrap()
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    std::fs::write(
        &included,
        format!("[core]\n\texcludesFile = \"{quoted}\"\n"),
    )
    .unwrap();
    let ways: [&[&str]; 2] = [
        &["config", "core.excludesFile", excludes.to_str().unwrap()],
        &["config", "include.path", included.to_str().unwrap()],
    ];
    for way in ways {
        let (r, head) = setup();
        r.git(way);
        r.write("local_only.py", "x = 1\n");
        r.write("kept.py", "y = 1\n");
        assert_eq!(r.git(&["status", "--porcelain"]), "?? kept.py", "{way:?}");
        assert_eq!(paths(&read(&r, &head)), vec!["kept.py"], "{way:?}");
    }
}

#[test]
fn ignore_rules_follow_core_ignorecase() {
    let (r, head) = setup();
    r.write(".gitignore", "Generated/\n");
    r.write("generated/x.py", "x = 1\n");
    r.git(&["config", "core.ignorecase", "true"]);
    assert!(paths(&read(&r, &head)).is_empty());
    r.git(&["config", "core.ignorecase", "false"]);
    assert_eq!(paths(&read(&r, &head)), vec!["generated/x.py"]);
}

/// Sets `core.excludesFile` to a new file holding `rules`, and `core.ignoreCase` on, in
/// the repository's own configuration. The returned directory keeps the file alive.
fn exclude_with_ignore_case(r: &TestRepo, rules: &str) -> tempfile::TempDir {
    let holder = tempfile::tempdir().unwrap();
    let excludes = holder.path().join("excludes");
    std::fs::write(&excludes, rules).unwrap();
    r.git(&["config", "core.excludesFile", excludes.to_str().unwrap()]);
    r.git(&["config", "core.ignoreCase", "true"]);
    holder
}

#[test]
fn an_excluded_file_a_gitignore_takes_back_is_read() {
    let (r, head) = setup();
    let _holder = exclude_with_ignore_case(&r, "keep*.py\n");
    r.write(".gitignore", "!keep2.py\n");
    r.write("keep2.py", "k = 2\n");
    r.write("keep1.py", "k = 1\n");
    let status = r.git(&["status", "--porcelain"]);
    assert!(status.contains("keep2.py"), "{status}");
    assert!(!status.contains("keep1.py"), "{status}");
    let f = read(&r, &head);
    let changes = f.changes();
    assert_eq!(paths(&f), vec!["keep2.py"]);
    assert!(changes[0].old.is_none() && changes[0].new.is_some());
}

#[test]
fn an_excludes_pattern_matches_without_regard_to_case() {
    let (r, head) = setup();
    let _holder = exclude_with_ignore_case(&r, "Generated/\n");
    r.write("generated/g.py", "g = 1\n");
    assert!(paths(&read(&r, &head)).is_empty());
}

#[test]
fn changes_from_a_commit_before_the_base_are_those_of_the_commit_the_folder_becomes() {
    let (r, c0) = setup();
    let mut big = A.to_string();
    while (big.len() as u64) <= MAX_FILE_BYTES {
        big.push_str("# padding padding padding padding padding padding\n");
    }
    r.write("big.py", big);
    r.write("pkg/b.py", "def b():\n    return 30\n");
    r.commit("two");
    let repo = Repo::discover(r.path()).unwrap();
    let c1 = repo.resolve("HEAD").unwrap();
    // The folder edits a file, adds one and removes one.
    r.write("a.py", "def one():\n    return 10\n");
    r.write("new.py", "n = 1\n");
    r.remove("pkg/b.py");
    let folder = Folder::read(&repo, grammars(), &c1, &Options::default()).unwrap();
    let fid = folder.id.clone();
    let with = Repo::discover(r.path()).unwrap().with_folder(folder);
    let from_folder = with.changed_paths(Some(&c0), &fid).unwrap();
    r.commit("three");
    let c2 = repo.resolve("HEAD").unwrap();
    let languages = |changes: Vec<Change>| -> Vec<Change> {
        changes
            .into_iter()
            .filter(|c| c.path.ends_with(".py"))
            .collect()
    };
    let committed = languages(repo.changed_paths(Some(&c0), &c2).unwrap());
    assert_eq!(from_folder, committed);
    assert!(from_folder.iter().any(|c| c.path == "big.py"));
}

#[test]
fn walked_names_the_directories_the_walk_entered() {
    let (r, head) = setup();
    r.write("pkg/deep/c.py", "def c():\n    return 4\n");
    r.write(".gitignore", "build/\n");
    r.write("build/out/gen.py", "g = 1\n");
    r.write("vendor/lib/.git", "gitdir: elsewhere\n");
    r.write("vendor/lib/v.py", "v = 1\n");
    let f = read(&r, &head);
    assert_eq!(f.walked(), ["", "pkg", "pkg/deep", "vendor"]);
}

#[test]
fn walked_names_an_ignored_directory_that_holds_a_committed_file() {
    isolate();
    let r = TestRepo::new();
    r.write(".gitignore", "build/\nscratch/\n");
    r.write("a.py", A);
    r.write("build/gen/kept.py", "k = 1\n");
    r.git(&["add", "-A"]);
    r.git(&["add", "-f", "build/gen/kept.py"]);
    let id = r.commit_index("one");
    let head = Repo::discover(r.path()).unwrap().resolve(&id).unwrap();
    r.write("scratch/loose.py", "s = 1\n");
    let f = read(&r, &head);
    assert_eq!(f.walked(), ["", "build", "build/gen"]);
}
