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

// ---- `show` and `index`, each failure and each file made in its order ----

/// `show --deps` at `WORKTREE` is refused before the repository is read, and a revision
/// that names no commit ends `show` before any line and before the store is made, with
/// `--deps` or without.
#[test]
fn show_fails_on_the_refusal_or_the_revision_before_any_line_and_the_store() {
    let r = repo();
    let got = ask(&r, &["show", "f", "--deps", "--at", "WORKTREE"], 1);
    pinned(&got, "leyline: --deps cannot be asked of WORKTREE\n", &[]);
    assert_eq!(got.0.stdout, "");
    for args in [
        &["show", "f", "--at", "nosuchrev"][..],
        &["show", "f", "--deps", "--at", "nosuchrev"][..],
    ] {
        let got = ask(&r, args, 1);
        pinned(&got, "leyline: unknown revision: nosuchrev\n", &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// A target that names no definition ends `show --deps` after what was indexed and
/// before the dependency half is asked: no dependency file is made.
#[test]
fn show_deps_of_no_definition_fails_before_the_half_is_asked() {
    let got = ask(&repo(), &["show", "nosuch", "--deps"], 2);
    pinned(
        &got,
        &format!("{INDEXED}no definition matches nosuch\n"),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}

/// `show` gives no lineage while the history is not indexed, and the lineage once it is;
/// it never says it indexed history, and makes no dependency file.
#[test]
fn show_gives_the_lineage_only_once_the_history_is_indexed() {
    let r = repo();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    let before = run_not_installed(&store, &r, &["show", "f"], 0, &[]);
    assert_eq!(before.stderr, INDEXED);
    assert!(
        before.stdout.contains("\nlineage   -\n"),
        "{}",
        before.stdout
    );
    let index = run_not_installed(&store, &r, &["index"], 0, &[]);
    assert_eq!(index.stderr, HISTORY);
    let after = run_not_installed(&store, &r, &["show", "f"], 0, &[]);
    assert_eq!(
        after.stderr,
        INDEXED.replace("(1 parsed, 0 cached)", "(0 parsed, 1 cached)")
    );
    assert!(
        !after.stdout.contains("\nlineage   -\n"),
        "{}",
        after.stdout
    );
    assert_eq!(beside(dir.path()), ["s.db"]);
}

/// At `WORKTREE`, `show` says what the folder's reading held and left out, then what was
/// indexed, asks no dependency half and says why in its answer; with the history indexed,
/// the folder's step gives the lineage, and nothing more is said.
#[test]
fn show_at_the_folder_says_the_folder_then_the_index_and_asks_no_half() {
    let r = repo();
    r.write("a.py", "def f(:\n");
    r.write("b.py", "def h(:\n");
    let folder = "working folder: held at HEAD's reading (a syntax error): a.py\n\
                  working folder: not read (a syntax error, and not in HEAD): b.py\n";
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    let not_asked = "Dependencies: python: not asked for the working folder: ask users and \
                     uses.\n";
    let out = run_not_installed(&store, &r, &["show", "f", "--at", "WORKTREE"], 0, &[]);
    assert_eq!(out.stderr, format!("{folder}{INDEXED}"));
    assert!(out.stdout.contains("\nlineage   -\n"), "{}", out.stdout);
    assert!(out.stdout.ends_with(not_asked), "{}", out.stdout);
    assert_eq!(beside(dir.path()), ["s.db"]);
    let index = run_not_installed(&store, &r, &["index"], 0, &[]);
    assert_eq!(index.stderr, HISTORY);
    let out = run_not_installed(&store, &r, &["show", "f", "--at", "WORKTREE"], 0, &[]);
    assert_eq!(
        out.stderr,
        format!(
            "{folder}{}",
            INDEXED.replace("(1 parsed, 0 cached)", "(0 parsed, 1 cached)")
        )
    );
    assert!(!out.stdout.contains("\nlineage   -\n"), "{}", out.stdout);
    assert!(out.stdout.ends_with(not_asked), "{}", out.stdout);
    assert_eq!(beside(dir.path()), ["s.db"]);
}

/// `index` without `--deps` says the history it indexed, prints nothing, and makes no
/// dependency file.
#[test]
fn index_says_the_history_and_makes_no_dependency_file() {
    let got = ask(&repo(), &["index", "HEAD"], 0);
    pinned(&got, HISTORY, &["s.db"]);
    assert_eq!(got.0.stdout, "");
}

/// `index` refuses `WORKTREE` among its revisions before it resolves any of them, and a
/// revision that names no commit ends `index --deps` before any line and before the
/// store is made.
#[test]
fn index_refuses_worktree_before_resolving_and_fails_on_a_revision_before_the_store() {
    let r = repo();
    let refused = "leyline: WORKTREE can be read with --at, or as the second revision of \
                   changed and diff\n";
    for args in [
        &["index", "WORKTREE"][..],
        &["index", "nosuchrev", "WORKTREE"][..],
        &["index", "--deps", "HEAD", "WORKTREE"][..],
    ] {
        let got = ask(&r, args, 1);
        pinned(&got, refused, &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
    for args in [
        &["index", "--deps", "nosuchrev"][..],
        &["index", "--deps", "--retry", "HEAD", "nosuchrev"][..],
    ] {
        let got = ask(&r, args, 1);
        pinned(&got, "leyline: unknown revision: nosuchrev\n", &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// `index --deps` asks a commit named twice once, under the name it was first given:
/// the indexer runs once, and the text has one line, for that name.
#[test]
fn index_deps_asks_a_commit_named_twice_once_under_its_first_name() {
    let h = with_the_stand_in(&[]);
    let head = h.r.git(&["rev-parse", "HEAD"]);
    let out = h.run_fake(&["index", "--deps", "HEAD", &head], 0);
    assert_eq!(
        out.stderr,
        format!("{}{}", history_of_one(true), running(&h))
    );
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(lines.len(), 1, "{}", out.stdout);
    assert!(
        lines[0].starts_with("HEAD: Dependencies: python by scip-python "),
        "{}",
        out.stdout
    );
    assert_eq!(beside_store(&h), with_the_lock(&h, &["s.db", "s.deps.db"]));
    assert_eq!(h.fake_runs(), 1);
}

/// `index --deps --retry` forgets only what failed: after a run that left a file out
/// and succeeded, the half stored is read again, nothing is said of the indexer, and the
/// answer is the same.
#[test]
fn index_deps_retry_reads_a_half_stored_after_a_run_that_left_a_file_out() {
    let again = "scip-python could not analyse bad.py; running it again without that file…\n";
    let h = with_the_stand_in(&["bad.py"]);
    let picky = h.picky();
    let tree = head_tree(&h);
    let kept =
        format!("The indexer's error output is in errors-{tree}.txt beside the dependency file.\n");
    let first = h.run_with(&picky, &["index", "--deps", "--retry"], 0);
    assert_eq!(
        first.stderr,
        format!("{}{}{again}{kept}", history_of_one(true), running(&h))
    );
    let retried = h.run_with(&picky, &["index", "--deps", "--retry"], 0);
    assert_eq!(retried.stderr, history_of_one(false));
    assert_eq!(retried.stdout, first.stdout);
    let errors = format!("errors-{tree}.txt");
    assert_eq!(
        beside_store(&h),
        with_the_lock(&h, &[&errors, "s.db", "s.deps.db"])
    );
    assert_eq!(h.fake_runs(), 2);
}

/// `index --deps --retry` after a run that failed forgets the failure before it asks the
/// half, so the indexer runs again, saying so after the history, and the error file is
/// named again before the failure; without `--retry` the failure remembered fails at once.
#[test]
fn index_deps_retry_runs_the_indexer_again_after_a_failure() {
    let h = with_the_stand_in(&[]);
    let failing = h.failing("cannot read the project");
    let first = h.run_with(&failing, &["index", "--deps"], 1);
    let remembered = h.run_with(&failing, &["index", "--deps"], 1);
    let retried = h.run_with(&failing, &["index", "--deps", "--retry"], 1);
    let tree = head_tree(&h);
    let kept =
        format!("The indexer's error output is in errors-{tree}.txt beside the dependency file.\n");
    let cannot = "leyline: the dependency half cannot be had for python at HEAD: scip-python";
    let failed = format!("{cannot} failed: cannot read the project.\nLeave out --deps.\n");
    assert_eq!(
        first.stderr,
        format!("{}{}{kept}{failed}", history_of_one(true), running(&h))
    );
    assert_eq!(
        remembered.stderr,
        format!(
            "{}{cannot} failed when it last ran on this tree: cannot read the project.\n\
             Run `leyline index --deps --retry HEAD` to run it again, or leave out --deps.\n",
            history_of_one(false)
        )
    );
    assert_eq!(
        retried.stderr,
        format!("{}{}{kept}{failed}", history_of_one(false), running(&h))
    );
    for out in [&first, &remembered, &retried] {
        assert_eq!(out.stdout, "");
    }
    let errors = format!("errors-{tree}.txt");
    assert_eq!(
        beside_store(&h),
        with_the_lock(&h, &[&errors, "s.db", "s.deps.db"])
    );
    assert_eq!(h.fake_runs(), 2);
}

/// A store file that is not a database ends `show` and `index` before any line, with
/// `--deps` or without, and is left as it was: no dependency file is made.
#[test]
fn show_and_index_with_a_store_that_is_not_a_database_fail_before_any_line() {
    let r = repo();
    for args in [
        &["show", "f"][..],
        &["show", "f", "--deps"][..],
        &["index"][..],
        &["index", "--deps"][..],
    ] {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("s.db");
        std::fs::write(&store, "garbage\n").unwrap();
        let out = run_not_installed(&store, &r, args, 1, &[]);
        assert_eq!(
            out.stderr, "leyline: store database error: file is not a database\n",
            "{args:?}"
        );
        assert_eq!(out.stdout, "", "{args:?}");
        assert_eq!(beside(dir.path()), ["s.db"], "{args:?}");
        assert_eq!(std::fs::read(&store).unwrap(), b"garbage\n", "{args:?}");
    }
}

/// A file over its budget ends `show` (with `--deps` or without) and `index` after the
/// store is made and before any line: neither what was indexed nor the history is said.
#[test]
fn show_and_index_with_a_file_over_its_budget_fail_after_the_store_is_made_before_any_line() {
    let r = repo();
    for args in [
        &["--file-budget", "0.000000001", "show", "f"][..],
        &["--file-budget", "0.000000001", "show", "f", "--deps"][..],
        &["--file-budget", "0.000000001", "index"][..],
        &["--file-budget", "0.000000001", "index", "--deps"][..],
    ] {
        let got = ask(&r, args, 1);
        pinned(
            &got,
            "leyline: a.py took longer than 0.000000001 s to analyse; add it to \
             .leyline/ignore, or raise --file-budget\n",
            &["s.db"],
        );
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// An ignore file that cannot be read ends `show` and `index` before any line and before
/// the store is made, with `--deps` or without.
#[test]
fn show_and_index_with_an_unreadable_ignore_file_fail_before_any_line_and_the_store() {
    let r = repo();
    let ignore = tempfile::tempdir().unwrap();
    let file = ignore.path().join("ignore");
    std::fs::write(&file, b"\xff\xfe").unwrap();
    let file = file.to_str().unwrap();
    for args in [
        &["--ignore-file", file, "show", "f"][..],
        &["--ignore-file", file, "show", "f", "--deps"][..],
        &["--ignore-file", file, "index"][..],
        &["--ignore-file", file, "index", "--deps"][..],
    ] {
        let got = ask(&r, args, 1);
        pinned(
            &got,
            &format!("leyline: cannot read the ignore file {file}: it is not UTF-8\n"),
            &[],
        );
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

// ---- `lineage`, `changes`, `origin` and `copies`, each failure and each file made in its order ----

/// The four commands that answer from the indexed history, each asked of `f`.
const OF_THE_HISTORY: [&str; 4] = ["lineage", "changes", "origin", "copies"];

/// A revision that names no commit ends each of the four before any line and before the
/// store is made; `changes --since WORKTREE` is refused before `--at` is resolved.
#[test]
fn the_history_commands_fail_on_the_refusal_or_the_revision_before_any_line_and_the_store() {
    let r = repo();
    for command in OF_THE_HISTORY {
        let got = ask(&r, &[command, "f", "--at", "nosuchrev"], 1);
        pinned(&got, "leyline: unknown revision: nosuchrev\n", &[]);
        assert_eq!(got.0.stdout, "", "{command}");
    }
    for args in [
        &["changes", "f", "--since", "WORKTREE"][..],
        &["changes", "f", "--since", "WORKTREE", "--at", "nosuchrev"][..],
    ] {
        let got = ask(&r, args, 1);
        pinned(
            &got,
            "leyline: WORKTREE can be read with --at, or as the second revision of changed \
             and diff\n",
            &[],
        );
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// A target that names no definition, or several, ends each of the four with code 2
/// after the history is said, with the store made.
#[test]
fn the_history_commands_of_no_definition_or_several_fail_after_the_history() {
    let r = repo();
    for command in OF_THE_HISTORY {
        let got = ask(&r, &[command, "nosuch"], 2);
        pinned(
            &got,
            &format!("{HISTORY}no definition matches nosuch\n"),
            &["s.db"],
        );
        assert_eq!(got.0.stdout, "", "{command}");
    }
    let two = TestRepo::new();
    two.write("a.py", "def f():\n    return 1\n")
        .write("b.py", "def f():\n    return 3\n");
    two.commit("one");
    for command in OF_THE_HISTORY {
        let got = ask(&two, &[command, "f"], 2);
        pinned(
            &got,
            "indexed history: 1 commits (1 processed, 0 already done), 4 events\n\
             f matches 2 definitions:\n  a.py:f\n  b.py:f\n",
            &["s.db"],
        );
        assert_eq!(got.0.stdout, "", "{command}");
    }
}

/// Each of the four, answered, says only the history it indexed and makes only the
/// store, as text or JSON.
#[test]
fn the_history_commands_say_the_history_and_make_only_the_store() {
    let r = repo();
    for args in [
        &["lineage", "f", "--json"][..],
        &["changes", "f"][..],
        &["changes", "f", "--json"][..],
        &["changes", "f", "--since", "HEAD~1"][..],
        &["origin", "f"][..],
        &["origin", "f", "--json"][..],
        &["copies", "f"][..],
        &["copies", "f", "--json"][..],
    ] {
        let got = ask(&r, args, 0);
        pinned(&got, HISTORY, &["s.db"]);
        assert_ne!(got.0.stdout, "", "{args:?}");
    }
}

/// A store file that is not a database ends each of the four before any line, and is
/// left as it was.
#[test]
fn the_history_commands_with_a_store_that_is_not_a_database_fail_before_any_line() {
    let r = repo();
    for command in OF_THE_HISTORY {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("s.db");
        std::fs::write(&store, "garbage\n").unwrap();
        let out = run_not_installed(&store, &r, &[command, "f"], 1, &[]);
        assert_eq!(
            out.stderr, "leyline: store database error: file is not a database\n",
            "{command}"
        );
        assert_eq!(out.stdout, "", "{command}");
        assert_eq!(beside(dir.path()), ["s.db"], "{command}");
        assert_eq!(std::fs::read(&store).unwrap(), b"garbage\n", "{command}");
    }
}

/// A file over its budget ends each of the four after the store is made and before the
/// history is said.
#[test]
fn the_history_commands_with_a_file_over_its_budget_fail_after_the_store_is_made() {
    let r = repo();
    for command in OF_THE_HISTORY {
        let got = ask(&r, &["--file-budget", "0.000000001", command, "f"], 1);
        pinned(
            &got,
            "leyline: a.py took longer than 0.000000001 s to analyse; add it to \
             .leyline/ignore, or raise --file-budget\n",
            &["s.db"],
        );
        assert_eq!(got.0.stdout, "", "{command}");
    }
}

/// An ignore file that cannot be read ends each of the four before any line and before
/// the store is made.
#[test]
fn the_history_commands_with_an_unreadable_ignore_file_fail_before_any_line_and_the_store() {
    let r = repo();
    let ignore = tempfile::tempdir().unwrap();
    let file = ignore.path().join("ignore");
    std::fs::write(&file, b"\xff\xfe").unwrap();
    let file = file.to_str().unwrap();
    for command in OF_THE_HISTORY {
        let got = ask(&r, &["--ignore-file", file, command, "f"], 1);
        pinned(
            &got,
            &format!("leyline: cannot read the ignore file {file}: it is not UTF-8\n"),
            &[],
        );
        assert_eq!(got.0.stdout, "", "{command}");
    }
}

/// At `WORKTREE`, each of the four says first what the folder's reading left out, then
/// the history; `changes --since` resolves `--at` first, so the folder is said before a
/// `--since` that names no commit fails, with no store; and a target that names nothing
/// fails after both lines.
#[test]
fn the_history_commands_at_the_folder_say_the_folder_then_the_history() {
    let r = repo();
    r.write("bad.py", "def (:\n");
    let folder = "working folder: not read (a syntax error, and not in HEAD): bad.py\n";
    for command in OF_THE_HISTORY {
        let got = ask(&r, &[command, "f", "--at", "WORKTREE"], 0);
        pinned(&got, &format!("{folder}{HISTORY}"), &["s.db"]);
        assert_ne!(got.0.stdout, "", "{command}");
    }
    let got = ask(
        &r,
        &["changes", "f", "--at", "WORKTREE", "--since", "nosuchrev"],
        1,
    );
    pinned(
        &got,
        &format!("{folder}leyline: unknown revision: nosuchrev\n"),
        &[],
    );
    assert_eq!(got.0.stdout, "");
    let got = ask(&r, &["lineage", "nosuch", "--at", "WORKTREE"], 2);
    pinned(
        &got,
        &format!("{folder}{HISTORY}no definition matches nosuch\n"),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}

// ---- `dupes`, each failure and each file made in its order ----

/// What `dupes` prints of a repository with no family, as text.
const NO_FAMILY: &str = "Outside tests: 0 families, 0 definitions, 0 lines repeated\n\
                         Tests: 0 families, 0 definitions, 0 lines repeated\n";

/// `dupes` makes the typed PATH a path from the repository's root first: a PATH outside
/// the repository fails before the revision is resolved, before the folder is read, and
/// before any line and the store.
#[test]
fn dupes_outside_the_repository_fails_before_the_revision_any_line_and_the_store() {
    let r = repo();
    r.write("bad.py", "def (:\n");
    for args in [
        &["dupes", "../elsewhere"][..],
        &["dupes", "--at", "nosuchrev", "../elsewhere"][..],
        &["dupes", "--at", "WORKTREE", "../elsewhere"][..],
        &["dupes", "--json", "../elsewhere"][..],
    ] {
        let got = ask(&r, args, 1);
        pinned(
            &got,
            "leyline: path is outside the repository: ../elsewhere\n",
            &[],
        );
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// A revision that names no commit, a repository with none, and an ignore file that
/// cannot be read each end `dupes` before any line and before the store is made; the
/// ignore file is read before the PATH is looked at.
#[test]
fn dupes_fails_on_the_revision_or_the_ignore_file_before_any_line_and_the_store() {
    let got = ask(&repo(), &["dupes", "--at", "nosuchrev"], 1);
    pinned(&got, "leyline: unknown revision: nosuchrev\n", &[]);
    assert_eq!(got.0.stdout, "");

    let got = ask(&TestRepo::new(), &["dupes"], 1);
    pinned(&got, "leyline: the repository has no commits\n", &[]);
    assert_eq!(got.0.stdout, "");

    let ignore = tempfile::tempdir().unwrap();
    let file = ignore.path().join("ignore");
    std::fs::write(&file, b"\xff\xfe").unwrap();
    let file = file.to_str().unwrap();
    for args in [
        &["--ignore-file", file, "dupes"][..],
        &["--ignore-file", file, "dupes", "../elsewhere"][..],
    ] {
        let got = ask(&repo(), args, 1);
        pinned(
            &got,
            &format!("leyline: cannot read the ignore file {file}: it is not UTF-8\n"),
            &[],
        );
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// A store file that is not a database ends `dupes` before any line, and is left as it
/// was.
#[test]
fn dupes_with_a_store_that_is_not_a_database_fails_before_any_line() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    std::fs::write(&store, "garbage\n").unwrap();
    let out = run_not_installed(&store, &repo(), &["dupes"], 1, &[]);
    assert_eq!(
        out.stderr,
        "leyline: store database error: file is not a database\n"
    );
    assert_eq!(out.stdout, "");
    assert_eq!(beside(dir.path()), ["s.db"]);
    assert_eq!(std::fs::read(&store).unwrap(), b"garbage\n");
}

/// A file over its budget while the history is indexed ends `dupes` after the store is
/// made and before the history is said.
#[test]
fn dupes_with_a_file_over_its_budget_in_the_index_fails_before_the_history_is_said() {
    let got = ask(&repo(), &["--file-budget", "0.000000001", "dupes"], 1);
    pinned(
        &got,
        "leyline: a.py took longer than 0.000000001 s to analyse; add it to \
         .leyline/ignore, or raise --file-budget\n",
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}

/// With the history already indexed, a file over its budget while the definitions are
/// gathered (each file is parsed again there) ends `dupes` after the history is said, in
/// the words the index uses, as text or JSON. A budget of a nanosecond is spent before
/// any file is parsed.
#[test]
fn dupes_with_a_file_over_its_budget_in_the_gathering_fails_after_the_history_is_said() {
    let r = repo();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    run_not_installed(&store, &r, &["dupes"], 0, &[]);
    for args in [
        &["--file-budget", "0.000000001", "dupes"][..],
        &["--file-budget", "0.000000001", "dupes", "--json"][..],
    ] {
        let out = run_not_installed(&store, &r, args, 1, &[]);
        assert_eq!(
            out.stderr,
            "indexed history: 2 commits (0 processed, 2 already done), 0 events\n\
             leyline: a.py took longer than 0.000000001 s to analyse; add it to \
             .leyline/ignore, or raise --file-budget\n",
            "{args:?}"
        );
        assert_eq!(out.stdout, "", "{args:?}");
        assert_eq!(beside(dir.path()), ["s.db"], "{args:?}");
    }
}

/// At `WORKTREE`, `dupes` says first what the folder's reading left out, then the
/// history, then that no file matches the PATH; it makes only the store.
#[test]
fn dupes_at_the_folder_says_the_folder_then_the_history_then_no_file() {
    let r = repo();
    r.write("bad.py", "def (:\n");
    let folder = "working folder: not read (a syntax error, and not in HEAD): bad.py\n";
    let got = ask(&r, &["dupes", "--at", "WORKTREE"], 0);
    pinned(&got, &format!("{folder}{HISTORY}"), &["s.db"]);
    assert_eq!(got.0.stdout, NO_FAMILY);
    let got = ask(&r, &["dupes", "--at", "WORKTREE", "no/such"], 0);
    pinned(
        &got,
        &format!("{folder}{HISTORY}leyline: no indexed file matches no/such\n"),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, NO_FAMILY);
}

/// `dupes --json` says only the history and makes only the store.
#[test]
fn dupes_as_json_says_the_history_and_makes_only_the_store() {
    let r = repo();
    let got = ask(&r, &["dupes", "--json"], 0);
    pinned(&got, HISTORY, &["s.db"]);
    let head = r.git(&["rev-parse", "HEAD"]);
    let empty = "{\n    \"families\": [],\n    \"definitions\": 0,\n    \"lines_repeated\": 0\n  }";
    assert_eq!(
        got.0.stdout,
        format!("{{\n  \"commit\": \"{head}\",\n  \"code\": {empty},\n  \"tests\": {empty}\n}}\n")
    );
}

// ---- `users`, `uses` and `reach`, each failure and each file made in its order ----

/// `b.py`: `g` calls `f`.
const G_CALLS: &str = "from a import f\n\n\ndef g():\n    return f()\n";
/// A file of a language with no indexer.
const NO_INDEXER: &str = "module Q where\n\nqq :: Int\nqq = 1\n";
/// What the folder's reading says of a new Python file that does not parse.
const NOT_PARSED: &str = "working folder: not read (a syntax error, and not in HEAD): bad.py\n";

/// One commit of `a.py` and `b.py`, where `g` calls `f`, with `python` more Python files
/// in the index the fake indexer gives, and `others` beside them in no index.
fn questioned(python: &[(&str, &str)], others: &[(&str, &str)]) -> History {
    let language = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let mut h = History::new();
    let mut files = vec![("a.py", F), ("b.py", G_CALLS)];
    files.extend_from_slice(python);
    for (path, text) in files.iter().chain(others) {
        h.write(path, text);
    }
    let index = FakeIndex::new(language, &files)
        .refer(At("b.py", "f", 2), "a.py:f")
        .scip();
    h.fake("one", index);
    h.commit("one");
    h
}

/// Runs `args` with the fake indexer, expecting `code`, and checks the whole of stderr
/// and the files beside the store; gives stdout.
fn asked_of(h: &History, args: &[&str], code: i32, stderr: &str, files: &[String]) -> String {
    let out = h.run_fake(args, code);
    assert_eq!(out.stderr, stderr, "{args:?}");
    assert_eq!(beside_store(h), files, "{args:?}");
    out.stdout
}

/// A revision that names no commit, a repository with none and an ignore file that cannot
/// be read each end the three questions before any line, the dependency file and the
/// store; at `WORKTREE` too.
#[test]
fn the_questions_fail_on_the_revision_or_the_ignore_file_before_any_line_and_the_files() {
    let ignore = tempfile::tempdir().unwrap();
    let file = ignore.path().join("ignore");
    std::fs::write(&file, b"\xff\xfe").unwrap();
    let file = file.to_str().unwrap();
    let unreadable = format!("leyline: cannot read the ignore file {file}: it is not UTF-8\n");
    for question in [&["users", "f"][..], &["uses", "g"], &["reach", "g", "f"]] {
        let at = |rev: &'static str| [question, &["--at", rev]].concat();
        let got = ask(&repo(), &at("nosuchrev"), 1);
        pinned(&got, "leyline: unknown revision: nosuchrev\n", &[]);
        assert_eq!(got.0.stdout, "");
        for rev in ["HEAD", "WORKTREE"] {
            let got = ask(&TestRepo::new(), &at(rev), 1);
            pinned(&got, "leyline: the repository has no commits\n", &[]);
            assert_eq!(got.0.stdout, "");
            let got = ask(
                &repo(),
                &[&["--ignore-file", file][..], &at(rev)].concat(),
                1,
            );
            pinned(&got, &unreadable, &[]);
            assert_eq!(got.0.stdout, "");
        }
    }
}

/// With no indexer to be found, at `WORKTREE` the folder's reading is said, then HEAD's
/// half cannot be had: only the dependency file is made. A dependency file that is not a
/// database fails each question at a commit with no line before, and at `WORKTREE` after
/// the folder's reading; nothing runs, and the file is left as it was.
#[test]
fn the_questions_without_a_half_fail_before_the_store_is_made() {
    let r = repo();
    r.write("bad.py", "def (:\n");
    let cannot = "leyline: the dependency half cannot be had for python at HEAD: \
                  scip-python is not installed.\nRun `leyline setup`.\n";
    for question in [&["users", "f"][..], &["uses", "g"], &["reach", "g", "f"]] {
        let got = ask(&r, &[question, &["--at", "WORKTREE"]].concat(), 1);
        pinned(&got, &format!("{NOT_PARSED}{cannot}"), &["s.deps.db"]);
        assert_eq!(got.0.stdout, "");
    }
    let unusable = "leyline: the dependency half cannot be had for python at HEAD: the \
                    dependency file cannot be used: store database error: file is not a \
                    database.\n";
    let h = questioned(&[], &[]);
    let deps = h.store().parent().unwrap().join("s.deps.db");
    std::fs::write(&deps, "garbage\n").unwrap();
    h.write("bad.py", "def (:\n");
    let files = ["s.deps.db".to_string()];
    for question in [&["users", "f"][..], &["uses", "g"], &["reach", "g", "f"]] {
        asked_of(&h, question, 1, unusable, &files);
        let at_folder = [question, &["--at", "WORKTREE"]].concat();
        asked_of(
            &h,
            &at_folder,
            1,
            &format!("{NOT_PARSED}{unusable}"),
            &files,
        );
    }
    assert_eq!(std::fs::read(&deps).unwrap(), b"garbage\n");
    assert_eq!(h.fake_runs(), 0);
}

/// At a commit, each question runs the indexer once, saying only that, then finds its
/// targets: one that names no definition or several fails, exit 2, `reach`'s first target
/// before its second; `users` of a module is refused; `uses` and `reach` of one answer.
/// No store is made, in text or in JSON.
#[test]
fn the_questions_at_a_commit_find_their_targets_after_the_indexer_and_make_no_store() {
    let h = questioned(&[("c.py", F)], &[]);
    let files = with_the_lock(&h, &["s.deps.db"]);
    let none = "no definition matches nosuch\n";
    asked_of(
        &h,
        &["users", "nosuch"],
        2,
        &format!("{}{none}", running(&h)),
        &files,
    );
    asked_of(&h, &["uses", "nosuch"], 2, none, &files);
    asked_of(&h, &["reach", "nosuch", "nowhere"], 2, none, &files);
    let nowhere = "no definition matches nowhere\n";
    asked_of(&h, &["reach", "g", "nowhere"], 2, nowhere, &files);
    let several = "f matches 2 definitions:\n  a.py:f\n  c.py:f\n";
    for question in [&["users", "f"][..], &["uses", "f"], &["reach", "g", "f"]] {
        asked_of(&h, question, 2, several, &files);
    }
    let module = "leyline: b.py is a module; users answers for a definition, not for a module\n";
    asked_of(&h, &["users", "b.py"], 2, module, &files);
    asked_of(&h, &["users", "b.py", "../elsewhere"], 2, module, &files);
    asked_of(&h, &["users", "nosuch", "../elsewhere"], 2, none, &files);
    for question in [
        &["users", "b.py:g"][..],
        &["users", "b.py:g", "--json"],
        &["uses", "b.py"],
        &["uses", "b.py:g", "--json"],
        &["reach", "b.py:g", "a.py:f"],
        &["reach", "b.py:g", "a.py:f", "--json"],
    ] {
        assert_ne!(asked_of(&h, question, 0, "", &files), "", "{question:?}");
    }
    assert_eq!(h.fake_runs(), 1);
}

/// `users` makes its PATH a path from the repository's root after it has found its
/// target: a PATH outside the repository fails then, and one under which no file is read
/// fails after, exit 2, naming the revision as typed; the root is as no PATH. At a commit
/// no store is made; at `WORKTREE` the folder's reading, the indexer and the history are
/// said first, and the store is made.
#[test]
fn users_makes_its_path_from_the_root_after_finding_its_target() {
    let h = questioned(&[], &[]);
    let files = with_the_lock(&h, &["s.deps.db"]);
    let outside = "leyline: path is outside the repository: ../elsewhere\n";
    let first = format!("{}{outside}", running(&h));
    asked_of(&h, &["users", "a.py:f", "../elsewhere"], 1, &first, &files);
    let at = |rev: &str| format!("leyline: no file read at {rev} matches no/such\n");
    asked_of(&h, &["users", "a.py:f", "no/such"], 2, &at("HEAD"), &files);
    let head = h.r.git(&["rev-parse", "HEAD"]);
    let typed = [
        &["users", "a.py:f", "no/such", "--at"][..],
        &[head.as_str()],
    ]
    .concat();
    asked_of(&h, &typed, 2, &at(&head), &files);
    assert_ne!(asked_of(&h, &["users", "a.py:f", "."], 0, "", &files), "");

    h.write("bad.py", "def (:\n");
    let files = with_the_lock(&h, &["s.db", "s.deps.db"]);
    let history = "indexed history: 1 commits (1 processed, 0 already done), 4 events\n";
    let folder = |args: &[&str], code: i32, then: &str, history: &str| {
        let args = [args, &["--at", "WORKTREE"]].concat();
        asked_of(
            &h,
            &args,
            code,
            &format!("{NOT_PARSED}{history}{then}"),
            &files,
        )
    };
    folder(&["users", "a.py:f", "../elsewhere"], 1, outside, history);
    let history = "indexed history: 1 commits (0 processed, 1 already done), 0 events\n";
    folder(&["users", "a.py:f", "no/such"], 2, &at("WORKTREE"), history);
    assert_ne!(folder(&["users", "a.py:f", "."], 0, "", history), "");
}

/// At a commit, a target that no table holds when a language with no indexer has a file
/// is looked for among that language's definitions, read from the store, which is made
/// then and only then: one found there fails saying it has no indexer, none fails as
/// `show` would; a store that is not a database, or a file over its budget, fails in its
/// place.
#[test]
fn the_questions_at_a_commit_make_the_store_only_to_say_a_language_has_no_indexer() {
    let h = questioned(&[], &[("q.hs", NO_INDEXER)]);
    let files = with_the_lock(&h, &["s.deps.db"]);
    asked_of(&h, &["users", "a.py:f"], 0, &running(&h), &files);
    let files = with_the_lock(&h, &["s.db", "s.deps.db"]);
    let qq = "leyline: q.hs:qq is in a language with no indexer; this question needs the \
              dependency half\n";
    asked_of(&h, &["users", "qq"], 2, qq, &files);
    asked_of(&h, &["uses", "q.hs:qq"], 2, qq, &files);
    asked_of(&h, &["reach", "qq", "f"], 2, qq, &files);
    asked_of(&h, &["reach", "f", "qq"], 2, qq, &files);
    let none = "no definition matches nosuch\n";
    asked_of(&h, &["users", "nosuch"], 2, none, &files);

    let h = questioned(&[], &[("q.hs", NO_INDEXER)]);
    std::fs::write(h.store(), "garbage\n").unwrap();
    let foreign = "leyline: store database error: file is not a database\n";
    let files = with_the_lock(&h, &["s.db", "s.deps.db"]);
    asked_of(
        &h,
        &["users", "qq"],
        1,
        &format!("{}{foreign}", running(&h)),
        &files,
    );
    asked_of(&h, &["reach", "f", "nosuch"], 1, foreign, &files);
    assert_eq!(std::fs::read(h.store()).unwrap(), b"garbage\n");

    // A file over its budget makes HEAD's half one that cannot be had before any target
    // is looked for.
    let h = questioned(&[], &[("q.hs", NO_INDEXER)]);
    let over = "leyline: the dependency half cannot be had for python at HEAD: a.py took \
                longer than 0.000000001 s to analyse; add it to .leyline/ignore, or raise \
                --file-budget.\n";
    let args = ["--file-budget", "0.000000001", "uses", "qq"];
    let files = with_the_lock(&h, &["s.deps.db"]);
    asked_of(&h, &args, 1, &format!("{}{over}", running(&h)), &files);
}

/// At `WORKTREE`, each question says the folder's reading, runs the indexer on HEAD, then
/// makes the store and says the history, then finds its targets among the folder's
/// definitions (a definition of a language with no indexer is said so from the folder,
/// with no more read); a store that is not a database fails after the indexer. A file of
/// the folder over its budget fails as the folder is read, before any line and file.
#[test]
fn the_questions_at_the_folder_say_the_folder_the_indexer_then_the_history() {
    let h = questioned(&[("c.py", F)], &[("q.hs", NO_INDEXER)]);
    h.write("bad.py", "def (:\n");
    let files = with_the_lock(&h, &["s.db", "s.deps.db"]);
    let first = "indexed history: 1 commits (1 processed, 0 already done), 8 events\n";
    let again = "indexed history: 1 commits (0 processed, 1 already done), 0 events\n";
    let folder = |args: &[&str], code: i32, before: &str, then: &str| {
        let args = [args, &["--at", "WORKTREE"]].concat();
        asked_of(
            &h,
            &args,
            code,
            &format!("{NOT_PARSED}{before}{then}"),
            &files,
        )
    };
    let none = "no definition matches nosuch\n";
    let indexer_then_history = format!("{}{first}", running(&h));
    folder(&["users", "nosuch"], 2, &indexer_then_history, none);
    folder(&["uses", "nosuch"], 2, again, none);
    folder(&["reach", "g", "nosuch"], 2, again, none);
    let several = "f matches 2 definitions:\n  a.py:f\n  c.py:f\n";
    folder(&["reach", "f", "g"], 2, again, several);
    let module = "leyline: b.py is a module; users answers for a definition, not for a module\n";
    folder(&["users", "b.py"], 2, again, module);
    let qq = "leyline: q.hs:qq is in a language with no indexer; this question needs the \
              dependency half\n";
    folder(&["users", "qq"], 2, again, qq);
    folder(&["uses", "q.hs:qq"], 2, again, qq);
    folder(&["reach", "qq", "f"], 2, again, qq);
    folder(&["reach", "b.py:g", "qq"], 2, again, qq);
    for question in [
        &["users", "b.py:g"][..],
        &["users", "a.py:f", "--json"],
        &["uses", "b.py:g"],
        &["uses", "b.py", "--json"],
        &["reach", "b.py:g", "a.py:f"],
        &["reach", "b.py:g", "a.py:f", "--json"],
    ] {
        assert_ne!(folder(question, 0, again, ""), "", "{question:?}");
    }
    assert_eq!(h.fake_runs(), 1);

    let h = questioned(&[], &[]);
    h.write("bad.py", "def (:\n");
    std::fs::write(h.store(), "garbage\n").unwrap();
    let foreign = "leyline: store database error: file is not a database\n";
    let args = ["users", "f", "--at", "WORKTREE"];
    let stderr = format!("{NOT_PARSED}{}{foreign}", running(&h));
    asked_of(
        &h,
        &args,
        1,
        &stderr,
        &with_the_lock(&h, &["s.db", "s.deps.db"]),
    );
    // The indexer ran once: each question after says only the store's failure.
    for question in [&["uses", "g"][..], &["reach", "g", "f"]] {
        let args = [question, &["--at", "WORKTREE"]].concat();
        asked_of(
            &h,
            &args,
            1,
            &format!("{NOT_PARSED}{foreign}"),
            &with_the_lock(&h, &["s.db", "s.deps.db"]),
        );
    }
    assert_eq!(std::fs::read(h.store()).unwrap(), b"garbage\n");

    let h = questioned(&[], &[]);
    h.write("a.py", "def f():\n    return 3\n");
    let over = "leyline: a.py took longer than 0.000000001 s to analyse; add it to \
                .leyline/ignore, or raise --file-budget\n";
    let args = [
        "--file-budget",
        "0.000000001",
        "uses",
        "f",
        "--at",
        "WORKTREE",
    ];
    asked_of(&h, &args, 1, over, &[]);
}

// ---- `changed` and `diff`, each failure and each file made in its order ----

/// What `WORKTREE` given as the first revision of `changed` or `diff` is refused with.
const REFUSED: &str = "leyline: WORKTREE can be read with --at, or as the second revision of \
                       changed and diff\n";
/// A PATH outside the repository, as typed.
const OUTSIDE: &str = "leyline: path is outside the repository: ../elsewhere\n";
/// An unknown revision.
const UNKNOWN: &str = "leyline: unknown revision: nosuchrev\n";
/// What a store file that is not a database ends a command with.
const FOREIGN: &str = "leyline: store database error: file is not a database\n";
/// A file over a budget of a nanosecond.
const OVER: &str = "leyline: a.py took longer than 0.000000001 s to analyse; add it to \
                    .leyline/ignore, or raise --file-budget\n";

/// `WORKTREE` as the first revision is refused first, before the PATH and the revisions
/// are looked at; then `changed` makes its PATH a path from the root, before either
/// revision is resolved (so before the folder is read); then the first revision is
/// resolved, then the second. Each ends the command before any line and the store; on a
/// repository with no commits too.
#[test]
fn changed_and_diff_fail_on_the_refusal_the_path_or_the_revision_before_any_line_and_the_store() {
    let r = repo();
    r.write("bad.py", "def (:\n");
    for (args, stderr) in [
        (&["changed", "WORKTREE", "HEAD"][..], REFUSED),
        (
            &["changed", "WORKTREE", "nosuchrev", "../elsewhere"],
            REFUSED,
        ),
        (&["changed", "WORKTREE", "HEAD", "--json"], REFUSED),
        (&["diff", "WORKTREE"], REFUSED),
        (&["diff", "WORKTREE", "HEAD", "--no-deps"], REFUSED),
        (&["diff", "WORKTREE", "nosuchrev", "--json"], REFUSED),
        (&["changed", "HEAD", "nosuchrev", "../elsewhere"], OUTSIDE),
        (&["changed", "nosuchrev", "HEAD", "../elsewhere"], OUTSIDE),
        (&["changed", "HEAD~1", "HEAD", "../elsewhere"], OUTSIDE),
        (&["changed", "HEAD", "WORKTREE", "../elsewhere"], OUTSIDE),
        (
            &["changed", "HEAD", "WORKTREE", "../elsewhere", "--json"],
            OUTSIDE,
        ),
        (&["changed", "nosuchrev", "HEAD"], UNKNOWN),
        (&["changed", "HEAD", "nosuchrev"], UNKNOWN),
        (&["changed", "nosuchrev", "WORKTREE", "a.py"], UNKNOWN),
        (&["diff", "HEAD", "nosuchrev"], UNKNOWN),
        (&["diff", "HEAD~1", "nosuchrev", "--json"], UNKNOWN),
        (&["diff", "nosuchrev", "WORKTREE", "--no-deps"], UNKNOWN),
        (&["diff", "nosuchrev", "WORKTREE"], UNKNOWN),
    ] {
        let got = ask(&r, args, 1);
        pinned(&got, stderr, &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
    for args in [
        &["changed"][..],
        &["changed", "HEAD", "HEAD"],
        &["diff", "HEAD"],
        &["diff", "HEAD", "WORKTREE"],
        &["diff", "HEAD", "WORKTREE", "--no-deps"],
    ] {
        let got = ask(&TestRepo::new(), args, 1);
        pinned(&got, "leyline: the repository has no commits\n", &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// An ignore file that cannot be read ends `changed` and `diff` before anything else is
/// looked at: before the refusal of `WORKTREE` and the PATH.
#[test]
fn changed_and_diff_with_an_unreadable_ignore_file_fail_before_any_line_and_the_store() {
    let ignore = tempfile::tempdir().unwrap();
    let file = ignore.path().join("ignore");
    std::fs::write(&file, b"\xff\xfe").unwrap();
    let file = file.to_str().unwrap();
    let unreadable = format!("leyline: cannot read the ignore file {file}: it is not UTF-8\n");
    for args in [
        &["changed"][..],
        &["changed", "HEAD~1", "HEAD", "../elsewhere"],
        &["changed", "WORKTREE", "HEAD"],
        &["diff", "HEAD~1"],
        &["diff", "HEAD~1", "--no-deps"],
        &["diff", "HEAD", "WORKTREE", "--json"],
        &["diff", "WORKTREE"],
    ] {
        let got = ask(&repo(), &[&["--ignore-file", file][..], args].concat(), 1);
        pinned(&got, &unreadable, &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// A store file that is not a database ends `changed` and `diff` before any line, with
/// the dependency half or without; at `WORKTREE`, after the folder's reading is said. It
/// is left as it was, and no dependency file is made.
#[test]
fn changed_and_diff_with_a_store_that_is_not_a_database_fail_after_the_folder_is_said() {
    let r = repo();
    r.write("bad.py", "def (:\n");
    for (args, before) in [
        (&["changed", "HEAD~1", "HEAD"][..], ""),
        (&["changed", "HEAD~1", "HEAD", "a.py", "--json"], ""),
        (&["diff", "HEAD~1"], ""),
        (&["diff", "HEAD~1", "--no-deps"], ""),
        (&["diff", "HEAD~1", "HEAD", "--json"], ""),
        (&["changed"], NOT_PARSED),
        (&["diff", "HEAD", "WORKTREE"], NOT_PARSED),
        (&["diff", "HEAD", "WORKTREE", "--no-deps"], NOT_PARSED),
        (&["diff", "HEAD~1", "WORKTREE", "--json"], NOT_PARSED),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("s.db");
        std::fs::write(&store, "garbage\n").unwrap();
        let out = run_not_installed(&store, &r, args, 1, &[]);
        assert_eq!(out.stderr, format!("{before}{FOREIGN}"), "{args:?}");
        assert_eq!(out.stdout, "", "{args:?}");
        assert_eq!(beside(dir.path()), ["s.db"], "{args:?}");
        assert_eq!(std::fs::read(&store).unwrap(), b"garbage\n", "{args:?}");
    }
}

/// A file over its budget ends `changed` and `diff` after the store is made and before
/// the history is said, with the dependency half or without; a file of the folder over
/// its budget ends them as the folder is read, before any line and file.
#[test]
fn changed_and_diff_with_a_file_over_its_budget_fail_after_the_store_is_made() {
    let r = repo();
    for args in [
        &["changed", "HEAD~1", "HEAD"][..],
        &["changed", "HEAD~1", "HEAD", "--json"],
        &["diff", "HEAD~1"],
        &["diff", "HEAD~1", "--no-deps"],
        &["diff", "HEAD~1", "HEAD", "--json"],
    ] {
        let got = ask(
            &r,
            &[&["--file-budget", "0.000000001"][..], args].concat(),
            1,
        );
        pinned(&got, OVER, &["s.db"]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
    r.write("a.py", "def f():\n    return 3\n");
    for args in [
        &["changed"][..],
        &["changed", "HEAD~1", "WORKTREE", "a.py"],
        &["diff", "HEAD", "WORKTREE"],
        &["diff", "HEAD~1", "WORKTREE", "--no-deps"],
    ] {
        let got = ask(
            &r,
            &[&["--file-budget", "0.000000001"][..], args].concat(),
            1,
        );
        pinned(&got, OVER, &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// `changed` with a PATH under which no file is read at either revision fails, exit 2,
/// after the history is said, naming both revisions and the PATH as typed; the root is as
/// no PATH. At `WORKTREE` the folder's reading is said first. Only the store is made.
#[test]
fn changed_of_a_path_that_reads_nothing_fails_after_the_history() {
    let r = repo();
    let got = ask(&r, &["changed", "HEAD~1", "HEAD", "no/such"], 2);
    pinned(
        &got,
        &format!("{HISTORY}leyline: no file read at HEAD~1 or HEAD matches no/such\n"),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
    let got = ask(&r, &["changed", "HEAD~1", "HEAD", ".", "--json"], 0);
    pinned(&got, HISTORY, &["s.db"]);
    assert_ne!(got.0.stdout, "");
    r.write("bad.py", "def (:\n");
    let got = ask(&r, &["changed", "HEAD", "WORKTREE", "no/such", "--json"], 2);
    pinned(
        &got,
        &format!(
            "{NOT_PARSED}{HISTORY}leyline: no file read at HEAD or WORKTREE matches no/such\n"
        ),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}

/// With no indexer to be found: `changed`, and `diff` with `--no-deps` or to the folder
/// from another revision than HEAD, say only the folder and the history and make only the
/// store; `diff` from HEAD to the folder says that HEAD's half cannot be had and goes on,
/// making the dependency file; `diff` between two commits fails after the history, in
/// text or JSON.
#[test]
fn changed_and_diff_without_the_indexer_say_the_folder_the_history_then_the_half() {
    let r = repo();
    for args in [
        &["changed", "HEAD~1", "HEAD", "--json"][..],
        &["changed", "HEAD~1", "HEAD", "a.py"],
        &["diff", "HEAD~1", "--no-deps"],
        &["diff", "HEAD~1", "HEAD", "--no-deps", "--json"],
    ] {
        let got = ask(&r, args, 0);
        pinned(&got, HISTORY, &["s.db"]);
        assert_ne!(got.0.stdout, "", "{args:?}");
    }
    let got = ask(&r, &["diff", "HEAD~1", "HEAD", "--json"], 1);
    pinned(
        &got,
        &format!(
            "{HISTORY}leyline: the dependency half cannot be had for python at HEAD~1: \
             scip-python is not installed.\nRun `leyline setup`, or pass --no-deps to \
             compare without it.\n"
        ),
        &["s.db", "s.deps.db"],
    );
    assert_eq!(got.0.stdout, "");
    r.write("bad.py", "def (:\n");
    for args in [
        &["changed"][..],
        &["changed", "HEAD~1", "WORKTREE", "--json"],
        &["diff", "HEAD", "WORKTREE", "--no-deps"],
        &["diff", "HEAD~1", "WORKTREE"],
        &["diff", "HEAD~1", "WORKTREE", "--json"],
    ] {
        let got = ask(&r, args, 0);
        pinned(&got, &format!("{NOT_PARSED}{HISTORY}"), &["s.db"]);
        assert_ne!(got.0.stdout, "", "{args:?}");
    }
    let missing = "leyline: the dependency half cannot be had for python at HEAD: \
                   scip-python is not installed.\nRun `leyline setup`.\n";
    for args in [
        &["diff", "HEAD", "WORKTREE"][..],
        &["diff", "HEAD", "WORKTREE", "--json"],
    ] {
        let got = ask(&r, args, 0);
        pinned(
            &got,
            &format!("{NOT_PARSED}{HISTORY}{missing}"),
            &["s.db", "s.deps.db"],
        );
        assert_ne!(got.0.stdout, "", "{args:?}");
    }
}

/// The first 12 digits of the commit `rev`, as the line before a run names it.
fn short_of(h: &History, rev: &str) -> String {
    h.r.git(&["rev-parse", rev])[..12].to_string()
}

/// The tree of the commit `rev`, as the files beside the dependency file name it.
fn tree_of(h: &History, rev: &str) -> String {
    h.r.git(&["rev-parse", &format!("{rev}^{{tree}}")])
}

/// `f` as the second commit of [`two_with_the_stand_in`] has it.
const F_EDITED: &str = "def f():\n    return 2\n";

/// Two commits of `a.py`, `b.py` and `bad.py`, each indexed as [`with_the_stand_in`]
/// indexes its one, the second editing `f`. Each commit's `.fake-fails.pyi` lists its
/// entry of `fails`, and its `.fake-then.pyi` its entry of `then`.
fn two_with_the_stand_in(fails: [&[&str]; 2], then: [&str; 2]) -> History {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let mut h = History::new();
    for (i, (key, f)) in [("one", F), ("two", F_EDITED)].into_iter().enumerate() {
        let files = [("a.py", f), ("b.py", B_CALLS)];
        for (path, text) in files.iter().chain(&[("bad.py", BAD)]) {
            h.write(path, text);
        }
        let list: String = fails[i].iter().map(|f| format!("{f}\n")).collect();
        h.write(".fake-fails.pyi", list);
        h.write(".fake-then.pyi", then[i]);
        let index = FakeIndex::new(python, &files)
            .refer(At("b.py", "f", 2), "a.py:f")
            .module(At("b.py", "bad", 2), "bad")
            .scip();
        h.fake(key, index);
        h.commit(key);
    }
    h
}

/// The files beside the store after runs on the trees of `revs`: their locks, then
/// `others`, sorted.
fn with_the_locks(h: &History, revs: &[&str], others: &[&str]) -> Vec<String> {
    let mut files: Vec<String> = others.iter().map(|f| f.to_string()).collect();
    files.extend(revs.iter().map(|rev| format!("lock-{}", tree_of(h, rev))));
    files.sort();
    files
}

/// `diff` between two commits with the indexer found runs it on the first end, then on
/// the second, saying each after the history, and makes the dependency file and both
/// trees' locks; asked again, in JSON, it says only the history.
#[test]
fn diff_between_commits_with_the_indexer_runs_it_on_each_end_in_turn() {
    let h = two_with_the_stand_in([&[], &[]], ["", ""]);
    let out = h.run_fake(&["diff", "HEAD~1"], 0);
    let history = "indexed history: 2 commits (2 processed, 0 already done), 7 events\n";
    let running = |rev: &str| format!("running scip-python on {}…\n", short_of(&h, rev));
    assert_eq!(
        out.stderr,
        format!("{history}{}{}", running("HEAD~1"), running("HEAD"))
    );
    let files = with_the_locks(&h, &["HEAD~1", "HEAD"], &["s.db", "s.deps.db"]);
    assert_eq!(beside_store(&h), files);
    let again = h.run_fake(&["diff", "HEAD~1", "HEAD", "--json"], 0);
    assert_eq!(
        again.stderr,
        "indexed history: 2 commits (0 processed, 2 already done), 0 events\n"
    );
    assert_ne!(again.stdout, "");
    assert_eq!(beside_store(&h), files);
    assert_eq!(h.fake_runs(), 2);
}

/// `diff` from HEAD to the folder with the indexer found says the folder's reading, the
/// history, then runs the indexer on HEAD's tree only; it makes the store, the dependency
/// file and HEAD's lock. Asked again, in JSON, it says the folder and the history only.
#[test]
fn diff_to_the_folder_with_the_indexer_runs_it_on_head_after_the_history() {
    let h = with_the_stand_in(&[]);
    h.write("a.py", "def f():\n    return 3\n");
    h.write("new.py", "def (:\n");
    let folder = "working folder: not read (a syntax error, and not in HEAD): new.py\n";
    let out = h.run_fake(&["diff", "HEAD", "WORKTREE"], 0);
    let history = "indexed history: 1 commits (1 processed, 0 already done), 6 events\n";
    assert_eq!(out.stderr, format!("{folder}{history}{}", running(&h)));
    let files = with_the_lock(&h, &["s.db", "s.deps.db"]);
    assert_eq!(beside_store(&h), files);
    let again = h.run_fake(&["diff", "HEAD", "WORKTREE", "--json"], 0);
    assert_eq!(again.stderr, format!("{folder}{}", history_of_one(false)));
    assert_ne!(again.stdout, "");
    assert_eq!(beside_store(&h), files);
    let other = h.run_fake(&["diff", "HEAD", "WORKTREE", "--no-deps"], 0);
    assert_eq!(other.stderr, format!("{folder}{}", history_of_one(false)));
    assert_eq!(h.fake_runs(), 1);
}

/// A dependency file that is not a database ends `diff` between two commits after the
/// history, naming the first revision; from HEAD to the folder, `diff` says the folder
/// and the history and answers, saying nothing of the half on stderr (there is nothing to
/// do but mend the file). Nothing runs, and the file is left as it was.
#[test]
fn diff_with_a_dependency_file_that_is_not_a_database() {
    let unusable = |rev: &str| {
        format!(
            "leyline: the dependency half cannot be had for python at {rev}: the dependency \
             file cannot be used: store database error: file is not a database.\n"
        )
    };
    let h = two_with_the_stand_in([&[], &[]], ["", ""]);
    let deps = h.store().parent().unwrap().join("s.deps.db");
    std::fs::write(&deps, "garbage\n").unwrap();
    let history = "indexed history: 2 commits (2 processed, 0 already done), 7 events\n";
    let out = h.run_fake(&["diff", "HEAD~1"], 1);
    assert_eq!(
        out.stderr,
        format!(
            "{history}{}Pass --no-deps to compare without it.\n",
            unusable("HEAD~1")
        )
    );
    assert_eq!(out.stdout, "");
    assert_eq!(beside_store(&h), ["s.db", "s.deps.db"]);
    h.write("new.py", "def (:\n");
    let folder = "working folder: not read (a syntax error, and not in HEAD): new.py\n";
    let history = "indexed history: 2 commits (0 processed, 2 already done), 0 events\n";
    for args in [
        &["diff", "HEAD", "WORKTREE"][..],
        &["diff", "HEAD", "WORKTREE", "--json"],
    ] {
        let out = h.run_fake(args, 0);
        assert_eq!(out.stderr, format!("{folder}{history}"), "{args:?}");
        assert_ne!(out.stdout, "");
        assert_eq!(beside_store(&h), ["s.db", "s.deps.db"]);
    }
    assert_eq!(std::fs::read(&deps).unwrap(), b"garbage\n");
    assert_eq!(h.fake_runs(), 0);
}

/// When the second end leaves out a file the first covers, the first is asked again
/// without it, after the second's runs, with a line saying so; the error file of the
/// second's tree is made beside the dependency file.
#[test]
fn diff_asks_the_first_end_again_to_leave_out_what_the_second_does_not_cover() {
    let h = two_with_the_stand_in([&[], &["bad.py"]], ["", ""]);
    let picky = h.picky();
    let out = h.run_with(&picky, &["diff", "HEAD~1"], 0);
    let history = "indexed history: 2 commits (2 processed, 0 already done), 7 events\n";
    let running = |rev: &str| format!("running scip-python on {}…\n", short_of(&h, rev));
    assert_eq!(
        out.stderr,
        format!(
            "{history}{}{}scip-python could not analyse bad.py; running it again without \
             that file…\nrunning scip-python on {} again without bad.py, which is not \
             covered at HEAD…\n",
            running("HEAD~1"),
            running("HEAD"),
            short_of(&h, "HEAD~1"),
        )
    );
    let errors = format!("errors-{}.txt", tree_of(&h, "HEAD"));
    let files = with_the_locks(&h, &["HEAD~1", "HEAD"], &[&errors, "s.db", "s.deps.db"]);
    assert_eq!(beside_store(&h), files);
    assert_eq!(h.fake_runs(), 4);
}

/// When the first end, asked again without what the second does not cover, fails, `diff`
/// ends after that ask's lines, naming both revisions, the files and the reason.
#[test]
fn diff_whose_ends_cannot_be_brought_even_fails_after_the_last_ask() {
    let h = two_with_the_stand_in([&[], &["bad.py"]], ["bad.py -\n", ""]);
    let mut then = sorcerer_leyline_testkit::StandIn::new(h.tools(), "then-indexer");
    then.version("fake 1.0");
    let then = then
        .log(&h.tools().join("runs.log"))
        .fail_then(Path::new(".fake-then.pyi"))
        .fail_if_listed(
            Path::new(".fake-fails.pyi"),
            sorcerer_leyline_testkit::PICKY_WHY,
        )
        .copy_index(h.tools())
        .write();
    let out = h.run_with(&then, &["diff", "HEAD~1"], 1);
    let history = "indexed history: 2 commits (2 processed, 0 already done), 7 events\n";
    let running = |rev: &str| format!("running scip-python on {}…\n", short_of(&h, rev));
    assert_eq!(
        out.stderr,
        format!(
            "{history}{}{}scip-python could not analyse bad.py; running it again without \
             that file…\nrunning scip-python on {} again without bad.py, which is not \
             covered at HEAD…\nleyline: the dependency half cannot be had for python at \
             HEAD~1 and HEAD: the two revisions cannot be brought to leave out the same \
             files (bad.py): scip-python failed: cannot read the project.\nAdd them to \
             .leyline/ignore, or pass --no-deps to compare without it.\n",
            running("HEAD~1"),
            running("HEAD"),
            short_of(&h, "HEAD~1"),
        )
    );
    assert_eq!(out.stdout, "");
    let errors = |rev: &str| format!("errors-{}.txt", tree_of(&h, rev));
    let files = with_the_locks(
        &h,
        &["HEAD~1", "HEAD"],
        &[&errors("HEAD~1"), &errors("HEAD"), "s.db", "s.deps.db"],
    );
    assert_eq!(beside_store(&h), files);
    assert_eq!(h.fake_runs(), 4);
}

/// Two commits as [`two_with_the_stand_in`] makes them, with `x.py`, `y.py`, `z.py` and
/// `w.py` beside, none of them in the index.
fn two_with_four_more(fails: [&[&str]; 2], then: [&str; 2]) -> History {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let mut h = History::new();
    let more = ["x.py", "y.py", "z.py", "w.py"];
    for (i, (key, f)) in [("one", F), ("two", F_EDITED)].into_iter().enumerate() {
        let files = [("a.py", F), ("b.py", B_CALLS)];
        h.write("a.py", f);
        h.write("b.py", B_CALLS);
        h.write("bad.py", BAD);
        for (n, path) in more.iter().enumerate() {
            h.write(path, format!("def m{n}():\n    return {n}\n"));
        }
        let list: String = fails[i].iter().map(|f| format!("{f}\n")).collect();
        h.write(".fake-fails.pyi", list);
        h.write(".fake-then.pyi", then[i]);
        let index = FakeIndex::new(python, &files)
            .refer(At("b.py", "f", 2), "a.py:f")
            .module(At("b.py", "bad", 2), "bad")
            .scip();
        h.fake(key, index);
        h.commit(key);
    }
    h
}

/// When each end, asked again to leave out what the other does not cover, leaves out one
/// file more, the ends are asked in turn until neither can be asked again (twice each),
/// and `diff` ends after the last ask's lines, naming both revisions and the files, with
/// no reason of an ask.
#[test]
fn diff_whose_ends_cannot_be_asked_again_fails_after_the_last_ask() {
    let h = two_with_four_more(
        [&[], &["bad.py"]],
        ["bad.py x.py\ny.py z.py\n", "x.py y.py\nz.py w.py\n"],
    );
    let mut then = sorcerer_leyline_testkit::StandIn::new(h.tools(), "then-indexer");
    then.version("fake 1.0");
    let then = then
        .log(&h.tools().join("runs.log"))
        .fail_then(Path::new(".fake-then.pyi"))
        .fail_if_listed(
            Path::new(".fake-fails.pyi"),
            sorcerer_leyline_testkit::PICKY_WHY,
        )
        .copy_index(h.tools())
        .write();
    let out = h.run_with(&then, &["diff", "HEAD~1"], 1);
    let history = "indexed history: 2 commits (2 processed, 0 already done), 15 events\n";
    let running = |rev: &str| format!("running scip-python on {}…\n", short_of(&h, rev));
    let could_not = |file: &str| {
        format!("scip-python could not analyse {file}; running it again without that file…\n")
    };
    let again = |rev: &str, file: &str, other: &str| {
        format!(
            "running scip-python on {} again without {file}, which is not covered at {other}…\n",
            short_of(&h, rev)
        )
    };
    let expected = [
        history.to_string(),
        running("HEAD~1"),
        running("HEAD"),
        could_not("bad.py"),
        again("HEAD~1", "bad.py", "HEAD"),
        could_not("x.py"),
        again("HEAD", "x.py", "HEAD~1"),
        could_not("y.py"),
        could_not("bad.py"),
        again("HEAD~1", "y.py", "HEAD"),
        could_not("x.py"),
        could_not("z.py"),
        again("HEAD", "z.py", "HEAD~1"),
        could_not("y.py"),
        could_not("w.py"),
        could_not("bad.py"),
        "leyline: the dependency half cannot be had for python at HEAD~1 and HEAD: the two \
         revisions cannot be brought to leave out the same files (bad.py, w.py, x.py, y.py, \
         z.py).\nAdd them to .leyline/ignore, or pass --no-deps to compare without it.\n"
            .to_string(),
    ]
    .concat();
    assert_eq!(out.stderr, expected);
    assert_eq!(out.stdout, "");
    let errors = |rev: &str| format!("errors-{}.txt", tree_of(&h, rev));
    let files = with_the_locks(
        &h,
        &["HEAD~1", "HEAD"],
        &[&errors("HEAD~1"), &errors("HEAD"), "s.db", "s.deps.db"],
    );
    assert_eq!(beside_store(&h), files);
    assert_eq!(h.fake_runs(), 15);
}

/// `city`, which asks what `changed` and `diff` ask: with `--deps` it resolves both
/// revisions first (at `WORKTREE` the folder is said before a PATH outside the repository
/// fails), then `changed`'s steps, then the half as `diff` asks it, a half that cannot be
/// had failing as `--deps` says, between two commits and from HEAD to the folder alike.
#[test]
fn city_asks_the_revisions_then_changed_then_the_half_of_diff() {
    let r = repo();
    let leave_out = |rev: &str| {
        format!(
            "leyline: the dependency half cannot be had for python at {rev}: scip-python is \
             not installed.\nRun `leyline setup`, or leave out --deps.\n"
        )
    };
    let got = ask(&r, &["city", "HEAD~1", "HEAD", "--deps", "--json"], 1);
    pinned(
        &got,
        &format!("{HISTORY}{}", leave_out("HEAD~1")),
        &["s.db", "s.deps.db"],
    );
    assert_eq!(got.0.stdout, "");
    r.write("bad.py", "def (:\n");
    let got = ask(&r, &["city", "--deps", "--json"], 1);
    pinned(
        &got,
        &format!("{NOT_PARSED}{HISTORY}{}", leave_out("HEAD")),
        &["s.db", "s.deps.db"],
    );
    assert_eq!(got.0.stdout, "");
    let got = ask(&r, &["city", "--json"], 0);
    pinned(&got, &format!("{NOT_PARSED}{HISTORY}"), &["s.db"]);
    assert_ne!(got.0.stdout, "");
    let args = ["city", "HEAD", "WORKTREE", "../elsewhere", "--json"];
    let got = ask(&r, &args, 1);
    pinned(&got, OUTSIDE, &[]);
    let args = [
        "city",
        "HEAD",
        "WORKTREE",
        "../elsewhere",
        "--deps",
        "--json",
    ];
    let got = ask(&r, &args, 1);
    pinned(&got, &format!("{NOT_PARSED}{OUTSIDE}"), &[]);

    let h = with_the_stand_in(&[]);
    h.write("new.py", "def (:\n");
    let folder = "working folder: not read (a syntax error, and not in HEAD): new.py\n";
    let out = h.run_fake(&["city", "--deps", "--json"], 0);
    assert_eq!(
        out.stderr,
        format!("{folder}{}{}", history_of_one(true), running(&h))
    );
    assert_eq!(beside_store(&h), with_the_lock(&h, &["s.db", "s.deps.db"]));
    assert_eq!(h.fake_runs(), 1);
}

// ---- `city`, each failure and each file made in its order ----

/// What `--deps` asked of the working folder from another revision than HEAD is refused
/// with.
const NOT_FROM_HEAD: &str = "leyline: --deps at the working folder is answered only from HEAD\n";

/// The code of [`repo`]'s change from its first commit to its second, over a limit of 1.
const OVER_THE_LIMIT: &str = "leyline: the code of this change is 54 bytes, over the limit of \
                              1: --code-limit BYTES allows more, --no-code leaves the code out\n";

/// `leyline -C <repo> --store <dir>/s.db <args>` as on a machine where no indexer is
/// installed, expecting `code`: the output and the files in `dir` afterwards.
fn ask_in(dir: &Path, r: &TestRepo, args: &[&str], code: i32) -> (Out, Vec<String>) {
    let out = run_not_installed(&dir.join("s.db"), r, args, code, &[]);
    let files = beside(dir);
    (out, files)
}

/// The two lines a page written in `dir` ends with: the page, then its description.
fn wrote(dir: &Path) -> String {
    format!(
        "wrote {}\nwrote {}\n",
        dir.join("city.html").display(),
        dir.join("city.json").display()
    )
}

/// An ignore file that cannot be read ends `city` before anything else is looked at.
/// Then `WORKTREE` as the first revision is refused. Without `--deps` the PATH is made one
/// from the root before either revision is resolved; with `--deps` both revisions are
/// resolved first. Each ends `city` before any line and the store, and no page is written;
/// on a repository with no commits too.
#[test]
fn city_fails_on_the_ignore_file_the_refusal_the_revision_or_the_path_before_any_line() {
    let ignore = tempfile::tempdir().unwrap();
    let file = ignore.path().join("ignore");
    std::fs::write(&file, b"\xff\xfe").unwrap();
    let file = file.to_str().unwrap();
    let unreadable = format!("leyline: cannot read the ignore file {file}: it is not UTF-8\n");
    let r = repo();
    r.write("bad.py", "def (:\n");
    for args in [
        &["city"][..],
        &["city", "HEAD~1", "HEAD", "--deps"],
        &["city", "WORKTREE", "HEAD"],
        &["city", "WORKTREE", "HEAD", "--deps", "--json"],
        &["city", "HEAD~1", "HEAD", "../elsewhere"],
    ] {
        let got = ask(&r, &[&["--ignore-file", file][..], args].concat(), 1);
        pinned(&got, &unreadable, &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
    for (args, stderr) in [
        (&["city", "WORKTREE", "HEAD"][..], REFUSED),
        (&["city", "WORKTREE", "nosuchrev", "../elsewhere"], REFUSED),
        (&["city", "WORKTREE", "HEAD", "--deps"], REFUSED),
        (
            &["city", "WORKTREE", "nosuchrev", "--deps", "--json"],
            REFUSED,
        ),
        (&["city", "HEAD~1", "nosuchrev", "../elsewhere"], OUTSIDE),
        (
            &["city", "nosuchrev", "HEAD", "../elsewhere", "--json"],
            OUTSIDE,
        ),
        (&["city", "HEAD~1", "HEAD", "../elsewhere"], OUTSIDE),
        (
            &["city", "HEAD~1", "nosuchrev", "../elsewhere", "--deps"],
            UNKNOWN,
        ),
        (
            &[
                "city",
                "nosuchrev",
                "HEAD",
                "../elsewhere",
                "--deps",
                "--json",
            ],
            UNKNOWN,
        ),
        (
            &["city", "HEAD~1", "HEAD", "../elsewhere", "--deps"],
            OUTSIDE,
        ),
        (&["city", "nosuchrev", "HEAD"], UNKNOWN),
        (&["city", "HEAD", "nosuchrev", "--json"], UNKNOWN),
        (&["city", "nosuchrev", "WORKTREE", "--deps"], UNKNOWN),
        (&["city", "nosuchrev", "WORKTREE"], UNKNOWN),
    ] {
        let got = ask(&r, args, 1);
        pinned(&got, stderr, &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
    for args in [
        &["city"][..],
        &["city", "--deps"],
        &["city", "HEAD", "HEAD", "--json"],
        &["city", "--deps", "--json"],
    ] {
        let got = ask(&TestRepo::new(), args, 1);
        pinned(&got, "leyline: the repository has no commits\n", &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// `--deps` to the working folder from another revision than HEAD is refused after both
/// revisions are resolved (the folder said), before the PATH is looked at and the store
/// made; without `--deps` the description is made.
#[test]
fn city_deps_to_the_folder_from_another_revision_is_refused_after_the_folder_is_said() {
    let r = repo();
    r.write("bad.py", "def (:\n");
    for args in [
        &["city", "HEAD~1", "WORKTREE", "--deps"][..],
        &[
            "city",
            "HEAD~1",
            "WORKTREE",
            "../elsewhere",
            "--deps",
            "--json",
        ],
        &["city", "HEAD~1", "WORKTREE", "no/such", "--deps"],
    ] {
        let got = ask(&r, args, 1);
        pinned(&got, &format!("{NOT_PARSED}{NOT_FROM_HEAD}"), &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
    let got = ask(&r, &["city", "HEAD~1", "WORKTREE", "--json"], 0);
    pinned(&got, &format!("{NOT_PARSED}{HISTORY}"), &["s.db"]);
    assert_ne!(got.0.stdout, "");
}

/// A store file that is not a database ends `city` before any line, with `--deps` or
/// without, as a page or JSON; at `WORKTREE`, after the folder's reading is said. It is
/// left as it was, and nothing else is made.
#[test]
fn city_with_a_store_that_is_not_a_database_fails_after_the_folder_is_said() {
    let r = repo();
    r.write("bad.py", "def (:\n");
    for (args, before) in [
        (&["city", "HEAD~1", "HEAD"][..], ""),
        (&["city", "HEAD~1", "HEAD", "--json", "--deps"], ""),
        (&["city", "HEAD~1", "HEAD", "a.py"], ""),
        (&["city"], NOT_PARSED),
        (&["city", "--deps", "--json"], NOT_PARSED),
        (&["city", "HEAD~1", "WORKTREE", "--json"], NOT_PARSED),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("s.db");
        std::fs::write(&store, "garbage\n").unwrap();
        let out = run_not_installed(&store, &r, args, 1, &[]);
        assert_eq!(out.stderr, format!("{before}{FOREIGN}"), "{args:?}");
        assert_eq!(out.stdout, "", "{args:?}");
        assert_eq!(beside(dir.path()), ["s.db"], "{args:?}");
        assert_eq!(std::fs::read(&store).unwrap(), b"garbage\n", "{args:?}");
    }
}

/// A file over its budget ends `city` after the store is made and before the history is
/// said, with `--deps` or without; a file of the folder over its budget ends it as the
/// folder is read, before any line and file.
#[test]
fn city_with_a_file_over_its_budget_fails_after_the_store_is_made() {
    let r = repo();
    for args in [
        &["city", "HEAD~1", "HEAD"][..],
        &["city", "HEAD~1", "HEAD", "--json", "--deps"],
        &["city", "HEAD~1", "HEAD", "a.py"],
    ] {
        let got = ask(
            &r,
            &[&["--file-budget", "0.000000001"][..], args].concat(),
            1,
        );
        pinned(&got, OVER, &["s.db"]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
    r.write("a.py", "def f():\n    return 3\n");
    for args in [
        &["city"][..],
        &["city", "--deps", "--json"],
        &["city", "HEAD~1", "WORKTREE", "a.py", "--json"],
    ] {
        let got = ask(
            &r,
            &[&["--file-budget", "0.000000001"][..], args].concat(),
            1,
        );
        pinned(&got, OVER, &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
}

/// `city` with a PATH under which no file is read at either revision fails, exit 2,
/// after the history is said and before the dependency half is asked: only the store is
/// made.
#[test]
fn city_of_a_path_that_reads_nothing_fails_after_the_history_before_the_half() {
    let r = repo();
    let nothing = format!("{HISTORY}leyline: no file read at HEAD~1 or HEAD matches no/such\n");
    for args in [
        &["city", "HEAD~1", "HEAD", "no/such"][..],
        &["city", "HEAD~1", "HEAD", "no/such", "--deps", "--json"],
    ] {
        let got = ask(&r, args, 2);
        pinned(&got, &nothing, &["s.db"]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
    r.write("bad.py", "def (:\n");
    let got = ask(&r, &["city", "HEAD", "WORKTREE", "no/such", "--deps"], 2);
    pinned(
        &got,
        &format!(
            "{NOT_PARSED}{HISTORY}leyline: no file read at HEAD or WORKTREE matches no/such\n"
        ),
        &["s.db"],
    );
    assert_eq!(got.0.stdout, "");
}

/// Without the indexer, `city --deps` as a page fails as it does in JSON, after the
/// history, and writes no page.
#[test]
fn city_deps_without_the_indexer_writes_no_page() {
    let r = repo();
    let got = ask(&r, &["city", "HEAD~1", "HEAD", "--deps"], 1);
    pinned(
        &got,
        &format!(
            "{HISTORY}leyline: the dependency half cannot be had for python at HEAD~1: \
             scip-python is not installed.\nRun `leyline setup`, or leave out --deps.\n"
        ),
        &["s.db", "s.deps.db"],
    );
    assert_eq!(got.0.stdout, "");
}

/// A dependency file that is not a database ends `city --deps` after the history, between
/// two commits naming the first revision and from HEAD to the folder naming HEAD. Nothing
/// runs, and the file is left as it was.
#[test]
fn city_deps_with_a_dependency_file_that_is_not_a_database() {
    let h = two_with_the_stand_in([&[], &[]], ["", ""]);
    let deps = h.store().parent().unwrap().join("s.deps.db");
    std::fs::write(&deps, "garbage\n").unwrap();
    let unusable = |rev: &str| {
        format!(
            "leyline: the dependency half cannot be had for python at {rev}: the dependency \
             file cannot be used: store database error: file is not a database.\nLeave out \
             --deps.\n"
        )
    };
    let out = h.run_fake(&["city", "HEAD~1", "HEAD", "--deps", "--json"], 1);
    let history = "indexed history: 2 commits (2 processed, 0 already done), 7 events\n";
    assert_eq!(out.stderr, format!("{history}{}", unusable("HEAD~1")));
    assert_eq!(out.stdout, "");
    assert_eq!(beside_store(&h), ["s.db", "s.deps.db"]);
    h.write("new.py", "def (:\n");
    let out = h.run_fake(&["city", "--deps"], 1);
    let folder = "working folder: not read (a syntax error, and not in HEAD): new.py\n";
    let history = "indexed history: 2 commits (0 processed, 2 already done), 0 events\n";
    assert_eq!(out.stderr, format!("{folder}{history}{}", unusable("HEAD")));
    assert_eq!(out.stdout, "");
    assert_eq!(beside_store(&h), ["s.db", "s.deps.db"]);
    assert_eq!(std::fs::read(&deps).unwrap(), b"garbage\n");
    assert_eq!(h.fake_runs(), 0);
}

/// Code over its limit ends `city` after the history and, with `--deps`, after the
/// dependency half; as a page or JSON, nothing is written.
#[test]
fn city_with_code_over_its_limit_fails_after_the_half_and_writes_nothing() {
    let r = repo();
    let out = tempfile::tempdir().unwrap();
    let pages = out.path().join("pages");
    for args in [
        &["city", "HEAD~1", "HEAD", "--code-limit", "1"][..],
        &["city", "HEAD~1", "HEAD", "--code-limit", "1", "--json"],
        &[
            "city",
            "HEAD~1",
            "HEAD",
            "--code-limit",
            "1",
            "--out",
            pages.to_str().unwrap(),
        ],
    ] {
        let got = ask(&r, args, 1);
        pinned(&got, &format!("{HISTORY}{OVER_THE_LIMIT}"), &["s.db"]);
        assert_eq!(got.0.stdout, "", "{args:?}");
        assert!(!pages.exists(), "{args:?}");
    }
    let h = two_with_the_stand_in([&[], &[]], ["", ""]);
    let out = h.run_fake(
        &["city", "HEAD~1", "HEAD", "--deps", "--code-limit", "1"],
        1,
    );
    let history = "indexed history: 2 commits (2 processed, 0 already done), 7 events\n";
    let running = |rev: &str| format!("running scip-python on {}…\n", short_of(&h, rev));
    assert_eq!(
        out.stderr,
        format!(
            "{history}{}{}leyline: the code of this change is 32 bytes, over the limit of 1: \
             --code-limit BYTES allows more, --no-code leaves the code out\n",
            running("HEAD~1"),
            running("HEAD")
        )
    );
    assert_eq!(out.stdout, "");
    let files = with_the_locks(&h, &["HEAD~1", "HEAD"], &["s.db", "s.deps.db"]);
    assert_eq!(beside_store(&h), files);
}

/// A page that cannot be written ends `city` after the description is made: a folder
/// that cannot be made, then the page, then its description, each written under a
/// temporary name that is taken away when the rename fails. What was written before
/// stays.
#[test]
fn city_whose_page_cannot_be_written_fails_after_the_history() {
    let r = repo();
    let scratch = tempfile::tempdir().unwrap();
    // What the system says of each step, read here as the program will meet it.
    let file = scratch.path().join("a-file");
    std::fs::write(&file, "x\n").unwrap();
    let cannot_make = std::fs::create_dir_all(&file).unwrap_err().to_string();
    let onto_a_folder = {
        let (from, onto) = (scratch.path().join("from"), scratch.path().join("onto"));
        std::fs::write(&from, "x\n").unwrap();
        std::fs::create_dir(&onto).unwrap();
        std::fs::rename(&from, &onto).unwrap_err().to_string()
    };

    let dir = tempfile::tempdir().unwrap();
    let args = ["city", "HEAD~1", "HEAD", "--out", file.to_str().unwrap()];
    let got = ask_in(dir.path(), &r, &args, 1);
    let said = format!("leyline: cannot create {}: {cannot_make}\n", file.display());
    pinned(&got, &format!("{HISTORY}{said}"), &["s.db"]);
    assert_eq!(got.0.stdout, "");
    assert_eq!(std::fs::read(&file).unwrap(), b"x\n");

    for (blocked, left) in [
        ("city.html", &["city.html"][..]),
        ("city.json", &["city.html", "city.json"]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let pages = dir.path().join("pages");
        std::fs::create_dir_all(pages.join(blocked)).unwrap();
        let args = ["city", "HEAD~1", "HEAD", "--out", pages.to_str().unwrap()];
        let got = ask_in(dir.path(), &r, &args, 1);
        let path = pages.join(blocked);
        let said = format!(
            "leyline: cannot write {}: {onto_a_folder}\n",
            path.display()
        );
        pinned(&got, &format!("{HISTORY}{said}"), &["pages", "s.db"]);
        assert_eq!(got.0.stdout, "");
        assert_eq!(beside(&pages), left, "{blocked}");
        assert!(pages.join(blocked).is_dir());
    }
}

/// `city` as a page says only the history, then writes the page and its description in
/// `city` beside the store, or in `--out`, and prints the two lines that say where; as
/// JSON it writes no file. With `--deps` between two commits, the indexer's lines come
/// after the history.
#[test]
fn city_writes_the_page_then_its_description_and_says_where() {
    let r = repo();
    let dir = tempfile::tempdir().unwrap();
    let got = ask_in(dir.path(), &r, &["city", "HEAD~1", "HEAD"], 0);
    pinned(&got, HISTORY, &["city", "s.db"]);
    assert_eq!(got.0.stdout, wrote(&dir.path().join("city")));
    assert_eq!(beside(&dir.path().join("city")), ["city.html", "city.json"]);

    let dir = tempfile::tempdir().unwrap();
    let pages = dir.path().join("some").join("pages");
    let args = ["city", "HEAD~1", "HEAD", "--out", pages.to_str().unwrap()];
    let got = ask_in(dir.path(), &r, &args, 0);
    pinned(&got, HISTORY, &["s.db", "some"]);
    assert_eq!(got.0.stdout, wrote(&pages));
    assert_eq!(beside(&pages), ["city.html", "city.json"]);

    let got = ask(&r, &["city", "HEAD~1", "HEAD", "--json"], 0);
    pinned(&got, HISTORY, &["s.db"]);
    assert!(got.0.stdout.starts_with('{'));

    let h = two_with_the_stand_in([&[], &[]], ["", ""]);
    let out = h.run_fake(&["city", "HEAD~1", "HEAD", "--deps"], 0);
    let history = "indexed history: 2 commits (2 processed, 0 already done), 7 events\n";
    let running = |rev: &str| format!("running scip-python on {}…\n", short_of(&h, rev));
    assert_eq!(
        out.stderr,
        format!("{history}{}{}", running("HEAD~1"), running("HEAD"))
    );
    let city = h.store().parent().unwrap().join("city");
    assert_eq!(out.stdout, wrote(&city));
    let files = with_the_locks(&h, &["HEAD~1", "HEAD"], &["city", "s.db", "s.deps.db"]);
    assert_eq!(beside_store(&h), files);
    assert_eq!(h.fake_runs(), 2);
}

// `rename`: each refusal, and each other failure that can end it, pinned with the whole of
// stderr, the exit code, stdout, the files beside the store and the working folder.

/// `a.py` of a rename: `f`, and `g`, which calls it.
const RENAME_A: &str = "def f():\n    return 1\n\n\ndef g():\n    return f()\n";
/// `pkg/__init__.py`: imports `f`.
const RENAME_PKG: &str = "from a import f\n";
/// `b.py`: `h` calls `a.f`.
const RENAME_B: &str = "import a\n\n\ndef h():\n    return a.f()\n";
/// `c.py`: `k` calls `pkg.f`.
const RENAME_C: &str = "import pkg\n\n\ndef k():\n    return pkg.f()\n";

/// The files of [`five_places`].
const FIVE: [(&str, &str); 4] = [
    ("a.py", RENAME_A),
    ("pkg/__init__.py", RENAME_PKG),
    ("b.py", RENAME_B),
    ("c.py", RENAME_C),
];

/// The index of `files` with no reference but those the caller adds.
fn rename_index(files: &[(&str, &str)]) -> FakeIndex {
    FakeIndex::new(
        sorcerer_leyline_lang::by_name("python").expect("python is registered"),
        files,
    )
}

/// One commit of `files`, the fake indexer serving `index` for its tree and `edited` for
/// its tree with a rename's edits laid over it.
fn for_rename(files: &[(&str, &str)], index: FakeIndex, edited: FakeIndex) -> History {
    let mut h = History::new();
    for (path, text) in files {
        h.write(path, text);
    }
    h.fake("head", index.scip());
    h.fake_edited("edited", edited.scip());
    h.commit("head");
    h
}

/// The index of [`FIVE`]: `a.py:f` used in its own file, imported by `pkg`, used as
/// `a.f` in `b.py` and as `pkg.f` in `c.py`.
fn five_index() -> FakeIndex {
    rename_index(&FIVE)
        .refer(At("a.py", "f", 2), "a.py:f")
        .refer(At("pkg/__init__.py", "f", 1), "a.py:f")
        .refer(At("b.py", "f", 1), "a.py:f")
        .refer(At("c.py", "f", 1), "a.py:f")
}

/// [`FIVE`], whose edited tree's index is HEAD's carried through renaming `a.py:f` to
/// `start`.
fn five_places() -> History {
    for_rename(
        &FIVE,
        five_index(),
        five_index().renamed(&["a.py:f"], "start"),
    )
}

/// One commit of `files` whose edited tree's index is HEAD's as it is.
fn for_rename_alone(files: &[(&str, &str)], index: FakeIndex) -> History {
    let edited = index.renamed(&[], "");
    for_rename(files, index, edited)
}

/// Every file of the working folder outside the git directory, by path, with its bytes.
fn folder_of(root: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                out.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

/// `text` with each time a check took, `N.NNN s`, written `T s`.
fn untimed(text: &str) -> String {
    text.lines()
        .map(|line| match line.strip_prefix("checks: ") {
            Some(rest) => {
                let words: Vec<String> = rest
                    .split(' ')
                    .map(|w| {
                        let n = w.trim_end_matches(',');
                        if n.contains('.') && n.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
                            w.replacen(n, "T", 1)
                        } else {
                            w.to_string()
                        }
                    })
                    .collect();
                format!("checks: {}\n", words.join(" "))
            }
            None => format!("{line}\n"),
        })
        .collect()
}

/// `rename` with `args`, the indexer `program` found and the machine's git configuration
/// kept from it, expecting `code`; checks that the working folder and git's status are
/// as they were. Gives stdout, stderr with the times of the checks written `T`, and the
/// files beside the store.
fn rename_with(
    h: &History,
    program: &Path,
    args: &[&str],
    code: i32,
) -> (String, String, Vec<String>) {
    let home = tempfile::tempdir().unwrap();
    let mut env = vec![
        ("LEYLINE_SCIP_PYTHON", program.as_os_str().to_owned()),
        ("LEYLINE_NODE", h.node().as_os_str().to_owned()),
    ];
    env.extend(common::no_machine_config(home.path()));
    let before = folder_of(h.r.path());
    let status = h.r.git(&["status", "--porcelain"]);
    let args = [&["rename"][..], args].concat();
    let out = common::run_in_env(&h.store(), &h.r, &args, code, &env);
    if code != 0 {
        assert_eq!(folder_of(h.r.path()), before, "{}", out.stderr);
        assert_eq!(h.r.git(&["status", "--porcelain"]), status);
    }
    (out.stdout, untimed(&out.stderr), beside_store(h))
}

/// [`rename_with`] the fake indexer, for a failure: stdout is empty. Gives stderr and the
/// files beside the store.
fn rename_fails(h: &History, args: &[&str], code: i32) -> (String, Vec<String>) {
    let (stdout, stderr, files) = rename_with(h, &h.fake_program(), args, code);
    assert_eq!(stdout, "", "{stderr}");
    (stderr, files)
}

/// The files beside the store after the indexer ran on HEAD: the dependency file and the
/// tree's lock.
fn after_a_run(h: &History) -> Vec<String> {
    with_the_lock(h, &["s.deps.db"])
}

/// The words of a half that cannot be had for python at HEAD, for `why`.
fn rename_cannot(why: &str) -> String {
    format!("leyline: the dependency half cannot be had for python at HEAD: {why}\n")
}

/// No commit, and an ignore file that cannot be read, end `rename` before any line and
/// any file; with no indexer to be found, HEAD's half cannot be had, and only the
/// dependency file is made; a dependency file that is not a database fails it before any
/// line, left as it was.
#[test]
fn rename_fails_on_the_repository_the_ignore_file_or_the_half_before_any_line() {
    let got = ask(&TestRepo::new(), &["rename", "f", "start"], 1);
    pinned(&got, "leyline: the repository has no commits\n", &[]);
    assert_eq!(got.0.stdout, "");
    let ignore = tempfile::tempdir().unwrap();
    let file = ignore.path().join("ignore");
    std::fs::write(&file, b"\xff\xfe").unwrap();
    let file = file.to_str().unwrap();
    let got = ask(&repo(), &["--ignore-file", file, "rename", "f", "start"], 1);
    let unreadable = format!("leyline: cannot read the ignore file {file}: it is not UTF-8\n");
    pinned(&got, &unreadable, &[]);
    assert_eq!(got.0.stdout, "");
    let got = ask(&repo(), &["rename", "f", "start"], 1);
    let missing = rename_cannot("scip-python is not installed.\nRun `leyline setup`.");
    pinned(&got, &missing, &["s.deps.db"]);
    assert_eq!(got.0.stdout, "");

    let h = five_places();
    let deps = h.store().parent().unwrap().join("s.deps.db");
    std::fs::write(&deps, "garbage\n").unwrap();
    let got = rename_fails(&h, &["f", "start"], 1);
    let unusable = rename_cannot(
        "the dependency file cannot be used: store database error: file is not a database.",
    );
    assert_eq!(got, (unusable, vec!["s.deps.db".to_string()]));
    assert_eq!(std::fs::read(&deps).unwrap(), b"garbage\n");
    assert_eq!(h.fake_runs(), 0);
}

/// After the indexer's run, a target that names no definition, or several, fails with
/// exit 2, before a new name that is no identifier is looked at, and one only a language
/// with no indexer holds is said so; no store is made. A file over its budget makes
/// HEAD's half one that cannot be had.
#[test]
fn rename_finds_its_target_after_the_indexer_and_makes_no_store() {
    let none = "no definition matches nothing\n";
    let h = five_places();
    let got = rename_fails(&h, &["nothing", "start"], 2);
    assert_eq!(got, (format!("{}{none}", running(&h)), after_a_run(&h)));
    let got = rename_fails(&h, &["nothing", "2f"], 2);
    assert_eq!(got, (none.to_string(), after_a_run(&h)));

    let files = [
        ("a.py", "def f():\n    return 1\n"),
        ("b.py", "def f():\n    return 2\n"),
    ];
    let h = for_rename_alone(&files, rename_index(&files));
    let got = rename_fails(&h, &["f", "start"], 2);
    let several = "f matches 2 definitions:\n  a.py:f\n  b.py:f\n";
    assert_eq!(got, (format!("{}{several}", running(&h)), after_a_run(&h)));

    let sources = [("a.py", "def f():\n    return 1\n")];
    let files = [sources[0], ("q.hs", NO_INDEXER)];
    let h = for_rename_alone(&files, rename_index(&sources));
    let got = rename_fails(&h, &["qq", "start"], 2);
    let qq = "leyline: q.hs:qq is in a language with no indexer; this question needs the \
              dependency half\n";
    assert_eq!(got, (format!("{}{qq}", running(&h)), after_a_run(&h)));
    let got = rename_fails(&h, &["nothing", "start"], 2);
    assert_eq!(got, (none.to_string(), after_a_run(&h)));
    assert!(!h.store().exists());

    let h = five_places();
    let got = rename_fails(&h, &["--file-budget", "0.000000001", "f", "start"], 1);
    let over = rename_cannot(
        "a.py took longer than 0.000000001 s to analyse; add it to .leyline/ignore, or raise \
         --file-budget.",
    );
    assert_eq!(got, (format!("{}{over}", running(&h)), after_a_run(&h)));
}

/// The refusals of the target and of the names, after the indexer's run: a module, a new
/// name that is no identifier, the old name as the new, a name the language calls, old or
/// new; the clashes: the own name of another definition in the container, a name bound
/// at the top of the module, a file that imports the new name.
#[test]
fn rename_refuses_the_target_the_names_and_the_clashes_after_the_indexer() {
    let h = five_places();
    let module = format!(
        "{}leyline: a.py is a module; rename renames a function, a class, a constant or a \
         method\n",
        running(&h)
    );
    for (args, stderr) in [
        (["a.py", "start"], module.as_str()),
        (["f", "2f"], "leyline: \"2f\" is not an identifier\n"),
        (["f", "f"], "leyline: a.py:f is already named f\n"),
        (
            ["f", "g"],
            "leyline: g is already the own name of a.py:g, in the container of a.py:f\n",
        ),
    ] {
        let got = rename_fails(&h, &args, 1);
        assert_eq!(got, (stderr.to_string(), after_a_run(&h)), "{args:?}");
    }

    let files = [(
        "a.py",
        "def f():\n    return 1\n\n\ndef __getattr__(name):\n    return name\n",
    )];
    let h = for_rename_alone(&files, rename_index(&files));
    let old = format!(
        "{}leyline: __getattr__ is a name the language itself calls: a definition of that \
         name is not renamed\n",
        running(&h)
    );
    let new = "leyline: __call__ is a name the language itself calls: no definition is renamed \
               to it\n";
    for (args, stderr) in [
        (["__getattr__", "lookup"], old.as_str()),
        (["f", "__call__"], new),
    ] {
        let got = rename_fails(&h, &args, 1);
        assert_eq!(got, (stderr.to_string(), after_a_run(&h)), "{args:?}");
    }

    let files = [
        ("pkg/a.py", "from .b import *\n\n\ndef f():\n    return 1\n"),
        ("pkg/b.py", "def g():\n    return 2\n"),
    ];
    let h = for_rename_alone(&files, rename_index(&files));
    let got = rename_fails(&h, &["f", "g"], 1);
    let bound = "leyline: g is already bound at the top of pkg/a.py\n";
    assert_eq!(got, (format!("{}{bound}", running(&h)), after_a_run(&h)));

    let files = [
        ("a.py", "def f():\n    return 1\n"),
        (
            "b.py",
            "from a import f\nfrom c import g\n\n\ndef h():\n    return f(), g()\n",
        ),
        ("c.py", "def g():\n    return 2\n"),
    ];
    let index = rename_index(&files)
        .refer(At("b.py", "f", 1), "a.py:f")
        .refer(At("b.py", "f", 2), "a.py:f")
        .refer(At("b.py", "g", 1), "c.py:g")
        .refer(At("b.py", "g", 2), "c.py:g");
    let h = for_rename_alone(&files, index);
    let got = rename_fails(&h, &["f", "g"], 1);
    let imports = "leyline: b.py imports something under g\n";
    assert_eq!(got, (format!("{}{imports}", running(&h)), after_a_run(&h)));
}

/// `a.py` of a family: `Base.run`, overridden by `Child.run` and `Other.run`.
const RENAME_FAMILY_A: &str = "class Base:\n    def run(self):\n        return 1\n\n\n\
                               class Child(Base):\n    def run(self):\n        return 2\n\n\n\
                               class Other(Base):\n    def run(self):\n        return 3\n";

/// The refusals of a family, after the indexer's run: one that reaches outside the
/// repository; a symbol related where the engine reads no definition; a base that is not
/// settled, or settled on no class; the new name in a member's class.
#[test]
fn rename_refuses_a_family_that_cannot_be_worked_out_after_the_indexer() {
    let err = "class Err(Exception):\n    def with_traceback(self, tb):\n        return \
               self\n\n    def mine(self):\n        return 0\n";
    let files = [("a.py", err)];
    let index = rename_index(&files)
        .outside(At("a.py", "Exception", 1), "builtins/Exception#")
        .implements_outside("a.py:Err", "builtins/Exception#")
        .implements_outside(
            "a.py:Err.with_traceback",
            "builtins/BaseException#with_traceback().",
        );
    let h = for_rename_alone(&files, index);
    let got = rename_fails(&h, &["Err.with_traceback", "again"], 1);
    let outside = "leyline: a.py:Err.with_traceback implements elsewhere \
                   builtins/BaseException#with_traceback()., outside the repository: its \
                   family is not renamed\n";
    assert_eq!(got, (format!("{}{outside}", running(&h)), after_a_run(&h)));

    let nested = "def test():\n    class Pedantic(Base):\n        def run(self):\n            \
                  return 0\n";
    let files = [("a.py", RENAME_FAMILY_A), ("tests/t.py", nested)];
    let index = rename_index(&files)
        .implements("a.py:Child.run", "a.py:Base.run")
        .implements("a.py:Other.run", "a.py:Base.run")
        .define(At("tests/t.py", "run", 1), "tests/t.py:test.Pedantic.run")
        .implements("tests/t.py:test.Pedantic.run", "a.py:Base.run");
    let h = for_rename_alone(&files, index);
    let got = rename_fails(&h, &["a.py:Child.run", "go"], 1);
    let unplaced = "leyline: the index relates a.py:Base.run to a symbol at tests/t.py:3, where \
                    the engine reads no definition: its family cannot be worked out\n";
    assert_eq!(got, (format!("{}{unplaced}", running(&h)), after_a_run(&h)));

    let files = [(
        "a.py",
        "from lib import Thing\n\n\nclass C(Thing):\n    def run(self):\n        return 1\n",
    )];
    let h = for_rename_alone(&files, rename_index(&files));
    let got = rename_fails(&h, &["C.run", "go"], 1);
    let unsettled = "leyline: a.py:C names the base Thing, which is not settled: what a.py:C.run \
                     implements cannot be worked out\n";
    assert_eq!(
        got,
        (format!("{}{unsettled}", running(&h)), after_a_run(&h))
    );

    let files = [(
        "a.py",
        "def make():\n    return object\n\n\nclass C(make):\n    def run(self):\n        \
         return 1\n",
    )];
    let index = rename_index(&files).refer(At("a.py", "make", 2), "a.py:make");
    let h = for_rename_alone(&files, index);
    let got = rename_fails(&h, &["C.run", "go"], 1);
    let no_class = "leyline: a.py:C names the base make, which is settled on a.py:make, no \
                    class: what a.py:C.run implements cannot be worked out\n";
    assert_eq!(got, (format!("{}{no_class}", running(&h)), after_a_run(&h)));

    let files = [(
        "a.py",
        "class Base:\n    def run(self):\n        return 1\n\n\n\
         class Child(Base):\n    def run(self):\n        return 2\n\n    \
         def go(self):\n        return 3\n",
    )];
    let index = rename_index(&files)
        .refer(At("a.py", "Base", 2), "a.py:Base")
        .implements("a.py:Child", "a.py:Base")
        .implements("a.py:Child.run", "a.py:Base.run");
    let h = for_rename_alone(&files, index);
    let got = rename_fails(&h, &["Base.run", "go"], 1);
    let taken = "leyline: go is already the own name of a.py:Child.go, in the container of \
                 a.py:Child.run\n";
    assert_eq!(got, (format!("{}{taken}", running(&h)), after_a_run(&h)));
}

/// The refusals of the target's file, after the indexer's run: a stub beside it (before
/// a file to be edited that differs from HEAD), and the indexer not reading it, which the
/// picky stand-in gives: it runs twice, the second time leaving the file out, and its
/// error output is kept beside the dependency file.
#[test]
fn rename_refuses_a_target_file_with_a_stub_or_not_read_after_the_indexer() {
    let files = [
        ("pkg/a.py", "def f():\n    return 1\n"),
        ("pkg/a.pyi", "def f() -> int: ...\n"),
    ];
    let h = for_rename_alone(&files, rename_index(&files[..1]));
    let stub = "leyline: pkg/a.pyi is a stub beside pkg/a.py: the index resolves its names \
                through the stub, which the engine does not read\n";
    let got = rename_fails(&h, &["f", "start"], 1);
    assert_eq!(got, (format!("{}{stub}", running(&h)), after_a_run(&h)));
    h.write("pkg/a.py", "def f():\n    return 2\n");
    let got = rename_fails(&h, &["f", "start"], 1);
    assert_eq!(got, (stub.to_string(), after_a_run(&h)));

    let sources = [
        ("a.py", "def f():\n    return 1\n"),
        ("b.py", "from a import f\n"),
    ];
    let files = [sources[0], sources[1], (".fake-fails.pyi", "a.py\n")];
    let index = rename_index(&sources).refer(At("b.py", "f", 1), "a.py:f");
    let h = for_rename_alone(&files, index);
    let (stdout, stderr, files) = rename_with(&h, &h.picky(), &["f", "start"], 1);
    assert_eq!(stdout, "");
    assert_eq!(
        stderr,
        format!(
            "{}scip-python could not analyse a.py; running it again without that file…\n\
             leyline: the indexer did not read a.py, the target's file ({}): the index says \
             nothing of it\n",
            running(&h),
            sorcerer_leyline_testkit::PICKY_WHY
        )
    );
    let errors = format!("errors-{}.txt", head_tree(&h));
    assert_eq!(files, with_the_lock(&h, &[&errors, "s.deps.db"]));
}

/// Files to be edited that differ from HEAD in the working folder, changed, held for a
/// syntax error, or missing from it, are refused after the indexer's run, one line a
/// kind; so is an edit that takes a file past the size limit.
#[test]
fn rename_refuses_a_working_folder_that_differs_or_a_file_past_the_limit() {
    let h = five_places();
    h.write("b.py", format!("{RENAME_B}# more\n"));
    h.remove("c.py");
    h.write("pkg/__init__.py", "from a import f\ndef (:\n");
    h.write("d.py", "x = 1\n");
    let got = rename_fails(&h, &["f", "start"], 1);
    let differ = "leyline: these files to be edited differ from HEAD in the working folder: \
                  b.py, pkg/__init__.py\nleyline: these files to be edited are missing from \
                  the working folder: c.py\n";
    assert_eq!(got, (format!("{}{differ}", running(&h)), after_a_run(&h)));

    let mut a = String::from("def f():\n    return 1\n");
    a.push_str(&"#".repeat(1_048_576 - a.len()));
    let files = [("a.py", a.as_str())];
    let index = rename_index(&files);
    let edited = index.renamed(&["a.py:f"], "start");
    let h = for_rename(&files, index, edited);
    let got = rename_fails(&h, &["f", "start"], 1);
    let past = "leyline: renaming makes a.py 1048580 bytes long, over the size limit of 1048576 \
                bytes on a file the engine reads: a commit of it would not be read\n";
    assert_eq!(got, (format!("{}{past}", running(&h)), after_a_run(&h)));
}

/// A file to be edited that is a symbolic link is refused after the indexer's run.
#[test]
fn rename_refuses_a_file_to_be_edited_that_is_a_link() {
    let test = "rename_refuses_a_file_to_be_edited_that_is_a_link";
    let h = five_places();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("b.py"), RENAME_B).unwrap();
    std::fs::remove_file(h.r.path().join("b.py")).unwrap();
    let made = sorcerer_leyline_platform::testing::link_to(
        &outside.path().join("b.py"),
        &h.r.path().join("b.py"),
    );
    if let Err(e) = made {
        let why = format!("this machine cannot make a link: {e}");
        sorcerer_leyline_platform::testing::not_run(test, &why);
        return;
    }
    let got = rename_fails(&h, &["f", "start"], 1);
    let link = "leyline: these files to be edited are symbolic links, or are reached through \
                one, in the working folder: b.py\n";
    assert_eq!(got, (format!("{}{link}", running(&h)), after_a_run(&h)));
}

/// A failed check says the times of the checks run, then fails, after the indexer's run:
/// the read-back alone; "indexed again" and "resolved again" both.
#[test]
fn rename_says_the_time_of_the_checks_then_fails_one() {
    let edited = five_index().renamed(&["a.py:f"], "class");
    let h = for_rename(&FIVE, five_index(), edited);
    let got = rename_fails(&h, &["f", "class"], 1);
    let parses = |at: &str| format!("  {at}  expected a file that parses, found a syntax error\n");
    let read_back = format!(
        "{}checks: read back T s\nleyline: the rename fails the check read back; nothing \
         written\n{}{}{}{}",
        running(&h),
        parses("a.py:1"),
        parses("b.py:5"),
        parses("c.py:5"),
        parses("pkg/__init__.py:1")
    );
    assert_eq!(got, (read_back, after_a_run(&h)));

    let edited = five_index()
        .renamed(&["a.py:f"], "start")
        .without(At("b.py", "start", 1));
    let h = for_rename(&FIVE, five_index(), edited);
    let got = rename_fails(&h, &["f", "start"], 1);
    let both = "checks: read back T s, indexed again T s\nleyline: the rename fails the check \
                indexed again; nothing written\n  b.py:5  expected the symbol defined at \
                a.py:1, found nothing\nleyline: the rename fails the check resolved again; \
                nothing written\n  b.py:5  expected a.py:f, found nothing\n";
    assert_eq!(got, (format!("{}{both}", running(&h)), after_a_run(&h)));
}

/// "indexed again" fails at a place of a file the engine does not read, whose line is
/// read from HEAD's tree, and when the indexer cannot analyse a file of the edited tree.
#[test]
fn rename_fails_a_check_in_a_file_not_read_or_on_a_run_that_fails() {
    let fetch_a = "def fetch():\n    return 1\n";
    let fetch_b = "from a import fetch\n\n\ndef use():\n    return fetch()\n";
    let other = "def other():\n    return 0\n";
    let stub_b = "from a import fetch\nfrom c import other\n\n\ndef use() -> int:\n    return \
                  fetch() + other()\n";
    let files = [
        ("a.py", fetch_a),
        ("b.py", fetch_b),
        ("c.py", other),
        ("lib/b.pyi", stub_b),
    ];
    let head = || {
        rename_index(&files)
            .refer(At("b.py", "fetch", 1), "a.py:fetch")
            .refer(At("b.py", "fetch", 2), "a.py:fetch")
            .refer(At("lib/b.pyi", "fetch", 1), "a.py:fetch")
            .refer(At("lib/b.pyi", "fetch", 2), "a.py:fetch")
            .refer(At("lib/b.pyi", "other", 1), "c.py:other")
            .refer(At("lib/b.pyi", "other", 2), "c.py:other")
    };
    let edited = head()
        .renamed(&["a.py:fetch"], "retrieve")
        .without(At("lib/b.pyi", "other", 2))
        .local(At("lib/b.pyi", "other", 2), 1);
    let h = for_rename(&files, head(), edited);
    let got = rename_fails(&h, &["fetch", "retrieve"], 1);
    let in_the_stub = "checks: read back T s, indexed again T s\nleyline: the rename fails the \
                       check indexed again; nothing written\n  lib/b.pyi:6  expected the \
                       symbol defined at c.py:1, found a local\n";
    assert_eq!(
        got,
        (format!("{}{in_the_stub}", running(&h)), after_a_run(&h))
    );

    let sources = [("a.py", fetch_a), ("b.py", fetch_b)];
    let files = [sources[0], sources[1], (".fake-fails.pyi", "b.py\n")];
    let index = rename_index(&sources)
        .refer(At("b.py", "fetch", 1), "a.py:fetch")
        .refer(At("b.py", "fetch", 2), "a.py:fetch");
    let edited = index.renamed(&["a.py:fetch"], "retrieve");
    let h = for_rename(&files, index, edited);
    // HEAD's half is stored by a run of the fake indexer; the picky one runs only on the
    // edited tree, and fails without a word on stderr.
    rename_with(
        &h,
        &h.fake_program(),
        &["fetch", "retrieve", "--dry-run"],
        0,
    );
    let (stdout, stderr, files) = rename_with(&h, &h.picky(), &["fetch", "retrieve"], 1);
    assert_eq!(stdout, "");
    assert_eq!(
        stderr,
        "checks: read back T s, indexed again T s\nleyline: the rename fails the check indexed \
         again: the indexer's run on the edited tree failed: scip-python could not analyse \
         more than 5 files (b.py); nothing written\n"
    );
    assert_eq!(files, after_a_run(&h));
}

/// A failed check names each place, by path then line, the two checks in turn.
#[test]
fn rename_fails_both_checks_at_several_places() {
    let elsewhere = "class Base:\n    def run(self):\n        return 1\n\n\n\
                     class Child(Base):\n    def run(self):\n        return 2\n\n\n\
                     def use(obj):\n    return obj.run()\n";
    let files = [("a.py", elsewhere)];
    let head = || {
        rename_index(&files)
            .refer(At("a.py", "Base", 2), "a.py:Base")
            .define(At("a.py", "run", 2), "a.py:Base.run")
            .refer(At("a.py", "run", 3), "a.py:Base.run")
            .implements("a.py:Child", "a.py:Base")
            .implements("a.py:Child.run", "a.py:Base.run")
    };
    let edited = head()
        .renamed(&["a.py:Base.run", "a.py:Child.run"], "go")
        .without(At("a.py", "go", 2))
        .define(At("a.py", "go", 2), "a.py:Child.run");
    let h = for_rename(&files, head(), edited);
    let got = rename_fails(&h, &["Base.run", "go"], 1);
    let several = "checks: read back T s, indexed again T s\n\
                   leyline: the rename fails the check indexed again; nothing written\n  \
                   a.py:2  expected a definition of the symbol defined at a.py:2, a.py:7, found \
                   a definition of the symbol defined at a.py:2\n  \
                   a.py:7  expected a definition of the symbol defined at a.py:2, a.py:7 and a \
                   definition of the symbol defined at a.py:7, found a definition of the symbol \
                   defined at a.py:7\n  \
                   a.py:7  expected implements the symbol defined at a.py:2, a.py:7, found no \
                   such relation\n  \
                   a.py:7  expected no such relation, found implements the symbol defined at \
                   a.py:2\n  \
                   a.py:12  expected the symbol defined at a.py:2, a.py:7, found the symbol \
                   defined at a.py:2\n\
                   leyline: the rename fails the check resolved again; nothing written\n  \
                   a.py:12  expected a.py:Base.run and a.py:Child.run, found a.py:Base.go\n";
    assert_eq!(got, (format!("{}{several}", running(&h)), after_a_run(&h)));
}

/// A rename that passes says the indexer's run, then the times of both checks, and makes
/// no store: as a dry run it writes nothing; otherwise it writes the files that hold an
/// edit.
#[test]
fn rename_says_the_indexer_then_the_checks_and_makes_no_store() {
    let h = five_places();
    let program = h.fake_program();
    let (stdout, stderr, files) = rename_with(&h, &program, &["f", "start", "--dry-run"], 0);
    let checks = "checks: read back T s, indexed again T s\n";
    assert_eq!(stderr, format!("{}{checks}", running(&h)));
    assert_eq!(files, after_a_run(&h));
    let report = "a.py:f  1\na.py:g  1\nb.py:h  1\nc.py:k  1\npkg/__init__.py  1\nfiles:\n  \
                  a.py  2\n  b.py  1\n  c.py  1\n  pkg/__init__.py  1\nnot settled: 0\n\
                  mentions: 0\nfiles not read: 0\n";
    let dry = "dry run: a.py:f to start, 5 places in 4 files; nothing written\n";
    assert_eq!(stdout, format!("{report}{dry}"));
    assert_eq!(h.r.git(&["status", "--porcelain"]), "");
    let (stdout, stderr, files) = rename_with(&h, &program, &["f", "start"], 0);
    assert_eq!(stderr, checks);
    assert_eq!(files, after_a_run(&h));
    let renamed = "renamed a.py:f to start, 5 places in 4 files\n";
    assert_eq!(stdout, format!("{report}{renamed}"));
    assert_eq!(
        h.r.git(&["status", "--porcelain"]),
        "M a.py\n M b.py\n M c.py\n M pkg/__init__.py"
    );
    assert!(!h.store().exists());
}

// `rename`'s write: each way it can fail that a test can reach without the real indexer,
// and a success, pinned with the whole of stderr, the exit code, stdout, the files beside
// the store and every file of the working folder afterwards. A file that changes after
// the temporary files are written, a move into place that fails and the put-back after
// it happen only between two steps of the write, where no program the command runs can
// reach. A link put on the way after the folder was read, and a file that cannot be read
// again (a directory in its place), could be made by the indexer run during the checks,
// but the test kit's stand-in for it has no step that makes either. The write's own unit
// tests cover all of these.

/// [`five_places`] after the rename of `a.py:f` to `start`, file by file.
const RENAME_A_START: &str = "def start():\n    return 1\n\n\ndef g():\n    return start()\n";
const RENAME_PKG_START: &str = "from a import start\n";
const RENAME_B_START: &str = "import a\n\n\ndef h():\n    return a.start()\n";
const RENAME_C_START: &str = "import pkg\n\n\ndef k():\n    return pkg.start()\n";

/// `folder`, a working folder by path, with the file `path` of the repository `h` holding
/// `bytes`.
fn with_file(
    h: &History,
    mut folder: std::collections::BTreeMap<std::path::PathBuf, Vec<u8>>,
    path: &str,
    bytes: &str,
) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let full = path
        .split('/')
        .fold(h.r.path().to_path_buf(), |full, part| full.join(part));
    assert!(folder.contains_key(&full), "{path} is in the folder");
    folder.insert(full, bytes.as_bytes().to_vec());
    folder
}

/// `rename` with `args` and the indexer `program` found, expecting `code`, as
/// [`rename_with`] runs it, but leaving the working folder to the caller. Gives stdout,
/// stderr with the times of the checks written `T`, and the files beside the store.
fn rename_leaving_the_folder(
    h: &History,
    program: &Path,
    args: &[&str],
    code: i32,
) -> (String, String, Vec<String>) {
    let home = tempfile::tempdir().unwrap();
    let mut env = vec![
        ("LEYLINE_SCIP_PYTHON", program.as_os_str().to_owned()),
        ("LEYLINE_NODE", h.node().as_os_str().to_owned()),
    ];
    env.extend(common::no_machine_config(home.path()));
    let args = [&["rename"][..], args].concat();
    let out = common::run_in_env(&h.store(), &h.r, &args, code, &env);
    (out.stdout, untimed(&out.stderr), beside_store(h))
}

/// A rename that passes writes each file that holds an edit, after the times of the
/// checks, and nothing else: every other file as it was, no temporary file left.
#[test]
fn rename_writes_each_file_that_holds_an_edit_and_nothing_else() {
    let h = five_places();
    let before = folder_of(h.r.path());
    let (stdout, stderr, files) =
        rename_leaving_the_folder(&h, &h.fake_program(), &["f", "start"], 0);
    let report = "a.py:f  1\na.py:g  1\nb.py:h  1\nc.py:k  1\npkg/__init__.py  1\nfiles:\n  \
                  a.py  2\n  b.py  1\n  c.py  1\n  pkg/__init__.py  1\nnot settled: 0\n\
                  mentions: 0\nfiles not read: 0\n";
    let renamed = "renamed a.py:f to start, 5 places in 4 files\n";
    assert_eq!(stdout, format!("{report}{renamed}"));
    let checks = "checks: read back T s, indexed again T s\n";
    assert_eq!(stderr, format!("{}{checks}", running(&h)));
    assert_eq!(files, after_a_run(&h));
    let after = with_file(&h, before, "a.py", RENAME_A_START);
    let after = with_file(&h, after, "b.py", RENAME_B_START);
    let after = with_file(&h, after, "c.py", RENAME_C_START);
    let after = with_file(&h, after, "pkg/__init__.py", RENAME_PKG_START);
    assert_eq!(folder_of(h.r.path()), after);
}

/// A file to be edited that is saved while the indexer runs on the edited tree, after
/// the folder was read, stops the write when it is read again: the times of the checks,
/// then the failure, exit 1, and every file as it was but the one saved, as saved.
#[test]
fn rename_whose_file_is_saved_during_the_checks_writes_nothing() {
    let h = five_places();
    // HEAD's half is stored by a run of the fake indexer; the saving one runs only on the
    // edited tree.
    rename_with(&h, &h.fake_program(), &["f", "start", "--dry-run"], 0);
    let saved = "import a\n\n\ndef h():\n    return a.f()  # saved\n";
    let program = sorcerer_leyline_testkit::StandIn::new(h.tools(), "saving-indexer")
        .version("fake 1.0")
        .log(&h.tools().join("runs.log"))
        .save_holding(&h.r.path().join("b.py"), saved, 0)
        .copy_index(h.tools())
        .write();
    let before = folder_of(h.r.path());
    let got = rename_leaving_the_folder(&h, &program, &["f", "start"], 1);
    let changed = "checks: read back T s, indexed again T s\nleyline: b.py changed in the \
                   working folder after it was read; nothing written\n";
    assert_eq!(got, (String::new(), changed.to_string(), after_a_run(&h)));
    assert_eq!(folder_of(h.r.path()), with_file(&h, before, "b.py", saved));
}

/// A file to be edited in a folder where no file can be made stops the write when its
/// new content cannot be written beside it, after the temporary files of the files
/// before it in path order were: the times of the checks, then the failure with the
/// system's words, exit 1, every file as it was and no temporary file left.
#[test]
fn rename_that_cannot_write_beside_a_file_writes_nothing() {
    let test = "rename_that_cannot_write_beside_a_file_writes_nothing";
    let h = five_places();
    let locked = h.r.path().join("pkg");
    if let Err(e) = sorcerer_leyline_platform::testing::forbid_writing(&locked) {
        assert_eq!(e.kind(), std::io::ErrorKind::Unsupported, "{e}");
        let why = format!("a folder cannot be closed to writing ({e})");
        sorcerer_leyline_platform::testing::cannot_here(test, &why);
        return;
    }
    // The system's words for a file that cannot be made there, as the write makes one.
    let probe = sorcerer_leyline_platform::files::create_new_private(&locked.join("probe"));
    let why = probe
        .expect_err("no file can be made in the folder")
        .to_string();
    let before = folder_of(h.r.path());
    let got = rename_leaving_the_folder(&h, &h.fake_program(), &["f", "start"], 1);
    let after = folder_of(h.r.path());
    sorcerer_leyline_platform::testing::allow_writing(&locked).unwrap();
    let not_written = format!(
        "{}checks: read back T s, indexed again T s\nleyline: cannot write pkg/__init__.py: \
         {why}; nothing written\n",
        running(&h)
    );
    assert_eq!(got, (String::new(), not_written, after_a_run(&h)));
    assert_eq!(after, before);
}

// `rename`'s answer: each exit code a rename that is not refused and does not fail ends
// with, and what stands for it: 0 when the three lists of what was not updated are
// empty, 3 when one holds an item, whether it is a dry run or the files are written;
// in text and in JSON, with what a dry run leaves in the working folder and beside the
// store (nothing changed) and what a write leaves.

/// The report of [`five_places`] renamed `a.py:f` to `start`, in text, before its last
/// line.
const FIVE_REPORT: &str = "a.py:f  1\na.py:g  1\nb.py:h  1\nc.py:k  1\npkg/__init__.py  1\n\
                           files:\n  a.py  2\n  b.py  1\n  c.py  1\n  pkg/__init__.py  1\n";

/// [`FIVE`] with a text file that mentions `f` and a file of the language that the
/// engine's ignore file leaves out, committed, and a file of the language not committed
/// that writes `f`: an item in each of the three lists of what a rename of `a.py:f` does
/// not update.
fn listed_places() -> History {
    let mut h = History::new();
    for (path, text) in FIVE {
        h.write(path, text);
    }
    h.write("notes.txt", "call f here\n");
    h.write(".leyline/ignore", "skip.py\n");
    h.write("skip.py", "f = 0\n");
    h.fake("head", five_index().scip());
    h.fake_edited("edited", five_index().renamed(&["a.py:f"], "start").scip());
    h.commit("head");
    h.write("d.py", "f = 1\n");
    h
}

/// The report of a rename of [`FIVE`] as JSON, `lists` its three lists of what was not
/// updated and `written` whether the files were.
fn five_json(lists: &str, written: bool) -> String {
    format!(
        "{{\n  \"target\": \"a.py:f\",\n  \"new\": \"start\",\n  \"family\": [],\n  \
         \"edits\": [\n    {{\n      \"address\": \"a.py:f\",\n      \"places\": 1\n    \
         }},\n    {{\n      \"address\": \"a.py:g\",\n      \"places\": 1\n    }},\n    \
         {{\n      \"address\": \"b.py:h\",\n      \"places\": 1\n    }},\n    {{\n      \
         \"address\": \"c.py:k\",\n      \"places\": 1\n    }},\n    {{\n      \
         \"address\": \"pkg/__init__.py\",\n      \"places\": 1\n    }}\n  ],\n  \
         \"files\": [\n    {{\n      \"path\": \"a.py\",\n      \"places\": 2\n    }},\n    \
         {{\n      \"path\": \"b.py\",\n      \"places\": 1\n    }},\n    {{\n      \
         \"path\": \"c.py\",\n      \"places\": 1\n    }},\n    {{\n      \"path\": \
         \"pkg/__init__.py\",\n      \"places\": 1\n    }}\n  ],\n  \"exports\": [],\n\
         {lists}  \"read_as_changed\": [],\n  \"written\": {written}\n}}\n"
    )
}

/// The three lists of [`five_json`] when they are empty.
const NONE_LISTED: &str =
    "  \"not_settled\": [],\n  \"mentions\": [],\n  \"files_not_read\": [],\n";

/// The three lists of [`five_json`] for [`listed_places`].
const LISTED_JSON: &str = "  \"not_settled\": [\n    {\n      \"path\": \"d.py\",\n      \
                           \"line\": 1,\n      \"definition\": \"d.py:f\",\n      \"text\": \
                           \"f\",\n      \"reason\": \"not committed\"\n    }\n  ],\n  \
                           \"mentions\": [\n    {\n      \"path\": \"notes.txt\",\n      \
                           \"line\": 1\n    }\n  ],\n  \"files_not_read\": [\n    {\n      \
                           \"path\": \"skip.py\",\n      \"reason\": \"ignored\"\n    }\n  ],\n";

/// The three lists of [`listed_places`] in text.
const LISTED_TEXT: &str = "not settled: 1\n  d.py:1  f  d.py:f  not committed\nmentions: 1\n  \
                           notes.txt:1\nfiles not read: 1\n  skip.py  ignored\n";

/// A dry run that passes, in text and in JSON, ends with 0 when nothing is listed, and
/// leaves every file of the working folder and every file beside the store as it was.
#[test]
fn rename_as_a_dry_run_ends_with_0_and_changes_nothing_in_the_folder_or_beside_the_store() {
    let h = five_places();
    let before = folder_of(h.r.path());
    let program = h.fake_program();
    let checks = "checks: read back T s, indexed again T s\n";
    let got = rename_leaving_the_folder(&h, &program, &["f", "start", "--dry-run"], 0);
    let dry = "not settled: 0\nmentions: 0\nfiles not read: 0\ndry run: a.py:f to start, 5 \
               places in 4 files; nothing written\n";
    let text = format!("{FIVE_REPORT}{dry}");
    let stderr = format!("{}{checks}", running(&h));
    assert_eq!(got, (text, stderr, after_a_run(&h)));
    assert_eq!(folder_of(h.r.path()), before);

    let got = rename_leaving_the_folder(&h, &program, &["f", "start", "--dry-run", "--json"], 0);
    let json = five_json(NONE_LISTED, false);
    assert_eq!(got, (json, checks.to_string(), after_a_run(&h)));
    assert_eq!(folder_of(h.r.path()), before);
    assert_eq!(h.r.git(&["status", "--porcelain"]), "");
}

/// A rename with an item in one of the three lists ends with 3, in text and in JSON: as
/// a dry run, which changes nothing, and when it writes the files that hold an edit.
#[test]
fn rename_with_an_item_listed_ends_with_3_as_a_dry_run_and_when_it_writes() {
    let h = listed_places();
    let before = folder_of(h.r.path());
    let program = h.fake_program();
    let checks = "checks: read back T s, indexed again T s\n";
    let got = rename_leaving_the_folder(&h, &program, &["f", "start", "--dry-run"], 3);
    let dry = "dry run: a.py:f to start, 5 places in 4 files; nothing written\n";
    let text = format!("{FIVE_REPORT}{LISTED_TEXT}{dry}");
    let stderr = format!("{}{checks}", running(&h));
    assert_eq!(got, (text, stderr, after_a_run(&h)));
    assert_eq!(folder_of(h.r.path()), before);

    let got = rename_leaving_the_folder(&h, &program, &["f", "start", "--dry-run", "--json"], 3);
    let json = five_json(LISTED_JSON, false);
    assert_eq!(got, (json, checks.to_string(), after_a_run(&h)));
    assert_eq!(folder_of(h.r.path()), before);

    let got = rename_leaving_the_folder(&h, &program, &["f", "start"], 3);
    let renamed = "renamed a.py:f to start, 5 places in 4 files\n";
    let text = format!("{FIVE_REPORT}{LISTED_TEXT}{renamed}");
    assert_eq!(got, (text, checks.to_string(), after_a_run(&h)));
    let after = with_file(&h, before, "a.py", RENAME_A_START);
    let after = with_file(&h, after, "b.py", RENAME_B_START);
    let after = with_file(&h, after, "c.py", RENAME_C_START);
    let after = with_file(&h, after, "pkg/__init__.py", RENAME_PKG_START);
    assert_eq!(folder_of(h.r.path()), after);
}

/// A rename that writes says so in JSON, with the status of its lists: 0 when they are
/// empty, 3 when one holds an item.
#[test]
fn rename_that_writes_says_so_in_json_and_ends_with_0_or_3() {
    for (h, lists, code) in [
        (five_places(), NONE_LISTED, 0),
        (listed_places(), LISTED_JSON, 3),
    ] {
        let before = folder_of(h.r.path());
        let got = rename_leaving_the_folder(&h, &h.fake_program(), &["f", "start", "--json"], code);
        let checks = "checks: read back T s, indexed again T s\n";
        let stderr = format!("{}{checks}", running(&h));
        assert_eq!(got, (five_json(lists, true), stderr, after_a_run(&h)));
        let after = with_file(&h, before, "a.py", RENAME_A_START);
        let after = with_file(&h, after, "b.py", RENAME_B_START);
        let after = with_file(&h, after, "c.py", RENAME_C_START);
        let after = with_file(&h, after, "pkg/__init__.py", RENAME_PKG_START);
        assert_eq!(folder_of(h.r.path()), after);
    }
}

// `city --watch`: every way it can end before it serves that a test can reach, then
// what it says and makes while it serves. Outside a repository it fails as `city` does
// (`tests/live.rs`); a token that cannot be made and an interrupt that cannot be caught
// cannot be reached from here.

/// The most a run of `city --watch` that is expected to end at once may take.
const ENDS_WITHIN: std::time::Duration = std::time::Duration::from_secs(30);

/// `leyline -C <repo> --store <dir>/s.db <args>` as [`ask`] runs it, but failing when it
/// has not ended within [`ENDS_WITHIN`]: for a `city --watch` that is expected to end
/// before it serves.
fn ask_ending(r: &TestRepo, args: &[&str], code: i32) -> (Out, Vec<String>) {
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let path = tempfile::tempdir().unwrap();
    let out = crate::common::leyline_command()
        .env("LEYLINE_HOME", home.path())
        .env_remove("LEYLINE_SCIP_PYTHON")
        .env_remove("LEYLINE_NODE")
        .env("PATH", path.path())
        .timeout(ENDS_WITHIN)
        .arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(dir.path().join("s.db"))
        .args(args)
        .assert()
        .code(code)
        .get_output()
        .clone();
    let out = Out {
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    };
    let files = beside(dir.path());
    (out, files)
}

/// What clap says under an error in the arguments of `city`, its usage line `usage`.
fn refused_by_clap(error: &str, usage: &str) -> String {
    // clap names the program by its file's name, with the system's extension for one.
    let program = format!("leyline{}", std::env::consts::EXE_SUFFIX);
    format!(
        "error: {error}\n\nUsage: {program} city {usage}\n\nFor more information, try \
         '--help'.\n"
    )
}

/// The arguments `--watch` cannot be given with, and `--port` without it: refused by
/// clap with exit 2, before the repository is looked for, the address printed or the
/// store made.
#[test]
fn city_watch_refuses_its_arguments_before_anything_is_looked_at() {
    let watch_usage = "--watch [<PATH>] [A] [B] [PATH]";
    let cases: [(&[&str], String); 6] = [
        (
            &["city", "--watch", "--json"],
            refused_by_clap(
                "the argument '--watch [<PATH>]' cannot be used with '--json'",
                watch_usage,
            ),
        ),
        (
            &["city", "--watch", "--out", "d"],
            refused_by_clap(
                "the argument '--watch [<PATH>]' cannot be used with '--out <DIR>'",
                watch_usage,
            ),
        ),
        (
            &["city", "HEAD", "HEAD", "--watch"],
            refused_by_clap(
                "the argument '[A]' cannot be used with '--watch [<PATH>]'",
                "<A> <B> [PATH]",
            ),
        ),
        (
            &["city", "--watch", "a", "b"],
            refused_by_clap(
                "the argument '--watch [<PATH>]' cannot be used with '[A]'",
                watch_usage,
            ),
        ),
        (
            &["city", "--port", "1"],
            refused_by_clap(
                "the following required arguments were not provided:\n  --watch [<PATH>]",
                "--watch [<PATH>] --port <PORT> [A] [B] [PATH]",
            ),
        ),
        (
            &["city", "--watch", "src", "--no-code", "--code-limit", "5"],
            refused_by_clap(
                "the argument '--no-code' cannot be used with '--code-limit <BYTES>'",
                "--watch [<PATH>] --no-code [A] [B] [PATH]",
            ),
        ),
    ];
    for (args, stderr) in cases {
        let got = ask_ending(&repo(), args, 2);
        pinned(&got, &stderr, &[]);
        assert_eq!(got.0.stdout, "", "{args:?}");
    }
    assert!(!repo().path().join("d").exists());
}

/// An ignore file that cannot be read, named or in the tree, ends `city --watch` first:
/// before the folder is watched, the port listened on or the address printed, and before
/// the store is made.
#[test]
fn city_watch_fails_on_the_ignore_file_before_the_address_and_the_store() {
    let ignore = tempfile::tempdir().unwrap();
    let file = ignore.path().join("ignore");
    std::fs::write(&file, b"\xff\xfe").unwrap();
    let file = file.to_str().unwrap();
    let got = ask_ending(&repo(), &["--ignore-file", file, "city", "--watch"], 1);
    pinned(
        &got,
        &format!("leyline: cannot read the ignore file {file}: it is not UTF-8\n"),
        &[],
    );
    assert_eq!(got.0.stdout, "");

    let r = repo();
    std::fs::create_dir_all(r.path().join(".leyline/ignore")).unwrap();
    // The ignore file as the program names it: under the canonical root.
    let root = sorcerer_leyline_platform::paths::canonical(r.path()).unwrap();
    let got = ask_ending(&r, &["city", "--watch"], 1);
    pinned(
        &got,
        &format!(
            "leyline: cannot read the ignore file {}: it is not a regular file\n",
            root.join(".leyline").join("ignore").display()
        ),
        &[],
    );
    assert_eq!(got.0.stdout, "");
}

/// A port that cannot be listened on ends `city --watch` before the address is printed,
/// and no store is made. The system's words are read by listening on it here too.
#[test]
fn city_watch_on_a_port_in_use_fails_before_the_address_and_the_store() {
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port();
    let why = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap_err();
    let port = port.to_string();
    let got = ask_ending(&repo(), &["city", "--watch", "--port", &port], 1);
    pinned(
        &got,
        &format!("leyline: cannot listen on 127.0.0.1:{port}: {why}\n"),
        &[],
    );
    assert_eq!(got.0.stdout, "");
}

/// A stdout that cannot take the address (a pipe whose reader is gone) ends
/// `city --watch` with exit 1 after it listened: nothing is served, no store is made,
/// and the process ends. The system's words are read by writing into such a pipe here.
#[test]
fn city_watch_whose_address_cannot_be_written_fails_and_ends() {
    use std::io::{Read, Write};
    use std::process::Stdio;

    let (reader, mut writer) = std::io::pipe().unwrap();
    drop(reader);
    let why = writer.write_all(b"x").unwrap_err();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let r = repo();
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let path = tempfile::tempdir().unwrap();
    let mut child = crate::common::leyline_program()
        .env("LEYLINE_HOME", home.path())
        .env_remove("LEYLINE_SCIP_PYTHON")
        .env_remove("LEYLINE_NODE")
        .env("PATH", path.path())
        .arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(dir.path().join("s.db"))
        .args(["city", "--watch"])
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stderr.take().unwrap();
    let stderr = std::thread::spawn(move || {
        let mut text = String::new();
        pipe.read_to_string(&mut text).unwrap();
        text
    });
    let start = std::time::Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if start.elapsed() > ENDS_WITHIN {
            let _ = child.kill();
            let _ = child.wait();
            panic!("city --watch did not end within 30 s");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    assert_eq!(status.code(), Some(1));
    assert_eq!(
        stderr.join().unwrap(),
        format!("leyline: cannot write output: {why}\n")
    );
    assert_eq!(beside(dir.path()), Vec::<String>::new());
}

/// A store that is not a database does not end `city --watch`: the address is printed,
/// each answer fails, said on stderr and in the state, and the store is left as it was.
/// The interrupt ends it with exit 0 and nothing more said.
#[test]
fn city_watch_with_a_store_that_is_not_a_database_serves_and_says_why_its_answer_fails() {
    let r = repo();
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("s.db");
    std::fs::write(&store, "not a database\n").unwrap();
    let w = common::watch_with(r.path(), &store, &[], &[]);
    let state = w.until("a failure", |s| s["state"] == "failed");
    let why = "leyline: store database error: file is not a database";
    assert_eq!(state["error"], why);
    assert_eq!(w.interrupt(), (0, format!("{why}\n")));
    assert_eq!(beside(dir.path()), ["s.db"]);
    assert_eq!(std::fs::read_to_string(&store).unwrap(), "not a database\n");
}

/// Served and interrupted, `city --watch` says nothing on stderr and ends with exit 0;
/// it makes the store, and with `--deps` the dependency file too once the reach is had
/// or failed (no indexer is found here).
#[test]
fn city_watch_makes_the_store_and_with_deps_the_dependency_file() {
    let r = repo();
    for (args, files) in [
        (&[][..], &["s.db"][..]),
        (&["--deps"][..], &["s.db", "s.deps.db"][..]),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let w = common::watch_with(r.path(), &dir.path().join("s.db"), args, &[]);
        let state = w.settled(0);
        if args.is_empty() {
            assert!(state["reach"].is_null(), "{state}");
        } else {
            assert_eq!(state["reach"], "failed", "{state}");
        }
        assert_eq!(w.interrupt(), (0, String::new()), "{args:?}");
        assert_eq!(beside(dir.path()), files, "{args:?}");
    }
}

// ---- `doctor` and `setup`: the whole of each output, and what is left on the disk ----

/// The folders of one run of `doctor` or `setup`: the user's folder, empty; a folder of
/// stand-ins for `PATH` to name; a helper program in a folder of its own; and the
/// folder of the store, empty, outside any repository.
struct Machine {
    _dir: tempfile::TempDir,
    home: std::path::PathBuf,
    bin: std::path::PathBuf,
    node: std::path::PathBuf,
    stores: std::path::PathBuf,
}

impl Machine {
    fn new() -> Machine {
        let dir = tempfile::tempdir().unwrap();
        let [home, bin, helpers, stores] =
            ["home", "bin", "helpers", "stores"].map(|name| dir.path().join(name));
        for folder in [&home, &bin, &helpers, &stores] {
            std::fs::create_dir_all(folder).unwrap();
        }
        Machine {
            node: sorcerer_leyline_testkit::helper_program(&helpers),
            _dir: dir,
            home,
            bin,
            stores,
        }
    }

    fn store(&self) -> std::path::PathBuf {
        self.stores.join("s.db")
    }

    /// The dependency file beside the store, as the program names it.
    fn deps_file(&self) -> std::path::PathBuf {
        sorcerer_leyline_store::SqliteDepsStore::path_beside(&self.store())
    }

    /// Where `setup`'s copy goes in the user's folder.
    fn folder(&self) -> std::path::PathBuf {
        common::setup_copy(&self.home).0
    }

    /// A stand-in where `setup` would have installed its copy, giving `version`.
    fn install_copy(&self, version: &str, tools: &Path) -> std::path::PathBuf {
        let (_, program) = common::setup_copy(&self.home);
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        common::stand_in_indexer(version, tools, &program).write()
    }

    /// A stand-in indexer in the folder `PATH` names, giving `version`.
    fn on_path(&self, version: &str, tools: &Path) -> std::path::PathBuf {
        common::stand_in_indexer(version, tools, &self.bin.join("scip-python")).write()
    }

    fn home_env(&self) -> (&'static str, std::ffi::OsString) {
        ("LEYLINE_HOME", self.home.clone().into_os_string())
    }

    fn node_env(&self) -> (&'static str, std::ffi::OsString) {
        ("LEYLINE_NODE", self.node.clone().into_os_string())
    }

    fn path_env(&self) -> (&'static str, std::ffi::OsString) {
        ("PATH", self.bin.clone().into_os_string())
    }

    /// What is in the user's folder, as paths from it with `/` between their names, down
    /// to the folders a copy is put in, sorted (a copy's own files are not listed).
    fn user_folder(&self) -> Vec<String> {
        fn walk(dir: &Path, from: &str, depth: usize, out: &mut Vec<String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let entry = entry.unwrap();
                let name = format!("{from}{}", entry.file_name().into_string().unwrap());
                if depth < 2 && entry.file_type().unwrap().is_dir() {
                    walk(&entry.path(), &format!("{name}/"), depth + 1, out);
                }
                out.push(name);
            }
        }
        let mut out = Vec::new();
        walk(&self.home, "", 0, &mut out);
        out.sort();
        out
    }
}

/// A JSON string as the program writes one: quoted, `\` and `"` escaped.
fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap()
}

/// A path as the program writes it in JSON.
fn quoted_path(path: &Path) -> String {
    quoted(&path.display().to_string())
}

/// The repository's git directory as `doctor` names it.
fn doctor_git_dir(r: &TestRepo) -> std::path::PathBuf {
    sorcerer_leyline_platform::paths::canonical(r.path())
        .unwrap()
        .join(".git")
}

/// The whole text `doctor` gives with the store and the dependency file of `m` in the
/// states `states`, with `python` the lines of the one language that has an indexer:
/// each language's lines end with its grammar's, there in the tests' folder.
fn doctor_text(r: &TestRepo, m: &Machine, states: [&str; 2], python: &str) -> String {
    let no_indexer = |language: &str| {
        format!(
            "{language}: no indexer\n{}",
            common::grammar_there_line(language)
        )
    };
    let mut out = format!(
        "repository: {}\n\
         store: {} ({})\n\
         dependency file: {} ({})\n",
        doctor_git_dir(r).display(),
        states[0],
        m.store().display(),
        states[1],
        m.deps_file().display(),
    );
    for language in ["haskell", "javascript", "json", "markdown"] {
        out.push_str(&no_indexer(language));
    }
    out.push_str(python);
    out.push_str(&common::grammar_there_line("python"));
    for language in ["rust", "toml", "tsx", "typescript"] {
        out.push_str(&no_indexer(language));
    }
    out
}

/// The JSON `grammar` of `language`, there in the tests' folder, indented as in the
/// document.
fn grammar_json(language: &str) -> String {
    format!(
        "{{\n        \"state\": \"there\",\n        \"path\": {},\n        \
         \"why\": null\n      }}",
        quoted_path(&common::tests_grammar(language))
    )
}

/// The JSON entry of a language with no indexer, indented as in the document.
fn no_indexer_json(language: &str) -> String {
    format!(
        "    {{\n      \"language\": \"{language}\",\n      \"indexer\": null,\n      \
         \"found\": null,\n      \"found_by\": null,\n      \"version\": null,\n      \
         \"pinned\": null,\n      \"reason\": \"no indexer\",\n      \"setup\": null,\n      \
         \"helpers\": null,\n      \"grammar\": {}\n    }}",
        grammar_json(language)
    )
}

/// What `doctor --json` says of the one language that has an indexer.
struct PythonJson<'a> {
    /// The program found, which way, and its version.
    found: Option<(&'a Path, &'a str, &'a str)>,
    reason: Option<&'a str>,
    /// `setup`'s copy: its folder, and whether it is installed.
    setup: Option<(&'a Path, bool)>,
    /// Where the helper was found.
    node: Option<&'a Path>,
}

impl PythonJson<'_> {
    /// The entry, indented as in the document.
    fn entry(&self) -> String {
        let or_null = |value: Option<String>| value.unwrap_or_else(|| "null".to_string());
        let (found, found_by, version) = match self.found {
            Some((program, by, version)) => (quoted_path(program), quoted(by), quoted(version)),
            None => ("null".to_string(), "null".to_string(), "null".to_string()),
        };
        let setup = or_null(self.setup.map(|(folder, installed)| {
            format!(
                "{{\n        \"folder\": {},\n        \"installed\": {installed}\n      }}",
                quoted_path(folder)
            )
        }));
        format!(
            "    {{\n      \"language\": \"python\",\n      \"indexer\": \"scip-python\",\n      \
             \"found\": {found},\n      \"found_by\": {found_by},\n      \
             \"version\": {version},\n      \"pinned\": \"0.6.8\",\n      \
             \"reason\": {},\n      \"setup\": {setup},\n      \"helpers\": [\n        \
             {{\n          \"program\": \"node\",\n          \"found\": {}\n        }}\n      \
             ],\n      \"grammar\": {}\n    }}",
            or_null(self.reason.map(quoted)),
            or_null(self.node.map(quoted_path)),
            grammar_json("python"),
        )
    }
}

/// The whole document `doctor --json` gives, as [`doctor_text`] for the text.
fn doctor_json(r: &TestRepo, m: &Machine, states: [&str; 2], python: &PythonJson) -> String {
    let mut languages: Vec<String> = ["haskell", "javascript", "json", "markdown"]
        .iter()
        .map(|l| no_indexer_json(l))
        .collect();
    languages.push(python.entry());
    languages.extend(
        ["rust", "toml", "tsx", "typescript"]
            .iter()
            .map(|l| no_indexer_json(l)),
    );
    format!(
        "{{\n  \"repository\": {},\n  \"store\": {{\n    \"path\": {},\n    \"state\": {}\n  \
         }},\n  \"dependency_file\": {{\n    \"path\": {},\n    \"state\": {}\n  }},\n  \
         \"languages\": [\n{}\n  ]\n}}\n",
        quoted_path(&doctor_git_dir(r)),
        quoted_path(&m.store()),
        quoted(states[0]),
        quoted_path(&m.deps_file()),
        quoted(states[1]),
        languages.join(",\n"),
    )
}

/// `doctor` and `doctor --json` on `h`'s repository with the store of `m`, as on a
/// machine where nothing is installed but what `env` names: each exits 0, says nothing
/// on stderr, gives the whole of `text` and `json` on stdout, and makes no file beside
/// the store or in the user's folder.
fn doctor_gives(
    h: &History,
    m: &Machine,
    env: &[(&str, std::ffi::OsString)],
    text: &str,
    json: &str,
) {
    let in_home = m.user_folder();
    let out = run_not_installed(&m.store(), &h.r, &["doctor"], 0, env);
    assert_eq!(out.stderr, "", "stderr of the text");
    assert_eq!(out.stdout, text);
    let out = run_not_installed(&m.store(), &h.r, &["doctor", "--json"], 0, env);
    assert_eq!(out.stderr, "", "stderr of the JSON");
    assert_eq!(out.stdout, json);
    assert_eq!(beside(&m.stores), Vec::<String>::new());
    assert_eq!(m.user_folder(), in_home);
}

/// With nothing installed, `doctor` says the indexer is not installed, where `setup`'s
/// copy would be, and that the helper was not found.
#[test]
fn doctor_with_nothing_installed_says_where_the_copy_would_be() {
    let h = with_the_stand_in(&[]);
    let m = Machine::new();
    let folder = m.folder();
    let text = doctor_text(
        &h.r,
        &m,
        ["absent", "absent"],
        &format!(
            "python: scip-python unavailable: scip-python is not installed\n\
             \x20 setup's copy: not installed, would be in {}\n\
             \x20 node: not found\n",
            folder.display()
        ),
    );
    let json = doctor_json(
        &h.r,
        &m,
        ["absent", "absent"],
        &PythonJson {
            found: None,
            reason: Some("unavailable: scip-python is not installed"),
            setup: Some((&folder, false)),
            node: None,
        },
    );
    doctor_gives(&h, &m, &[m.home_env()], &text, &json);
}

/// The indexer named by its variable is found by it, its version noted against the one
/// `setup` installs; the helper by its own variable. The indexer is asked its version,
/// and never run.
#[test]
fn doctor_with_the_indexer_by_its_variable_names_the_variable() {
    let h = with_the_stand_in(&[]);
    let m = Machine::new();
    let folder = m.folder();
    let fake = h.fake_program();
    let text = doctor_text(
        &h.r,
        &m,
        ["absent", "absent"],
        &format!(
            "python: scip-python found at {} (by LEYLINE_SCIP_PYTHON), version fake 1.0 \
             (setup installs 0.6.8)\n\
             \x20 setup's copy: not installed, would be in {}\n\
             \x20 node: found at {}\n",
            fake.display(),
            folder.display(),
            h.node().display()
        ),
    );
    let json = doctor_json(
        &h.r,
        &m,
        ["absent", "absent"],
        &PythonJson {
            found: Some((&fake, "variable", "fake 1.0")),
            reason: None,
            setup: Some((&folder, false)),
            node: Some(h.node()),
        },
    );
    let mut env = h.fake_env();
    env.push(m.home_env());
    doctor_gives(&h, &m, &env, &text, &json);
    assert_eq!(h.fake_runs(), 0);
}

/// `setup`'s copy is found before `PATH` is looked in, and said to be installed.
#[test]
fn doctor_with_setups_copy_finds_it_before_the_path() {
    let h = with_the_stand_in(&[]);
    let m = Machine::new();
    let folder = m.folder();
    let copy = m.install_copy("0.6.8", h.tools());
    m.on_path("0.6.8", h.tools());
    let text = doctor_text(
        &h.r,
        &m,
        ["absent", "absent"],
        &format!(
            "python: scip-python found at {} (installed by setup), version 0.6.8\n\
             \x20 setup's copy: installed in {}\n\
             \x20 node: found at {}\n",
            copy.display(),
            folder.display(),
            m.node.display()
        ),
    );
    let json = doctor_json(
        &h.r,
        &m,
        ["absent", "absent"],
        &PythonJson {
            found: Some((&copy, "setup", "0.6.8")),
            reason: None,
            setup: Some((&folder, true)),
            node: Some(&m.node),
        },
    );
    doctor_gives(
        &h,
        &m,
        &[m.home_env(), m.node_env(), m.path_env()],
        &text,
        &json,
    );
}

/// With no copy, the indexer on `PATH` is found there, and the pinned version has no
/// note.
#[test]
fn doctor_with_the_indexer_on_the_path_says_so() {
    let h = with_the_stand_in(&[]);
    let m = Machine::new();
    let folder = m.folder();
    let on_path = m.on_path("0.6.8", h.tools());
    let text = doctor_text(
        &h.r,
        &m,
        ["absent", "absent"],
        &format!(
            "python: scip-python found at {} (on PATH), version 0.6.8\n\
             \x20 setup's copy: not installed, would be in {}\n\
             \x20 node: found at {}\n",
            on_path.display(),
            folder.display(),
            m.node.display()
        ),
    );
    let json = doctor_json(
        &h.r,
        &m,
        ["absent", "absent"],
        &PythonJson {
            found: Some((&on_path, "path", "0.6.8")),
            reason: None,
            setup: Some((&folder, false)),
            node: Some(&m.node),
        },
    );
    doctor_gives(
        &h,
        &m,
        &[m.home_env(), m.node_env(), m.path_env()],
        &text,
        &json,
    );
}

/// The copy installed and no helper to run it: the indexer is unavailable for the
/// helper, and the copy is still said to be there.
#[test]
fn doctor_with_a_helper_missing_says_the_helper_and_the_copy() {
    let h = with_the_stand_in(&[]);
    let m = Machine::new();
    let folder = m.folder();
    m.install_copy("0.6.8", h.tools());
    let text = doctor_text(
        &h.r,
        &m,
        ["absent", "absent"],
        &format!(
            "python: scip-python unavailable: node was not found\n\
             \x20 setup's copy: installed in {}\n\
             \x20 node: not found\n",
            folder.display()
        ),
    );
    let json = doctor_json(
        &h.r,
        &m,
        ["absent", "absent"],
        &PythonJson {
            found: None,
            reason: Some("unavailable: node was not found"),
            setup: Some((&folder, true)),
            node: None,
        },
    );
    doctor_gives(&h, &m, &[m.home_env()], &text, &json);
}

/// A helper's variable that names nothing that can be run: the indexer is unavailable
/// for it, and the helper is not found.
#[test]
fn doctor_with_a_helper_variable_naming_nothing_says_to_mend_it() {
    let h = with_the_stand_in(&[]);
    let m = Machine::new();
    let folder = m.folder();
    m.install_copy("0.6.8", h.tools());
    let reason = "unavailable: LEYLINE_NODE names a file that cannot be run";
    let text = doctor_text(
        &h.r,
        &m,
        ["absent", "absent"],
        &format!(
            "python: scip-python {reason}\n\
             \x20 setup's copy: installed in {}\n\
             \x20 node: not found\n",
            folder.display()
        ),
    );
    let json = doctor_json(
        &h.r,
        &m,
        ["absent", "absent"],
        &PythonJson {
            found: None,
            reason: Some(reason),
            setup: Some((&folder, true)),
            node: None,
        },
    );
    let env = [
        m.home_env(),
        ("LEYLINE_NODE", std::ffi::OsString::from(common::NO_INDEXER)),
    ];
    doctor_gives(&h, &m, &env, &text, &json);
}

/// A copy whose program cannot be run is not installed, and not found. Where files have
/// no mode a copy cannot lose its right to run, and this test does not run.
#[test]
fn doctor_with_a_copy_that_cannot_be_run_says_it_is_not_installed() {
    let h = with_the_stand_in(&[]);
    let m = Machine::new();
    let folder = m.folder();
    let copy = m.install_copy("0.6.8", h.tools());
    if sorcerer_leyline_platform::testing::mode_of(&copy)
        .unwrap()
        .is_none()
    {
        sorcerer_leyline_platform::testing::cannot_here(
            "doctor_with_a_copy_that_cannot_be_run_says_it_is_not_installed",
            "files have no mode, so a copy cannot lose its right to run",
        );
        return;
    }
    sorcerer_leyline_platform::testing::set_mode(&copy, 0o644).unwrap();
    let text = doctor_text(
        &h.r,
        &m,
        ["absent", "absent"],
        &format!(
            "python: scip-python unavailable: scip-python is not installed\n\
             \x20 setup's copy: not installed, would be in {}\n\
             \x20 node: found at {}\n",
            folder.display(),
            m.node.display()
        ),
    );
    let json = doctor_json(
        &h.r,
        &m,
        ["absent", "absent"],
        &PythonJson {
            found: None,
            reason: Some("unavailable: scip-python is not installed"),
            setup: Some((&folder, false)),
            node: Some(&m.node),
        },
    );
    doctor_gives(&h, &m, &[m.home_env(), m.node_env()], &text, &json);
}

/// `doctor` on `h`'s repository with the store of `m` where no user's folder can be told:
/// neither the user's home nor any variable a cache folder is read from is set. The
/// helper is named by its variable, and `PATH` is the folder of stand-ins.
fn doctor_without_a_home(h: &History, m: &Machine, json: bool) -> Out {
    let mut cmd = crate::common::leyline_command();
    for (home, _) in sorcerer_leyline_platform::testing::user_home_vars(Path::new("")) {
        cmd.env_remove(home);
    }
    for name in sorcerer_leyline_platform::testing::user_cache_vars() {
        cmd.env_remove(name);
    }
    cmd.env_remove("LEYLINE_SCIP_PYTHON")
        .env_remove("LEYLINE_HOME")
        .env("LEYLINE_NODE", &m.node)
        .env("PATH", &m.bin)
        .arg("-C")
        .arg(h.r.path())
        .arg("--store")
        .arg(m.store())
        .arg("doctor");
    if json {
        cmd.arg("--json");
    }
    let out = cmd.assert().code(0).get_output().clone();
    Out {
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

/// No user's folder can be told: there is no copy to report, and the text says how to
/// name one.
#[test]
fn doctor_with_no_folder_to_look_in_says_to_set_leyline_home() {
    let h = with_the_stand_in(&[]);
    let m = Machine::new();
    let out = doctor_without_a_home(&h, &m, false);
    assert_eq!(out.stderr, "");
    assert_eq!(
        out.stdout,
        doctor_text(
            &h.r,
            &m,
            ["absent", "absent"],
            &format!(
                "python: scip-python unavailable: scip-python was not found\n\
                 \x20 setup's copy: no folder to look in; set LEYLINE_HOME\n\
                 \x20 node: found at {}\n",
                m.node.display()
            ),
        )
    );
    let out = doctor_without_a_home(&h, &m, true);
    assert_eq!(out.stderr, "");
    assert_eq!(
        out.stdout,
        doctor_json(
            &h.r,
            &m,
            ["absent", "absent"],
            &PythonJson {
                found: None,
                reason: Some("unavailable: scip-python was not found"),
                setup: None,
                node: Some(&m.node),
            },
        )
    );
    assert_eq!(beside(&m.stores), Vec::<String>::new());
    assert_eq!(m.user_folder(), Vec::<String>::new());
}

/// A store that is not a database and a dependency file that is a database of another
/// kind are each named so, and left as they were.
#[test]
fn doctor_names_a_foreign_database_and_leaves_it() {
    let h = with_the_stand_in(&[]);
    let m = Machine::new();
    let junk = "not a database, though long enough to have a header.....................\
                ...............................\n";
    std::fs::write(m.store(), junk).unwrap();
    drop(sorcerer_leyline_store::SqliteStore::open(&m.deps_file(), &[]).unwrap());
    let files = beside(&m.stores);
    let deps_bytes = std::fs::read(m.deps_file()).unwrap();
    let folder = m.folder();
    let fake = h.fake_program();
    let foreign = ["not a Leyline store", "not a Leyline store"];
    let mut env = h.fake_env();
    env.push(m.home_env());
    let out = run_not_installed(&m.store(), &h.r, &["doctor"], 0, &env);
    assert_eq!(out.stderr, "");
    assert_eq!(
        out.stdout,
        doctor_text(
            &h.r,
            &m,
            foreign,
            &format!(
                "python: scip-python found at {} (by LEYLINE_SCIP_PYTHON), version fake 1.0 \
                 (setup installs 0.6.8)\n\
                 \x20 setup's copy: not installed, would be in {}\n\
                 \x20 node: found at {}\n",
                fake.display(),
                folder.display(),
                h.node().display()
            ),
        )
    );
    let out = run_not_installed(&m.store(), &h.r, &["doctor", "--json"], 0, &env);
    assert_eq!(out.stderr, "");
    assert_eq!(
        out.stdout,
        doctor_json(
            &h.r,
            &m,
            foreign,
            &PythonJson {
                found: Some((&fake, "variable", "fake 1.0")),
                reason: None,
                setup: Some((&folder, false)),
                node: Some(h.node()),
            },
        )
    );
    assert_eq!(beside(&m.stores), files);
    assert_eq!(std::fs::read_to_string(m.store()).unwrap(), junk);
    assert_eq!(std::fs::read(m.deps_file()).unwrap(), deps_bytes);
    assert_eq!(h.fake_runs(), 0);
}

/// Outside a repository `doctor` fails with exit 1 before anything else, in text or
/// JSON: nothing on stdout, the folder named as given, no file made.
#[test]
fn doctor_outside_a_repository_fails_naming_the_folder() {
    let m = Machine::new();
    let outside = tempfile::tempdir().unwrap();
    for json in [false, true] {
        let mut cmd = crate::common::leyline_command();
        cmd.env("LEYLINE_SCIP_PYTHON", common::NO_INDEXER)
            .env("LEYLINE_HOME", &m.home)
            .env("PATH", &m.bin)
            .arg("-C")
            .arg(outside.path())
            .arg("--store")
            .arg(m.store())
            .arg("doctor");
        if json {
            cmd.arg("--json");
        }
        let out = cmd.assert().code(1).get_output().clone();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), "", "{json}");
        assert_eq!(
            String::from_utf8(out.stderr).unwrap(),
            format!(
                "leyline: not a git repository: {}\n",
                outside.path().display()
            ),
            "{json}"
        );
        assert_eq!(beside(&m.stores), Vec::<String>::new());
        assert_eq!(m.user_folder(), Vec::<String>::new());
    }
}

/// The four lines `setup` says when it installs the copy into the user's folder of `m`
/// with `installer`, in order.
fn setup_lines(m: &Machine, installer: &Path) -> Vec<String> {
    let folder = m.folder();
    vec![
        format!("installing scip-python 0.6.8 into {}", folder.display()),
        format!(
            "running npm ci --ignore-scripts --no-audit --no-fund ({}) in a new folder \
             beside it: npm fetches what its files list, from where its own configuration says",
            installer.display()
        ),
        "checking scip-python 0.6.8 on a one-file tree".to_string(),
        format!("scip-python 0.6.8: installed in {}", folder.display()),
    ]
}

/// What the user's folder holds once `setup` has put the copy in place: the copy, and
/// the lock beside it.
const INSTALLED: [&str; 4] = [
    "indexers",
    "indexers/python",
    "indexers/python/.scip-python-0.6.8.lock",
    "indexers/python/scip-python-0.6.8",
];

/// `setup` says each line, in order, then what it did; it says nothing on stderr, exits
/// 0, runs the installer once and leaves the copy and its lock in the user's folder.
#[test]
fn setup_says_each_line_then_what_it_did_and_leaves_the_copy() {
    let m = Machine::new();
    let installer = common::stand_in_installer(&m.bin, "0.6.8", &m.bin);
    let out = common::run_setup(&m.home, &installer, &m.stores, 0, &[], &[]);
    assert_eq!(out.stderr, "");
    let lines: Vec<&str> = out.stdout.split_inclusive('\n').collect();
    let expected: Vec<String> = setup_lines(&m, &installer)
        .into_iter()
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(lines, expected);
    assert_eq!(common::installs(&m.bin), 1);
    assert_eq!(m.user_folder(), INSTALLED);
    let program = common::program_at(&common::setup_copy(&m.home).1);
    assert!(program.is_some_and(|p| p.is_file()));
}

/// An installer that fails ends `setup` with exit 1 after the two lines said before it
/// ran: its last line is the reason, and the new folder is gone, the folder it was made
/// in left.
#[test]
fn setup_whose_installer_fails_says_why_after_its_two_lines() {
    let m = Machine::new();
    let failing = sorcerer_leyline_testkit::StandIn::new(&m.bin, "failing")
        .stderr("npm ERR! the registry cannot be reached\n")
        .exit(1)
        .write();
    let out = common::run_setup(&m.home, &failing, &m.stores, 1, &[], &[]);
    let lines: Vec<&str> = out.stdout.split_inclusive('\n').collect();
    let expected: Vec<String> = setup_lines(&m, &failing)[..2]
        .iter()
        .map(|line| format!("{line}\n"))
        .collect();
    assert_eq!(lines, expected);
    assert_eq!(
        out.stderr,
        "leyline: scip-python could not be installed: npm ERR! the registry cannot be \
         reached.\n"
    );
    assert_eq!(m.user_folder(), ["indexers", "indexers/python"]);
}

/// With no user's folder to be told, `setup` fails with exit 1 before any line, and
/// runs nothing.
#[test]
fn setup_with_no_home_fails_before_any_line() {
    let m = Machine::new();
    let installer = common::stand_in_installer(&m.bin, "0.6.8", &m.bin);
    let mut remove = vec!["LEYLINE_HOME"];
    remove.extend(sorcerer_leyline_platform::testing::user_cache_vars());
    remove.extend(
        sorcerer_leyline_platform::testing::user_home_vars(Path::new(""))
            .iter()
            .map(|(name, _)| *name),
    );
    let out = common::run_setup(&m.home, &installer, &m.stores, 1, &[], &remove);
    assert_eq!(out.stdout, "");
    assert_eq!(
        out.stderr,
        "leyline: cannot tell where to install, as HOME is unset or not absolute; set \
         LEYLINE_HOME to a folder.\n"
    );
    assert_eq!(common::installs(&m.bin), 0);
    assert_eq!(m.user_folder(), Vec::<String>::new());
}

/// `setup` whose stdout is a pipe whose reader is gone before the first line: the
/// installer still runs and the copy is put in place, as the lines are not what it waits
/// on; then `setup` ends as a write that failed so ends a command: quietly with exit 0
/// when the system calls it a broken pipe, else saying so with exit 1. The system's words
/// and kind are read by writing into such a pipe here.
#[test]
fn setup_whose_reader_is_gone_installs_and_ends_as_a_failed_write_ends() {
    use std::io::{Read, Write};
    use std::process::Stdio;

    let (reader, mut writer) = std::io::pipe().unwrap();
    drop(reader);
    let why = writer.write_all(b"x").unwrap_err();
    let m = Machine::new();
    let installer = common::stand_in_installer(&m.bin, "0.6.8", &m.bin);
    let path = tempfile::tempdir().unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut child = crate::common::leyline_program()
        .env_remove("LEYLINE_SCIP_PYTHON")
        .env("LEYLINE_HOME", &m.home)
        .env("PATH", path.path())
        .env("LEYLINE_NODE", &m.node)
        .env("LEYLINE_NPM", &installer)
        .current_dir(&m.stores)
        .arg("setup")
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    let status = child.wait().unwrap();
    if why.kind() == std::io::ErrorKind::BrokenPipe {
        assert_eq!((status.code(), stderr.as_str()), (Some(0), ""));
    } else {
        assert_eq!(
            (status.code(), stderr),
            (Some(1), format!("leyline: cannot write output: {why}\n"))
        );
    }
    assert_eq!(common::installs(&m.bin), 1);
    assert_eq!(m.user_folder(), INSTALLED);
}

/// `defs` whose stdout is a pipe whose reader is gone: what was indexed is said and the
/// store is made, as the answer is written only at the end; then `defs` ends as a write
/// that failed so ends a command: quietly with exit 0 when the system calls it a broken
/// pipe, else saying so with exit 1. The system's words and kind are read by writing into
/// such a pipe here.
#[test]
fn defs_whose_reader_is_gone_indexes_and_ends_as_a_failed_write_ends() {
    use std::io::{Read, Write};
    use std::process::Stdio;

    let (reader, mut writer) = std::io::pipe().unwrap();
    drop(reader);
    let why = writer.write_all(b"x").unwrap_err();
    let r = repo();
    let dir = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let path = tempfile::tempdir().unwrap();
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let mut child = crate::common::leyline_program()
        .env("LEYLINE_HOME", home.path())
        .env_remove("LEYLINE_SCIP_PYTHON")
        .env_remove("LEYLINE_NODE")
        .env("PATH", path.path())
        .arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(dir.path().join("s.db"))
        .arg("defs")
        .stdin(Stdio::null())
        .stdout(writer)
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    let status = child.wait().unwrap();
    if why.kind() == std::io::ErrorKind::BrokenPipe {
        assert_eq!((status.code(), stderr.as_str()), (Some(0), INDEXED));
    } else {
        assert_eq!(
            (status.code(), stderr),
            (
                Some(1),
                format!("{INDEXED}leyline: cannot write output: {why}\n")
            )
        );
    }
    assert_eq!(beside(dir.path()), ["s.db"]);
}
