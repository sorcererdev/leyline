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
