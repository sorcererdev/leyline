//! What a folder's edits reach, judged against real history: httpx.
//!
//! For each commit of a window, the folder that holds the commit's content on top of its
//! parent (`diff HEAD WORKTREE`, which follows the uses of HEAD backwards and indexes
//! nothing of the folder) must list, or declare it cannot speak for, every definition
//! that `diff PARENT COMMIT` lists as changed through a dependency.
//!
//! The test is ignored: it needs the clone made by `scripts/fetch-corpora.sh` and the
//! program `LEYLINE_SCIP_PYTHON` names (about 50 indexer runs). Without them it says why
//! and returns; with `LEYLINE_REQUIRE_TOOLS` set it fails instead. The corpus clone is
//! never written: the test clones it under `target/folder-reach-corpus/`, keeps its store
//! beside that clone, and writes `commits.tsv` and `definitions.tsv` there.
//!
//! Run: `scripts/fetch-corpora.sh && LEYLINE_SCIP_PYTHON=<scip-python> cargo test --release
//! -p sorcerer-leyline --test folder_reach_corpus -- --ignored --nocapture`
//! (see `scripts/folder-reach-sample.md`).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use common::corpora::{HTTPX_COMMIT, corpus_home, target_dir, under_target};

/// How many commits before the pinned one are taken, and how many must be compared.
const WINDOW: usize = 50;
const AT_LEAST: usize = 40;

/// The misses known to come from the folder's stated limit, as (commit, address). An
/// entry is added only after the case was read and the limit explains it: a name that a
/// file gets through another file's import line is not followed, so when that import
/// line is edited, what uses the name in other files is in neither of the folder's lists.
const KNOWN_LIMIT: &[(&str, &str)] = &[];

/// Why a commit is not compared, or that it is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Compared,
    HeldOrBroken,
    CommandFailed,
    HalfNotHad,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Status::Compared => "compared",
            Status::HeldOrBroken => "held_or_broken",
            Status::CommandFailed => "command_failed",
            Status::HalfNotHad => "half_not_had",
        }
    }
}

/// A clone of httpx made for the test, and the store of its runs.
struct Clone {
    repo: PathBuf,
    store: PathBuf,
}

