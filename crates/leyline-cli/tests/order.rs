//! The order of what a user can observe, pinned as the program gives it today: for each
//! command below, the whole of stderr, the exit code and the files beside the store, on a
//! small repository of two commits, with no indexer to be found. A change that moves a
//! line, a failure or a file made across another is told here.

mod common;

use std::path::Path;

use common::{History, Out, run_not_installed};
use sorcerer_leyline_deps::testing::{At, FakeIndex};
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

// ---- the dependency half, with the testkit's stand-in indexer ----

/// `def f` in `a.py`.
const F: &str = "def f():\n    return 1\n";
/// `b.py`: `g` calls `f` and `bad.k`.
const B_CALLS: &str = "from a import f\nimport bad\n\n\ndef g():\n    return f() + bad.k()\n";
/// `bad.py`: `k` calls `f`.
const BAD: &str = "from a import f\n\n\ndef k():\n    return f()\n";

/// One commit of `a.py`, `b.py` and `bad.py`, whose index the fake indexer gives, and
/// whose `.fake-fails.pyi` lists `fails`: the picky stand-in fails naming each in turn.
/// The index is what the indexer says of the tree without `bad.py`.
fn with_the_stand_in(fails: &[&str]) -> History {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let mut h = History::new();
    let files = [("a.py", F), ("b.py", B_CALLS)];
    for (path, text) in files.iter().chain(&[("bad.py", BAD)]) {
        h.write(path, text);
    }
    let list: String = fails.iter().map(|f| format!("{f}\n")).collect();
    h.write(".fake-fails.pyi", list);
    let index = FakeIndex::new(python, &files)
        .refer(At("b.py", "f", 2), "a.py:f")
        .module(At("b.py", "bad", 2), "bad")
        .scip();
    h.fake("one", index);
    h.commit("one");
    h
}

/// The first 12 digits of HEAD's id, as the line before a run names the commit.
fn short_head(h: &History) -> String {
    h.r.git(&["rev-parse", "HEAD"])[..12].to_string()
}

/// HEAD's tree, as the files beside the dependency file name it.
fn head_tree(h: &History) -> String {
    h.r.git(&["rev-parse", "HEAD^{tree}"])
}

/// The names of the files beside `h`'s store, sorted.
fn beside_store(h: &History) -> Vec<String> {
    beside(h.store().parent().unwrap())
}

/// What `show` says it indexed of the tree of `a.py`, `b.py` and `bad.py`: parsed the
/// first time, cached after.
fn indexed_three(parsed: bool) -> &'static str {
    if parsed {
        "indexed 3 files (3 parsed, 0 cached); skipped 0 large, 0 with non-UTF-8 paths, 0 \
         symlinks, 0 submodules, 0 ignored\n"
    } else {
        "indexed 3 files (0 parsed, 3 cached); skipped 0 large, 0 with non-UTF-8 paths, 0 \
         symlinks, 0 submodules, 0 ignored\n"
    }
}

/// What `index` says of the history of the one commit of [`with_the_stand_in`]: processed
/// the first time, already done after.
fn history_of_one(processed: bool) -> &'static str {
    if processed {
        "indexed history: 1 commits (1 processed, 0 already done), 6 events\n"
    } else {
        "indexed history: 1 commits (0 processed, 1 already done), 0 events\n"
    }
}

/// The line before the indexer runs on HEAD.
fn running(h: &History) -> String {
    format!("running scip-python on {}…\n", short_head(h))
}

/// The files beside the store after a run on HEAD's tree: its lock, then `others`, sorted.
fn with_the_lock(h: &History, others: &[&str]) -> Vec<String> {
    let mut files: Vec<String> = others.iter().map(|f| f.to_string()).collect();
    files.push(format!("lock-{}", head_tree(h)));
    files.sort();
    files
}

