use std::path::Path;

use sorcerer_leyline_history::{
    Error, ExportLimits, IgnoreSet, MAX_FILE_BYTES, Options, Repo, language_files,
};
use sorcerer_leyline_platform::{paths, testing};
use sorcerer_leyline_testkit::{Made, TestRepo, empty_git_config};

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
    // Without a link the rest still holds; the count of skipped links does not.
    let made_link = linked(
        "files_at_lists_regular_files_sorted",
        Path::new("b.py"),
        &r.path().join("link.py"),
    );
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
    assert_eq!(listing.skipped_symlinks, u32::from(made_link));
    assert_eq!(listing.skipped_submodules, 0);
}

#[test]
fn the_unread_files_of_a_language_are_named() {
    let r = TestRepo::new();
    let blob = |name: &str, text: &[u8]| {
        std::fs::write(r.path().join(name), text).unwrap();
        r.git(&["hash-object", "-w", name])
    };
    let small = blob("small", b"x = 1\n");
    let big = blob("big", &vec![b'#'; MAX_FILE_BYTES as usize + 1]);
    let target = blob("target", b"a.py");
    // Written as given, so that one path can be other than UTF-8; in git's order.
    let tree = literal_tree(
        &r,
        &[
            (b"100644", b"a.py", &small),
            (b"100644", b"big.py", &big),
            (b"100644", b"caf\xe9.py", &small),
            (b"100644", b"gen.py", &small),
            (b"100644", b"gen.txt", &small),
            (b"120000", b"link.py", &target),
            (b"100644", b"notes.txt", &small),
        ],
    );
    let commit = r.git(&["commit-tree", &tree, "-m", "unread"]);
    let repo = Repo::discover(r.path()).unwrap();
    let options = Options {
        ignore: IgnoreSet::parse("gen.*\n").unwrap(),
        ..Options::default()
    };
    let listed = language_files(&repo, &repo.resolve(&commit).unwrap(), &options).unwrap();
    let read: Vec<&str> = listed.files.iter().map(|(f, _)| f.path.as_str()).collect();
    assert_eq!(read, ["a.py"]);
    // The file not UTF-8 by its lossy form; the ignored file of no language is not named.
    assert_eq!(
        listed.unread,
        ["big.py", "caf\u{fffd}.py", "gen.py", "link.py"]
    );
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
            .starts_with(paths::canonical(&bare).unwrap())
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
        .env("GIT_CONFIG_GLOBAL", empty_git_config())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    if !out.status.success() {
        testing::not_run(
            "a_repository_gix_cannot_open_is_a_git_error_not_a_missing_repository",
            &format!(
                "this git cannot create a SHA-256 repository: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        );
        return;
    }
    match Repo::discover(dir.path()) {
        Err(Error::Git(message)) => assert!(!message.is_empty()),
        Err(other) => panic!("expected a git error, got {other:?}"),
        Ok(_) => panic!("a SHA-256 repository opened, but only SHA-1 is supported"),
    }
}

/// Limits no test tree reaches.
const NO_LIMIT: ExportLimits = ExportLimits {
    files: u64::MAX,
    bytes: u64::MAX,
};

/// Every path.
fn all(_: &str) -> bool {
    true
}

#[test]
fn export_writes_regular_files_only() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    r.write("pkg/sub/b.py", "y = 2\n");
    r.write("run.sh", "#!/bin/sh\necho hi\n");
    testing::set_mode(&r.path().join("run.sh"), 0o755).unwrap();
    // Without a link the export still writes the three files; the link is skipped anyway.
    linked(
        "export_writes_regular_files_only",
        Path::new("a.py"),
        &r.path().join("link.py"),
    );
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
    let written = repo
        .export_tree(&repo.resolve(&id).unwrap(), &out, &all, NO_LIMIT)
        .unwrap();
    assert_eq!(written, 3);
    assert_eq!(std::fs::read(out.join("a.py")).unwrap(), b"x = 1\n");
    assert_eq!(std::fs::read(out.join("pkg/sub/b.py")).unwrap(), b"y = 2\n");
    assert_eq!(
        std::fs::read(out.join("run.sh")).unwrap(),
        b"#!/bin/sh\necho hi\n"
    );
    let mut modeless = false;
    for file in ["a.py", "pkg/sub/b.py", "run.sh"] {
        let Some(mode) = testing::mode_of(&out.join(file)).unwrap() else {
            modeless = true;
            break;
        };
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
    if modeless {
        testing::cannot_here(
            "export_writes_regular_files_only",
            "files have no mode, so none can be checked for an executable bit",
        );
    }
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
    assert!(
        repo.export_tree(&commit, out.path(), &all, NO_LIMIT)
            .is_err()
    );
    assert!(!out.path().join("a.py").exists());
    // An empty directory is accepted.
    std::fs::remove_file(out.path().join("old.txt")).unwrap();
    assert_eq!(
        repo.export_tree(&commit, out.path(), &all, NO_LIMIT)
            .unwrap(),
        1
    );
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
        .and_then(|c| repo.export_tree(&c, &out, &all, NO_LIMIT));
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

/// The files under `dir`, by their paths from it, sorted; directories are not listed.
fn files_under(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(d) = pending.pop() {
        for entry in std::fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                let rel = path.strip_prefix(dir).unwrap();
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn export_writes_only_the_files_it_is_asked_for() {
    let r = TestRepo::new();
    r.write("a.py", "x = 1\n");
    r.write("pkg/b.pyi", "y: int\n");
    r.write("pyrightconfig.json", "{}\n");
    r.write("docs/README.md", "hello\n");
    let id = r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    let holder = tempfile::tempdir().unwrap();
    let out = holder.path().join("tree");
    let source = |path: &str| path.ends_with(".py") || path.ends_with(".pyi");
    let written = repo
        .export_tree(&repo.resolve(&id).unwrap(), &out, &source, NO_LIMIT)
        .unwrap();
    assert_eq!(written, 2);
    assert_eq!(files_under(&out), ["a.py", "pkg/b.pyi"]);
    // A directory none of whose files is written is not made.
    assert!(!out.join("docs").exists());
}

/// A crafted entry that is not asked for is not written, and so not refused; one that
/// is asked for still fails the export.
#[test]
fn export_refuses_a_crafted_name_only_when_it_would_write_it() {
    let r = TestRepo::new();
    r.write("blob.txt", "escaped\n");
    let blob = r.git(&["hash-object", "-w", "blob.txt"]);
    let inner = mktree(
        &r,
        &format!("100644 blob {blob}\tescaped.txt\n100644 blob {blob}\tescaped.py\n"),
    );
    let outer = literal_tree(
        &r,
        &[(b"40000", b"..", &inner), (b"100644", b".git", &blob)],
    );
    let commit = r.git(&["commit-tree", &outer, "-m", "crafted"]);
    let repo = Repo::discover(r.path()).unwrap();
    let commit = repo.resolve(&commit).unwrap();
    let holder = tempfile::tempdir().unwrap();
    let out = holder.path().join("tree");
    let markdown = |path: &str| path.ends_with(".md");
    assert_eq!(
        repo.export_tree(&commit, &out, &markdown, NO_LIMIT)
            .unwrap(),
        0
    );
    let python = |path: &str| path.ends_with(".py");
    let out = holder.path().join("tree2");
    let result = repo.export_tree(&commit, &out, &python, NO_LIMIT);
    assert!(
        matches!(result, Err(Error::Git(_))),
        "{:?}",
        result.map(|_| ())
    );
    let mut around: Vec<String> = std::fs::read_dir(holder.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    around.sort();
    assert_eq!(around, ["tree", "tree2"], "written outside the directory");
    assert!(files_under(&holder.path().join("tree")).is_empty());
    assert!(files_under(&holder.path().join("tree2")).is_empty());
}

/// A commit whose tree holds `src/<name>` and `ok.py`, made in git's index or as given.
fn holding(r: &TestRepo, name: &[u8]) -> String {
    r.write("blob.txt", "x = 1\n");
    let blob = r.git(&["hash-object", "-w", "blob.txt"]);
    let src = literal_tree(r, &[(b"100644", name, &blob)]);
    let top = literal_tree(r, &[(b"100644", b"ok.py", &blob), (b"40000", b"src", &src)]);
    r.git(&["commit-tree", &top, "-m", "hostile"])
}

/// An export that reaches a file whose name this system cannot hold, or whose name is
/// not UTF-8 where names must be, fails naming it, escaped, and does not panic.
#[test]
fn an_export_names_a_file_this_system_cannot_hold() {
    let test = "an_export_names_a_file_this_system_cannot_hold";
    let holder = tempfile::tempdir().unwrap();
    let r = TestRepo::new();
    let repo = Repo::discover(r.path()).unwrap();
    let export = |name: &[u8], out: &str| {
        let commit = repo.resolve(&holding(&r, name)).unwrap();
        repo.export_tree(&commit, &holder.path().join(out), &all, NO_LIMIT)
    };
    // A name longer than any file system here takes, in a commit made in the index.
    let long = format!("{}.py", "n".repeat(1000));
    if testing::can_hold_name(holder.path(), &long) {
        testing::cannot_here(test, "the file system holds a name of 1,003 bytes");
    } else {
        r.put(Made::InIndex, "ok.py", "x = 1\n").put(
            Made::InIndex,
            &format!("src/{long}"),
            "y = 2\n",
        );
        let commit = repo.resolve(&r.commit_index("long")).unwrap();
        let out = holder.path().join("long");
        match repo.export_tree(&commit, &out, &all, NO_LIMIT) {
            Err(Error::Export(why)) => {
                let named =
                    format!("the file \"long/src/{long}\" has a name this system cannot hold (");
                assert!(why.starts_with(&named), "{why:?}");
                assert!(!why.chars().any(char::is_control), "{why:?}");
            }
            other => panic!("{:?}", other.map(|_| ())),
        }
        // The file is not written, and nothing is written beside the export's directory.
        assert!(!files_under(&out).iter().any(|f| f.starts_with("src/")));
        let around: Vec<_> = std::fs::read_dir(holder.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(around, ["long"], "written outside the directory");
    }
    if testing::can_hold_name(holder.path(), "we\nird.py") {
        testing::cannot_here(test, "the file system holds a name with a line break");
    } else {
        match export(b"we\nird.py", "tree") {
            Err(Error::Export(why)) => {
                let named =
                    "the file \"tree/src/we\\nird.py\" has a name this system cannot hold (";
                assert!(why.starts_with(named), "{why:?}");
                assert!(!why.chars().any(char::is_control), "{why:?}");
            }
            other => panic!("{:?}", other.map(|_| ())),
        }
    }
    if paths_of_any_bytes() {
        testing::cannot_here(test, "a name that is not UTF-8 is a path here");
    } else {
        match export(b"caf\xe9.py", "tree2") {
            Err(Error::Export(why)) => assert_eq!(
                why,
                "the file \"tree2/src/caf\u{fffd}.py\" has a name this system cannot hold \
                 (it is not UTF-8)"
            ),
            other => panic!("{:?}", other.map(|_| ())),
        }
    }
}

/// An export of a file whose name, or a folder's above it, this system would write under
/// another name or take for a device fails naming it, and writes nothing of it; where the
/// system keeps the name, as Linux and macOS keep every one of these, the file is
/// exported as it always was. The same test on every system: the platform says which.
#[test]
fn an_export_refuses_a_name_this_system_would_not_keep() {
    let holder = tempfile::tempdir().unwrap();
    let r = TestRepo::new();
    let repo = Repo::discover(r.path()).unwrap();
    r.write("blob.txt", "x = 1\n");
    let blob = r.git(&["hash-object", "-w", "blob.txt"]);
    // `src/<name>` a file, and `src/<name>/x.py` with `<name>` a folder.
    let as_file = |name: &[u8]| holding(&r, name);
    let as_folder = |name: &[u8]| {
        let inner = literal_tree(&r, &[(b"100644", b"x.py", &blob)]);
        let src = literal_tree(&r, &[(b"40000", name, &inner)]);
        let top = literal_tree(
            &r,
            &[(b"100644", b"ok.py", &blob), (b"40000", b"src", &src)],
        );
        r.git(&["commit-tree", &top, "-m", "hostile folder"])
    };
    let names = [
        "dot.",
        "space ",
        "a:b",
        "con",
        "Nul.py",
        "aux.tar.gz",
        "COM1",
        "lpt9.txt",
    ];
    for (i, name) in names.into_iter().enumerate() {
        let kept = sorcerer_leyline_platform::files::keeps_name(std::ffi::OsStr::new(name));
        for (j, (commit, written)) in [
            (as_file(name.as_bytes()), format!("src/{name}")),
            (as_folder(name.as_bytes()), format!("src/{name}/x.py")),
        ]
        .into_iter()
        .enumerate()
        {
            let out = format!("tree{i}-{j}");
            let result = repo.export_tree(
                &repo.resolve(&commit).unwrap(),
                &holder.path().join(&out),
                &all,
                NO_LIMIT,
            );
            if kept {
                assert_eq!(result.unwrap(), 2, "{name:?}");
                assert_eq!(
                    files_under(&holder.path().join(&out)),
                    ["ok.py".to_string(), written.clone()],
                    "{name:?}"
                );
                let bytes = std::fs::read(holder.path().join(&out).join(&written)).unwrap();
                assert_eq!(bytes, b"x = 1\n", "{name:?}");
            } else {
                match result {
                    Err(Error::Export(why)) => assert_eq!(
                        why,
                        format!(
                            "the file {:?} has a name this system cannot hold \
                             (it would be written under another name or to a device)",
                            format!("{out}/{written}")
                        ),
                    ),
                    other => panic!("{name:?}: {:?}", other.map(|_| ())),
                }
                assert!(
                    !files_under(&holder.path().join(&out))
                        .iter()
                        .any(|f| f.starts_with("src/")),
                    "{name:?}"
                );
            }
        }
    }
}

/// Whether a name that is not UTF-8 is a path on this system.
fn paths_of_any_bytes() -> bool {
    sorcerer_leyline_platform::files::os_str_of(b"caf\xe9.py").is_some()
}

/// Three files of 4, 6 and 1 bytes, `a.py`, `b.py` and `c.py`, exported under `limits`:
/// the result and the files written.
fn export_within(limits: ExportLimits) -> (Result<u64, Error>, Vec<String>) {
    let r = TestRepo::new();
    r.write("a.py", "x=1\n");
    r.write("b.py", "y = 2\n");
    r.write("c.py", "\n");
    let id = r.commit("c");
    let repo = Repo::discover(r.path()).unwrap();
    let holder = tempfile::tempdir().unwrap();
    let out = holder.path().join("tree");
    let result = repo.export_tree(&repo.resolve(&id).unwrap(), &out, &all, limits);
    (result, files_under(&out))
}

#[test]
fn export_stops_at_its_limits() {
    let written = ["a.py", "b.py", "c.py"].map(String::from).to_vec();
    // At the limits, the result is unchanged.
    let (result, files) = export_within(ExportLimits {
        files: 3,
        bytes: 11,
    });
    assert_eq!(result.unwrap(), 3);
    assert_eq!(files, written);
    // The third file fails the export and is not written.
    let (result, files) = export_within(ExportLimits {
        files: 2,
        bytes: u64::MAX,
    });
    match result {
        Err(Error::Export(why)) => assert_eq!(why, "it holds more than 2 files"),
        other => panic!("{other:?}"),
    }
    assert_eq!(files, written[..2]);
    // So does the eleventh byte.
    let (result, files) = export_within(ExportLimits {
        files: u64::MAX,
        bytes: 10,
    });
    match result {
        Err(Error::Export(why)) => assert_eq!(why, "it holds more than 10 bytes"),
        other => panic!("{other:?}"),
    }
    assert_eq!(files, written[..2]);
}

#[test]
fn export_names_its_limits_plainly() {
    let (result, _) = export_within(ExportLimits {
        files: 500_000,
        bytes: 0,
    });
    match result {
        Err(Error::Export(why)) => assert_eq!(why, "it holds more than 0 bytes"),
        other => panic!("{other:?}"),
    }
    let (result, _) = export_within(ExportLimits {
        files: 0,
        bytes: 2 * 1024 * 1024 * 1024,
    });
    match result {
        Err(Error::Export(why)) => assert_eq!(why, "it holds more than 0 files"),
        other => panic!("{other:?}"),
    }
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