/// Runs a command with the machine's git configuration out of reach, so that no global
/// excludes file, attribute or line-ending setting changes what the folder holds. The
/// indexer named by `LEYLINE_SCIP_PYTHON` is passed through.
fn isolated(cmd: &mut Command) -> &mut Command {
    let home =
        std::env::temp_dir().join(format!("leyline-folder-reach-home-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    cmd.env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("LEYLINE_HOME", corpus_home())
}

fn git(repo: &Path, args: &[&str]) -> String {
    let out = isolated(Command::new("git").arg("-C").arg(repo).args(args))
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .trim_end()
        .to_string()
}

/// The folder the test works in, `target/folder-reach-corpus/`, made anew.
fn work_dir() -> PathBuf {
    let root = under_target("the work folder", &target_dir().join("folder-reach-corpus"));
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    std::fs::create_dir_all(&root).unwrap();
    root
}

/// A fresh clone of httpx in `root`, with the store beside it.
fn clone_httpx(root: &Path) -> Clone {
    let source = corpus_clone();
    let repo = root.join("repo");
    let out = isolated(
        Command::new("git")
            .args(["clone", "--quiet", "--no-hardlinks", "--no-checkout"])
            .arg(&source)
            .arg(&repo),
    )
    .output()
    .expect("run git clone");
    assert!(
        out.status.success(),
        "git clone of httpx failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        git(&repo, &["cat-file", "-t", HTTPX_COMMIT]),
        "commit",
        "httpx: the pinned commit is not in the clone"
    );
    Clone {
        repo,
        store: root.join("store.db"),
    }
}

fn corpus_clone() -> PathBuf {
    target_dir().join("corpora").join("httpx")
}

/// How a run of the command ended.
struct Ran {
    code: i32,
    stdout: Vec<u8>,
    stderr: String,
}

impl Clone {
    fn run(&self, args: &[&str]) -> Ran {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_leyline"));
        isolated(&mut cmd)
            .arg("-C")
            .arg(&self.repo)
            .arg("--store")
            .arg(&self.store)
            .args(args);
        let out = cmd.output().expect("run leyline");
        Ran {
            code: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// The commit checked out, with nothing left of an earlier one.
    fn check_out(&self, commit: &str) {
        git(
            &self.repo,
            &["checkout", "--quiet", "--force", "--detach", commit],
        );
    }
}

/// The commits to compare: the `WINDOW` before the pinned one on its first-parent line,
/// newest first, as (commit, parent) with merges left out; and how many were left out.
fn window(c: &Clone, pinned: &str) -> (Vec<(String, String)>, usize) {
    let listed = git(
        &c.repo,
        &[
            "rev-list",
            "--first-parent",
            "--parents",
            "--skip=1",
            "-n",
            &WINDOW.to_string(),
            pinned,
        ],
    );
    let mut commits = Vec::new();
    let mut merges = 0;
    for line in listed.lines() {
        let ids: Vec<&str> = line.split_whitespace().collect();
        match ids.as_slice() {
            [commit, parent] => commits.push((commit.to_string(), parent.to_string())),
            [_, _, _, ..] => merges += 1,
            // A root commit has no parent to stand on.
            _ => {}
        }
    }
    (commits, merges)
}

/// The commit checked out and its parent made HEAD, the commit's files left in the
/// folder (`git reset --soft`).
fn become_the_commit(c: &Clone, commit: &str, parent: &str) {
    c.check_out(commit);
    git(&c.repo, &["reset", "--quiet", "--soft", parent]);
}

/// Whether the test goes on: the clone and the indexer must be there. Else it says why
/// and returns false, or fails when `LEYLINE_REQUIRE_TOOLS` is set.
fn tools_are_there(test: &str) -> bool {
    let mut missing = Vec::new();
    if !corpus_clone().join(".git").exists() {
        missing.push(format!(
            "the httpx clone {} (run scripts/fetch-corpora.sh)",
            corpus_clone().display()
        ));
    }
    if std::env::var_os("LEYLINE_SCIP_PYTHON").is_none() {
        missing.push("LEYLINE_SCIP_PYTHON naming the indexer".to_string());
    }
    if missing.is_empty() {
        return true;
    }
    let what = missing.join(" and ");
    assert!(
        std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
        "{test} needs {what} and LEYLINE_REQUIRE_TOOLS is set"
    );
    eprintln!("{test}: skipped: it needs {what}");
    false
}

/// Every address listed under a cause or in `unattributed` of a `through_dependency`,
/// with the causes it is under (none for `unattributed`).
fn listed_in(through: &Value) -> BTreeMap<String, BTreeSet<String>> {
    let mut listed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for cause in through["causes"].as_array().expect("causes") {
        let name = cause["cause"].as_str().expect("a cause").to_string();
        for d in cause["definitions"].as_array().expect("definitions") {
            listed
                .entry(d["address"].as_str().expect("an address").to_string())
                .or_default()
                .insert(name.clone());
        }
    }
    for d in through["unattributed"].as_array().expect("unattributed") {
        listed
            .entry(d["address"].as_str().expect("an address").to_string())
            .or_default();
    }
    listed
}

fn strings(value: &Value) -> BTreeSet<String> {
    value
        .as_array()
        .expect("a list")
        .iter()
        .map(|v| v.as_str().expect("a string").to_string())
        .collect()
}

/// What the folder says about one commit, set against the commit's own answer.
#[derive(Default)]
struct Judgement {
    listed: usize,
    reached: usize,
    cannot_speak_for: usize,
    covered_by_reached: usize,
    covered_by_cannot_speak_for: usize,
    /// Listed, in `cannot_speak_for` and not reached.
    only_cannot_speak_for: usize,
    /// (address, causes at the commit)
    misses: Vec<(String, BTreeSet<String>)>,
    /// (address, causes at the folder)
    extras_under_cause: Vec<(String, BTreeSet<String>)>,
    extras_apart: Vec<String>,
}

/// A miss is in `listed` and in neither `reached` nor `cannot_speak_for`; an extra is in
/// `reached` and not in `listed`. `commit_through` and `folder_through` are the two
/// `through_dependency` objects.
fn judge(commit_through: &Value, folder_through: &Value) -> Judgement {
    let listed = listed_in(commit_through);
    let reached = listed_in(folder_through);
    let cannot = strings(&folder_through["cannot_speak_for"]);
    let mut j = Judgement {
        listed: listed.len(),
        reached: reached.len(),
        cannot_speak_for: cannot.len(),
        ..Judgement::default()
    };
    for (address, causes) in &listed {
        let by_reached = reached.contains_key(address);
        let by_cannot = cannot.contains(address);
        j.covered_by_reached += usize::from(by_reached);
        j.covered_by_cannot_speak_for += usize::from(by_cannot);
        j.only_cannot_speak_for += usize::from(by_cannot && !by_reached);
        if !by_reached && !by_cannot {
            j.misses.push((address.clone(), causes.clone()));
        }
    }
    for (address, causes) in &reached {
        if !listed.contains_key(address) {
            if causes.is_empty() {
                j.extras_apart.push(address.clone());
            } else {
                j.extras_under_cause.push((address.clone(), causes.clone()));
            }
        }
    }
    j
}

/// A value for a tab-separated file: no tab or line break in it.
fn cell(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

fn first_line(text: &str) -> String {
    text.lines().next().unwrap_or("").to_string()
}

/// One row of `commits.tsv`.
fn commit_row(commit: &str, status: Status, reason: &str, j: &Judgement, inputs: usize) -> String {
    let fields = [
        commit.to_string(),
        status.name().to_string(),
        cell(reason),
        j.listed.to_string(),
        j.reached.to_string(),
        j.cannot_speak_for.to_string(),
        j.covered_by_reached.to_string(),
        j.covered_by_cannot_speak_for.to_string(),
        j.misses.len().to_string(),
        j.extras_under_cause.len().to_string(),
        j.extras_apart.len().to_string(),
        inputs.to_string(),
    ];
    fields.join("\t")
}

const COMMITS_HEADER: &str = "commit\tstatus\treason\tlisted\treached\tcannot_speak_for\t\
    covered_by_reached\tcovered_by_cannot_speak_for\tmisses\textras_under_cause\textras_apart\t\
    inputs_changed";
const DEFINITIONS_HEADER: &str = "commit\tkind\taddress\tcauses";

/// The rows of `definitions.tsv` for one commit, sorted by address.
fn definition_rows(commit: &str, j: &Judgement) -> Vec<String> {
    let mut rows: Vec<(String, String)> = Vec::new();
    let join = |causes: &BTreeSet<String>| {
        causes
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(";")
    };
    for (address, causes) in &j.misses {
        rows.push((
            address.clone(),
            format!("miss\t{address}\t{}", join(causes)),
        ));
    }
    for (address, causes) in &j.extras_under_cause {
        rows.push((
            address.clone(),
            format!("extra_under_cause\t{address}\t{}", join(causes)),
        ));
    }
    for address in &j.extras_apart {
        rows.push((address.clone(), format!("extra_apart\t{address}\t")));
    }
    rows.sort();
    rows.into_iter()
        .map(|(_, row)| format!("{commit}\t{row}"))
        .collect()
}

#[derive(Default)]
struct Totals {
    in_window: usize,
    merges: usize,
    compared: usize,
    held_or_broken: usize,
    command_failed: usize,
    half_not_had: usize,
    listed: usize,
    reached_of_listed: usize,
    only_cannot_speak_for: usize,
    misses: usize,
    known_limit: usize,
    extras_under_cause: usize,
    extras_apart: usize,
}

#[test]
#[ignore]
fn the_folder_lists_what_the_commit_lists_on_httpx() {
    let test = "the_folder_lists_what_the_commit_lists_on_httpx";
    if !tools_are_there(test) {
        return;
    }
    let root = work_dir();
    let c = clone_httpx(&root);
    let (commits, merges) = window(&c, HTTPX_COMMIT);
    let mut totals = Totals {
        in_window: commits.len() + merges,
        merges,
        ..Totals::default()
    };
    let mut commit_rows = vec![COMMITS_HEADER.to_string()];
    let mut definition_rows_all = vec![DEFINITIONS_HEADER.to_string()];
    let mut unknown_misses: Vec<(String, String)> = Vec::new();
    let mut differing: Vec<String> = Vec::new();

    for (commit, parent) in &commits {
        eprintln!("{commit}: comparing");
        let none = Judgement::default();
        let mut left_out = |status: Status, reason: &str, inputs: usize| {
            commit_rows.push(commit_row(commit, status, reason, &none, inputs));
            match status {
                Status::HeldOrBroken => totals.held_or_broken += 1,
                Status::CommandFailed => {
                    // As it happens, not only in `commits.tsv`.
                    eprintln!("{commit}: a command failed: {reason}");
                    totals.command_failed += 1;
                }
                _ => totals.half_not_had += 1,
            }
        };

        // 1. The folder: the parent is HEAD, the commit's files are in the folder.
        become_the_commit(&c, commit, parent);
        let args = ["diff", "HEAD", "WORKTREE", "--json"];
        let first = c.run(&args);
        if first.code != 0 {
            left_out(
                Status::CommandFailed,
                &format!(
                    "diff HEAD WORKTREE: {}",
                    first.stderr.lines().next().unwrap_or("")
                ),
                0,
            );
            continue;
        }
        let second = c.run(&args);
        if second.code != 0 || first.stdout != second.stdout {
            differing.push(commit.clone());
        }
        let folder: Value = serde_json::from_slice(&first.stdout).expect("--json gives JSON");
        let inputs = folder["inputs_changed"].as_array().map_or(0, Vec::len);

        // 2. A folder with a file held or broken is not compared.
        let not_read = |key: &str| folder[key].as_array().is_none_or(|a| !a.is_empty());
        if not_read("held") || not_read("broken") {
            left_out(Status::HeldOrBroken, "held or broken", inputs);
            continue;
        }

        // 3. The commit's own answer.
        c.check_out(commit);
        let ran = c.run(&["diff", parent, commit, "--json"]);
        if ran.code != 0 {
            let reason = format!("diff {parent} {commit}: {}", first_line(&ran.stderr));
            left_out(Status::CommandFailed, &reason, inputs);
            continue;
        }
        let at_commit: Value = serde_json::from_slice(&ran.stdout).expect("--json gives JSON");
        let (commit_through, folder_through) = (
            &at_commit["through_dependency"],
            &folder["through_dependency"],
        );
        if commit_through.is_null() || folder_through.is_null() {
            let side = match (commit_through.is_null(), folder_through.is_null()) {
                (true, true) => "neither the commit's half nor the folder's",
                (true, false) => "the commit's half",
                _ => "the folder's half",
            };
            left_out(Status::HalfNotHad, &format!("{side} was not had"), inputs);
            continue;
        }

        // 4. and 5. The judgement.
        let j = judge(commit_through, folder_through);
        commit_rows.push(commit_row(commit, Status::Compared, "", &j, inputs));
        definition_rows_all.extend(definition_rows(commit, &j));
        totals.compared += 1;
        totals.listed += j.listed;
        totals.reached_of_listed += j.covered_by_reached;
        totals.only_cannot_speak_for += j.only_cannot_speak_for;
        for (address, _) in &j.misses {
            totals.misses += 1;
            if KNOWN_LIMIT.contains(&(commit.as_str(), address.as_str())) {
                totals.known_limit += 1;
            } else {
                unknown_misses.push((commit.clone(), address.clone()));
            }
        }
        totals.extras_under_cause += j.extras_under_cause.len();
        totals.extras_apart += j.extras_apart.len();
    }

    std::fs::write(root.join("commits.tsv"), commit_rows.join("\n") + "\n").unwrap();
    std::fs::write(
        root.join("definitions.tsv"),
        definition_rows_all.join("\n") + "\n",
    )
    .unwrap();

    eprintln!(
        "httpx before {HTTPX_COMMIT}: {} commits in the window ({} merges left out); compared {}; \
         left out: held or broken {}, a command failed {}, a half not had {}",
        totals.in_window,
        totals.merges,
        totals.compared,
        totals.held_or_broken,
        totals.command_failed,
        totals.half_not_had
    );
    eprintln!(
        "definitions listed by the commits {}: reached {}, only in cannot_speak_for {}, misses {} \
         (known limit {}); extras under a cause {}, extras apart {}; files in {}",
        totals.listed,
        totals.reached_of_listed,
        totals.only_cannot_speak_for,
        totals.misses,
        totals.known_limit,
        totals.extras_under_cause,
        totals.extras_apart,
        root.display()
    );

    assert!(
        differing.is_empty(),
        "two runs of diff HEAD WORKTREE differ for {differing:?}"
    );
    assert!(
        totals.compared >= AT_LEAST,
        "only {} commits compared, at least {AT_LEAST} are needed",
        totals.compared
    );
    assert!(
        totals.listed > 0,
        "the commits compared list no definition changed through a dependency"
    );
    assert!(
        unknown_misses.is_empty(),
        "definitions the commit lists and the folder neither reaches nor declares: {unknown_misses:?}"
    );
}