/// `index --deps` with the indexer found runs it once, saying so after the history, and
/// makes the dependency file and the tree's lock beside the store; asked again, it reads
/// what was stored and says nothing of the indexer.
#[test]
fn index_deps_with_the_indexer_runs_it_once_then_reads_what_it_stored() {
    let h = with_the_stand_in(&[]);
    let first = h.run_fake(&["index", "--deps"], 0);
    assert_eq!(
        first.stderr,
        format!("{}{}", history_of_one(true), running(&h))
    );
    let files = with_the_lock(&h, &["s.db", "s.deps.db"]);
    assert_eq!(beside_store(&h), files);
    let second = h.run_fake(&["index", "--deps"], 0);
    assert_eq!(second.stderr, history_of_one(false));
    assert_eq!(second.stdout, first.stdout);
    assert_eq!(beside_store(&h), files);
    assert_eq!(h.fake_runs(), 1);
}

/// `show` without `--deps` makes no dependency file when there is none, though the
/// indexer is found; with `--deps` it runs the indexer after saying what it indexed; and
/// without again it reads the half stored, saying nothing of the indexer.
#[test]
fn show_reads_the_half_stored_and_runs_the_indexer_only_with_deps() {
    let h = with_the_stand_in(&[]);
    let not_asked = h.run_fake(&["show", "b.py:g"], 0);
    assert_eq!(not_asked.stderr, indexed_three(true));
    assert_eq!(beside_store(&h), ["s.db"]);
    assert!(
        not_asked
            .stdout
            .ends_with("Dependencies: python: not stored for this commit.\n"),
        "{}",
        not_asked.stdout
    );
    let asked = h.run_fake(&["show", "b.py:g", "--deps"], 0);
    assert_eq!(
        asked.stderr,
        format!("{}{}", indexed_three(false), running(&h))
    );
    let files = with_the_lock(&h, &["s.db", "s.deps.db"]);
    assert_eq!(beside_store(&h), files);
    let stored = h.run_fake(&["show", "b.py:g"], 0);
    assert_eq!(stored.stderr, indexed_three(false));
    assert_eq!(stored.stdout, asked.stdout);
    assert_eq!(beside_store(&h), files);
    assert_eq!(h.fake_runs(), 1);
}

/// A question at a commit with the indexer found runs it, saying only that, and leaves
/// the dependency file and the tree's lock and no store; asked again, it says nothing.
#[test]
fn a_question_with_the_indexer_runs_it_and_makes_no_store() {
    let h = with_the_stand_in(&[]);
    let first = h.run_fake(&["users", "f"], 0);
    assert_eq!(first.stderr, running(&h));
    let files = with_the_lock(&h, &["s.deps.db"]);
    assert_eq!(beside_store(&h), files);
    let second = h.run_fake(&["users", "f"], 0);
    assert_eq!(second.stderr, "");
    assert_eq!(second.stdout, first.stdout);
    assert_eq!(beside_store(&h), files);
    assert_eq!(h.fake_runs(), 1);
}

/// An indexer that fails naming a file runs again without it, the line saying so after
/// the line of the first run; `index --deps` then names the file that keeps the error
/// output, which is beside the dependency file; `show --deps` and a question do not.
#[test]
fn an_indexer_that_fails_on_a_file_runs_again_and_index_names_the_error_file() {
    let again = "scip-python could not analyse bad.py; running it again without that file…\n";

    let h = with_the_stand_in(&["bad.py"]);
    let picky = h.picky();
    let out = h.run_with(&picky, &["index", "--deps"], 0);
    let tree = head_tree(&h);
    assert_eq!(
        out.stderr,
        format!(
            "{}{}{again}The indexer's error output is in errors-{tree}.txt beside the \
             dependency file.\n",
            history_of_one(true),
            running(&h),
        )
    );
    let errors = format!("errors-{tree}.txt");
    assert_eq!(
        beside_store(&h),
        with_the_lock(&h, &[&errors, "s.db", "s.deps.db"])
    );
    assert_eq!(h.fake_runs(), 2);

    let h = with_the_stand_in(&["bad.py"]);
    let picky = h.picky();
    let out = h.run_with(&picky, &["show", "b.py:g", "--deps"], 0);
    assert_eq!(
        out.stderr,
        format!("{}{}{again}", indexed_three(true), running(&h))
    );
    assert_eq!(
        beside_store(&h),
        with_the_lock(&h, &[&errors, "s.db", "s.deps.db"])
    );
    assert_eq!(h.fake_runs(), 2);

    let h = with_the_stand_in(&["bad.py"]);
    let picky = h.picky();
    let out = h.run_with(&picky, &["users", "f"], 0);
    assert_eq!(out.stderr, format!("{}{again}", running(&h)));
    assert_eq!(beside_store(&h), with_the_lock(&h, &[&errors, "s.deps.db"]));
    assert_eq!(h.fake_runs(), 2);
}

