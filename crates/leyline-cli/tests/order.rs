//! The order of what a user can observe, pinned as the program gives it today: for each
//! command below, the whole of stderr, the exit code and the files beside the store, on a
//! small repository of two commits, with no indexer to be found. A change that moves a
//! line, a failure or a file made across another is told here.

mod common;

use std::path::Path;

use common::{Out, run_not_installed};
use sorcerer_leyline_testkit::TestRepo;

/// What `defs` says of the repository's one file at HEAD.
const INDEXED: &str = "indexed 1 files (1 parsed, 0 cached); skipped 0 large, 0 with \
                       non-UTF-8 paths, 0 symlinks, 0 submodules, 0 ignored\n";

/// What a command that indexes the history says of the repository's two commits.
const HISTORY: &str = "indexed history: 2 commits (2 processed, 0 already done), 5 events\n";

/// A repository of two commits: the second edits `f` and adds `g`, which calls it.
fn repo() -> TestRepo {
    let r = TestRepo::new();
    r.write("a.py", "def f():\n    return 1\n");
    r.commit("one");
    r.write(
        "a.py",
        "def f():\n    return 2\n\ndef g():\n    return f()\n",
    );
    r.commit("two");
    r
}

/// The names of the files in `dir`, sorted.
fn beside(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// `leyline -C <repo> --store <dir>/s.db <args>` as on a machine where no indexer is
/// installed, expecting `code`: the output and the files beside the store afterwards.
fn ask(r: &TestRepo, args: &[&str], code: i32) -> (Out, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let out = run_not_installed(&dir.path().join("s.db"), r, args, code, &[]);
    let files = beside(dir.path());
    (out, files)
}

/// Checks the whole of stderr, and the files beside the store.
fn pinned(got: &(Out, Vec<String>), stderr: &str, files: &[&str]) {
    let (out, made) = got;
    assert_eq!(out.stderr, stderr, "stderr");
    assert_eq!(
        made, files,
        "files beside the store; stderr: {}",
        out.stderr
    );
}

#[test]
fn show_says_what_it_indexed_then_fails() {
    let got = ask(&repo(), &["show", "nosuch"], 2);
    pinned(
        &got,
        &format!("{INDEXED}no definition matches nosuch\n"),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}

#[test]
fn lineage_says_what_history_it_indexed_then_fails() {
    let got = ask(&repo(), &["lineage", "nosuch"], 2);
    pinned(
        &got,
        &format!("{HISTORY}no definition matches nosuch\n"),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}

#[test]
fn defs_of_no_file_says_what_it_indexed_then_that_no_file_matches() {
    let r = repo();
    let got = ask(&r, &["defs", "no/such/dir", "--json"], 0);
    pinned(
        &got,
        &format!("{INDEXED}leyline: no indexed file matches no/such/dir\n"),
        &["s.db"],
    );
    let head = r.git(&["rev-parse", "HEAD"]);
    assert_eq!(
        got.0.stdout,
        format!(
            "{{\n  \"commit\": \"{head}\",\n  \"definitions\": [],\n  \"skipped\": {{\n    \
             \"large\": 0,\n    \"non_utf8_paths\": 0,\n    \"symlinks\": 0,\n    \
             \"submodules\": 0,\n    \"ignored\": 0\n  }}\n}}\n"
        )
    );
}

#[test]
fn dupes_of_no_file_says_what_history_it_indexed_then_that_no_file_matches() {
    let got = ask(&repo(), &["dupes", "no/such/dir"], 0);
    pinned(
        &got,
        &format!("{HISTORY}leyline: no indexed file matches no/such/dir\n"),
        &["s.db"],
    );
    assert_eq!(
        got.0.stdout,
        "Outside tests: 0 families, 0 definitions, 0 lines repeated\n\
         Tests: 0 families, 0 definitions, 0 lines repeated\n"
    );
}

#[test]
fn an_unknown_revision_fails_before_any_line_and_before_the_store_is_made() {
    let r = repo();
    for args in [
        &["changes", "f", "--since", "nosuchrev"][..],
        &["diff", "nosuchrev"][..],
        &["index", "HEAD", "nosuchrev"][..],
    ] {
        let got = ask(&r, args, 1);
        pinned(&got, "leyline: unknown revision: nosuchrev\n", &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

#[test]
fn defs_makes_no_dependency_file() {
    let got = ask(&repo(), &["defs"], 0);
    pinned(&got, INDEXED, &["s.db"]);
    assert_ne!(got.0.stdout, "");
}

#[test]
fn lineage_makes_no_dependency_file() {
    let got = ask(&repo(), &["lineage", "f"], 0);
    pinned(&got, HISTORY, &["s.db"]);
    assert_ne!(got.0.stdout, "");
}

#[test]
fn dupes_makes_no_dependency_file() {
    let got = ask(&repo(), &["dupes"], 0);
    pinned(&got, HISTORY, &["s.db"]);
    assert_eq!(
        got.0.stdout,
        "Outside tests: 0 families, 0 definitions, 0 lines repeated\n\
         Tests: 0 families, 0 definitions, 0 lines repeated\n"
    );
}

#[test]
fn changed_makes_no_dependency_file() {
    let got = ask(&repo(), &["changed", "HEAD~1", "HEAD"], 0);
    pinned(&got, HISTORY, &["s.db"]);
    assert_eq!(
        got.0.stdout,
        "body_changed  a.py:f\nadded  a.py:g\ncomplete\n"
    );
}

/// A question that needs the dependency half, asked at a commit with no indexer to be
/// found, fails with only the failure on stderr, and leaves the dependency file and no
/// store beside where the store would be.
#[test]
fn a_question_without_the_indexer_makes_only_the_dependency_file() {
    let r = repo();
    let cannot = "leyline: the dependency half cannot be had for python at HEAD: \
                  scip-python is not installed.\nRun `leyline setup`.\n";
    for args in [
        &["users", "f"][..],
        &["uses", "g"][..],
        &["reach", "g", "f"][..],
    ] {
        let got = ask(&r, args, 1);
        pinned(&got, cannot, &["s.deps.db"]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// `defs` makes the typed PATH a path from the repository's root only after it has
/// indexed the tree and said so: a PATH outside the repository fails after that line, with
/// the store made.
#[test]
fn defs_outside_the_repository_says_what_it_indexed_then_fails() {
    let got = ask(&repo(), &["defs", "../elsewhere"], 1);
    pinned(
        &got,
        &format!("{INDEXED}leyline: path is outside the repository: ../elsewhere\n"),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}

/// At `WORKTREE`, what the folder's reading held and left out is said first, then what
/// was indexed, then that the PATH is outside the repository.
#[test]
fn defs_of_the_folder_outside_the_repository_says_the_folder_then_the_index_then_fails() {
    let r = repo();
    r.write("a.py", "def f(:\n");
    r.write("b.py", "def h(:\n");
    let got = ask(&r, &["defs", "--at", "WORKTREE", "../elsewhere"], 1);
    pinned(
        &got,
        &format!(
            "working folder: held at HEAD's reading (a syntax error): a.py\n\
             working folder: not read (a syntax error, and not in HEAD): b.py\n\
             {INDEXED}leyline: path is outside the repository: ../elsewhere\n"
        ),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}

/// A revision that names no commit, a repository with none, and an ignore file that
/// cannot be read each end `defs` before any line and before the store is made.
#[test]
fn defs_fails_on_the_revision_or_the_ignore_file_before_any_line_and_the_store() {
    let got = ask(&repo(), &["defs", "--at", "nosuchrev"], 1);
    pinned(&got, "leyline: unknown revision: nosuchrev\n", &[]);
    assert_eq!(got.0.stdout, "");

    let got = ask(&TestRepo::new(), &["defs"], 1);
    pinned(&got, "leyline: the repository has no commits\n", &[]);
    assert_eq!(got.0.stdout, "");

    let ignore = tempfile::tempdir().unwrap();
    let file = ignore.path().join("ignore");
    std::fs::write(&file, b"\xff\xfe").unwrap();
    let file = file.to_str().unwrap();
    let got = ask(&repo(), &["--ignore-file", file, "defs"], 1);
    pinned(
        &got,
        &format!("leyline: cannot read the ignore file {file}: it is not UTF-8\n"),
        &[],
    );
    assert_eq!(got.0.stdout, "");
}

/// A store file that is not a database ends `defs` before any line, and is left as it was.
#[test]
fn defs_with_a_store_that_is_not_a_database_fails_before_any_line() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    std::fs::write(&store, "garbage\n").unwrap();
    let out = run_not_installed(&store, &repo(), &["defs"], 1, &[]);
    assert_eq!(
        out.stderr,
        "leyline: store database error: file is not a database\n"
    );
    assert_eq!(out.stdout, "");
    assert_eq!(beside(dir.path()), ["s.db"]);
    assert_eq!(std::fs::read(&store).unwrap(), b"garbage\n");
}

/// A file over its budget ends `defs` after the store is made and before the line that
/// says what was indexed.
#[test]
fn defs_with_a_file_over_its_budget_fails_after_the_store_is_made_before_any_line() {
    let got = ask(&repo(), &["--file-budget", "0.000000001", "defs"], 1);
    pinned(
        &got,
        "leyline: a.py took longer than 0.000000001 s to analyse; add it to .leyline/ignore, \
         or raise --file-budget\n",
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}