/// With no indexer to be found: `index --deps`, `show --deps` and `diff` make the
/// dependency file, then fail after what they indexed; `show` without `--deps` makes
/// none and says why in its answer.
#[test]
fn without_the_indexer_the_dependency_file_is_made_only_when_the_half_is_asked_to_run() {
    let r = repo();
    let setup = "scip-python is not installed.\nRun `leyline setup`";
    let got = ask(&r, &["index", "--deps"], 1);
    pinned(
        &got,
        &format!(
            "{HISTORY}leyline: the dependency half cannot be had for python at HEAD: \
             {setup}, or leave out --deps.\n"
        ),
        &["s.db", "s.deps.db"],
    );
    let got = ask(&r, &["show", "f", "--deps"], 1);
    pinned(
        &got,
        &format!(
            "{INDEXED}leyline: the dependency half cannot be had for python at HEAD: \
             {setup}, or leave out --deps.\n"
        ),
        &["s.db", "s.deps.db"],
    );
    let got = ask(&r, &["diff", "HEAD~1"], 1);
    pinned(
        &got,
        &format!(
            "{HISTORY}leyline: the dependency half cannot be had for python at HEAD~1: \
             {setup}, or pass --no-deps to compare without it.\n"
        ),
        &["s.db", "s.deps.db"],
    );
    let got = ask(&r, &["show", "f"], 0);
    pinned(&got, INDEXED, &["s.db"]);
    assert!(
        got.0
            .stdout
            .ends_with("Dependencies: python: scip-python is not installed.\n"),
        "{}",
        got.0.stdout
    );
}

/// A dependency file that is not a database makes the half unavailable, with the store's
/// reason, wherever it is opened: `index --deps --retry` fails on it before it would
/// forget a failure, as `index --deps` does when it asks the half; a question fails with
/// no line before; `show` without `--deps` says it in its answer. The file is left as it
/// was, and nothing runs.
#[test]
fn a_dependency_file_that_is_not_a_database_makes_the_half_unavailable() {
    let unusable = "leyline: the dependency half cannot be had for python at HEAD: the \
                    dependency file cannot be used: store database error: file is not a \
                    database.\n";
    let garbage = |h: &History| {
        let deps = h.store().parent().unwrap().join("s.deps.db");
        std::fs::write(&deps, "garbage\n").unwrap();
        deps
    };
    for args in [
        &["index", "--deps", "--retry", "HEAD"][..],
        &["index", "--deps"][..],
    ] {
        let h = with_the_stand_in(&[]);
        let deps = garbage(&h);
        let out = h.run_fake(args, 1);
        assert_eq!(
            out.stderr,
            format!("{}{unusable}Leave out --deps.\n", history_of_one(true)),
            "{args:?}"
        );
        assert_eq!(out.stdout, "");
        assert_eq!(beside_store(&h), ["s.db", "s.deps.db"]);
        assert_eq!(std::fs::read(&deps).unwrap(), b"garbage\n");
    }
    let h = with_the_stand_in(&[]);
    let deps = garbage(&h);
    let out = h.run_fake(&["users", "f"], 1);
    assert_eq!(out.stderr, unusable);
    assert_eq!(out.stdout, "");
    assert_eq!(beside_store(&h), ["s.deps.db"]);
    let out = h.run_fake(&["show", "b.py:g"], 0);
    assert_eq!(out.stderr, indexed_three(true));
    assert!(
        out.stdout.ends_with(
            "Dependencies: python: the dependency file cannot be used: store database \
             error: file is not a database.\n"
        ),
        "{}",
        out.stdout
    );
    assert_eq!(beside_store(&h), ["s.db", "s.deps.db"]);
    assert_eq!(std::fs::read(&deps).unwrap(), b"garbage\n");
    assert_eq!(h.fake_runs(), 0);
}
