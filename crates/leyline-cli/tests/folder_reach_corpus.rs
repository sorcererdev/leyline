//! What a folder's edits reach, judged against real history: httpx.
//!
//! For each commit of a window, the folder that holds the commit's content on top of its
//! parent (`diff HEAD WORKTREE`, which follows the uses of HEAD backwards and indexes
//! nothing of the folder) must list, or declare it cannot speak for, every definition
//! that `diff PARENT COMMIT` lists as changed through a dependency. A miss that only the
//! indexer's run-to-run noise on a name outside the repository explains is counted apart,
//! by the rule of `indexer_noise`.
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
/// A miss counted as indexer noise (see `indexer_noise`) is not an entry of this list.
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
    /// The misses counted as indexer noise, by address, with their evidence.
    noise: BTreeMap<String, Noise>,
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

/// Which end of a diff a definition is shown at.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum End {
    Parent,
    Commit,
}

/// What `show ADDRESS --at REV --json` says of a definition: `uses` and `uses_outside`
/// are `None` when the dependency half of the revision is not stored (JSON `null`, or a
/// key that is not there).
#[derive(Clone, Default)]
struct Shown {
    kind: Option<String>,
    uses: Option<BTreeSet<String>>,
    uses_outside: Option<BTreeSet<String>>,
}

/// The answer of `show address --at rev --json`, or nothing when the command failed or
/// its output is not JSON.
fn shown(c: &Clone, address: &str, rev: &str) -> Option<Shown> {
    let ran = c.run(&["show", address, "--at", rev, "--json"]);
    if ran.code != 0 {
        return None;
    }
    let v: Value = serde_json::from_slice(&ran.stdout).ok()?;
    let set = |key: &str| {
        v[key].as_array().map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_string))
                .collect::<BTreeSet<String>>()
        })
    };
    Some(Shown {
        kind: v["kind"].as_str().map(str::to_string),
        uses: set("uses"),
        uses_outside: set("uses_outside"),
    })
}

/// The evidence for a miss counted as indexer noise: the first member whose
/// `uses_outside` differ, and the symbols only at the parent and only at the commit.
#[derive(Debug, PartialEq, Eq)]
struct Noise {
    member: String,
    parent_only: Vec<String>,
    commit_only: Vec<String>,
}

/// Symbols joined by "; ", or "-" for none.
fn symbols(list: &[String]) -> String {
    if list.is_empty() {
        "-".to_string()
    } else {
        list.join("; ")
    }
}

/// Whether a miss is indexer noise: the commit lists the definition only because the
/// indexer resolved a name outside the repository differently in its two runs.
///
/// `commit_through` is the commit's `through_dependency`; `lookup(address, end)` answers
/// what `show` says of an address at one end, or nothing when `show` failed. All of the
/// following must hold.
///
/// - N1: the commit lists the miss in `unattributed`.
/// - The members: start with the miss; take a definition from the queue and look it up at
///   the commit. A module is no member and nothing is walked from it (the miss itself,
///   when a module, is no noise). Otherwise it is a member, and each address of its `uses`
///   that the commit lists (under a cause or in `unattributed`) joins the queue, once. A
///   used address the commit does not list is not followed. This mirrors the walk of
///   `through_dependency` in `leyline-deps`, which walks through the listed definitions
///   and never through a module.
/// - N2: every member is shown at both ends with `uses` and `uses_outside` present, and
///   its `uses` at the parent are the same addresses as at the commit. The address at the
///   parent is the `from` of the member's entry in `commit_through` when that is not
///   null, else its `address`.
/// - N3: for at least one member, `uses_outside` differ between the ends.
///
/// A lookup that answers nothing makes the miss no noise.
///
/// What the rule cannot tell apart: a file may get a name outside the repository through
/// another file's import line, and the commit may edit that line. The miss then has the
/// same shape (same `uses`, other `uses_outside`). That is the folder's stated limit, not
/// noise, and this rule counts it as noise. So each miss counted as noise is printed and
/// written with the symbols that differ, to be read.
fn indexer_noise(
    commit_through: &Value,
    miss: &str,
    mut lookup: impl FnMut(&str, End) -> Option<Shown>,
) -> Option<Noise> {
    let unattributed = commit_through["unattributed"].as_array()?;
    if !unattributed
        .iter()
        .any(|d| d["address"].as_str() == Some(miss))
    {
        return None;
    }
    let listed = listed_in(commit_through);
    // The address at the parent of each listed definition.
    let mut at_parent: BTreeMap<String, String> = BTreeMap::new();
    let causes = commit_through["causes"].as_array()?;
    let entries = causes
        .iter()
        .flat_map(|c| c["definitions"].as_array().into_iter().flatten())
        .chain(unattributed.iter());
    for d in entries {
        let address = d["address"].as_str()?;
        let from = d["from"].as_str().unwrap_or(address);
        at_parent.insert(address.to_string(), from.to_string());
    }

    let mut seen = BTreeSet::from([miss.to_string()]);
    let mut queue = std::collections::VecDeque::from([miss.to_string()]);
    let mut first_differing: Option<Noise> = None;
    while let Some(address) = queue.pop_front() {
        let at_commit = lookup(&address, End::Commit)?;
        if at_commit.kind.as_deref() == Some("module") {
            if address == miss {
                return None;
            }
            continue;
        }
        let (commit_uses, commit_outside) = (at_commit.uses?, at_commit.uses_outside?);
        let parent_address = at_parent.get(&address).unwrap_or(&address);
        let at_parent_end = lookup(parent_address, End::Parent)?;
        let (parent_uses, parent_outside) = (at_parent_end.uses?, at_parent_end.uses_outside?);
        if parent_uses != commit_uses {
            return None;
        }
        if first_differing.is_none() && parent_outside != commit_outside {
            first_differing = Some(Noise {
                member: address.clone(),
                parent_only: parent_outside
                    .difference(&commit_outside)
                    .cloned()
                    .collect(),
                commit_only: commit_outside
                    .difference(&parent_outside)
                    .cloned()
                    .collect(),
            });
        }
        for used in commit_uses {
            if listed.contains_key(&used) && seen.insert(used.clone()) {
                queue.push_back(used);
            }
        }
    }
    first_differing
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
        j.noise.len().to_string(),
        j.extras_under_cause.len().to_string(),
        j.extras_apart.len().to_string(),
        inputs.to_string(),
    ];
    fields.join("\t")
}

const COMMITS_HEADER: &str = "commit\tstatus\treason\tlisted\treached\tcannot_speak_for\t\
    covered_by_reached\tcovered_by_cannot_speak_for\tmisses\tnoise\textras_under_cause\textras_apart\t\
    inputs_changed";
const DEFINITIONS_HEADER: &str = "commit\tkind\taddress\tcauses\tevidence";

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
        let row = match j.noise.get(address) {
            Some(n) => format!(
                "miss_noise\t{address}\t{}\t{}",
                join(causes),
                cell(&format!(
                    "{}: {} -> {}",
                    n.member,
                    symbols(&n.parent_only),
                    symbols(&n.commit_only)
                ))
            ),
            None => format!("miss\t{address}\t{}\t", join(causes)),
        };
        rows.push((address.clone(), row));
    }
    for (address, causes) in &j.extras_under_cause {
        rows.push((
            address.clone(),
            format!("extra_under_cause\t{address}\t{}\t", join(causes)),
        ));
    }
    for address in &j.extras_apart {
        rows.push((address.clone(), format!("extra_apart\t{address}\t\t")));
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
    indexer_noise: usize,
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

        let (folder, at_commit, inputs) = match the_two_answers(&c, commit, parent, &mut differing)
        {
            Ok(answers) => answers,
            Err((status, reason, inputs)) => {
                left_out(status, &reason, inputs);
                continue;
            }
        };
        let (commit_through, folder_through) = (
            &at_commit["through_dependency"],
            &folder["through_dependency"],
        );
        let j = judge_with_indexer_noise(&c, commit, parent, commit_through, folder_through);
        commit_rows.push(commit_row(commit, Status::Compared, "", &j, inputs));
        definition_rows_all.extend(definition_rows(commit, &j));
        count_compared_commit(&mut totals, &mut unknown_misses, commit, &j);
    }

    std::fs::write(root.join("commits.tsv"), commit_rows.join("\n") + "\n").unwrap();
    std::fs::write(
        root.join("definitions.tsv"),
        definition_rows_all.join("\n") + "\n",
    )
    .unwrap();

    print_httpx_totals(&totals, &root);
    assert_httpx_totals(&totals, &differing, &unknown_misses);
}

// Steps 1 to 3 for one commit: the folder's answer, then the commit's own. Returns both
// answers and how many inputs changed, or the status, reason and inputs to leave the commit
// out with.
fn the_two_answers(
    c: &Clone,
    commit: &str,
    parent: &str,
    differing: &mut Vec<String>,
) -> Result<(Value, Value, usize), (Status, String, usize)> {
    // 1. The folder: the parent is HEAD, the commit's files are in the folder.
    become_the_commit(c, commit, parent);
    let args = ["diff", "HEAD", "WORKTREE", "--json"];
    let first = c.run(&args);
    if first.code != 0 {
        return Err((
            Status::CommandFailed,
            format!(
                "diff HEAD WORKTREE: {}",
                first.stderr.lines().next().unwrap_or("")
            ),
            0,
        ));
    }
    let second = c.run(&args);
    if second.code != 0 || first.stdout != second.stdout {
        differing.push(commit.to_string());
    }
    let folder: Value = serde_json::from_slice(&first.stdout).expect("--json gives JSON");
    let inputs = folder["inputs_changed"].as_array().map_or(0, Vec::len);

    // 2. A folder with a file held or broken is not compared.
    let not_read = |key: &str| folder[key].as_array().is_none_or(|a| !a.is_empty());
    if not_read("held") || not_read("broken") {
        return Err((Status::HeldOrBroken, "held or broken".to_string(), inputs));
    }

    // 3. The commit's own answer.
    c.check_out(commit);
    let ran = c.run(&["diff", parent, commit, "--json"]);
    if ran.code != 0 {
        let reason = format!("diff {parent} {commit}: {}", first_line(&ran.stderr));
        return Err((Status::CommandFailed, reason, inputs));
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
        return Err((Status::HalfNotHad, format!("{side} was not had"), inputs));
    }
    Ok((folder, at_commit, inputs))
}

// Steps 4 and 5, the judgement: what the commit lists and the folder does not reach, with
// the misses that are indexer noise recorded.
fn judge_with_indexer_noise(
    c: &Clone,
    commit: &str,
    parent: &str,
    commit_through: &Value,
    folder_through: &Value,
) -> Judgement {
    // 4. and 5. The judgement.
    let mut j = judge(commit_through, folder_through);
    let mut remembered: BTreeMap<(String, End), Option<Shown>> = BTreeMap::new();
    for (address, _) in &j.misses {
        if KNOWN_LIMIT.contains(&(commit, address.as_str())) {
            continue;
        }
        let lookup = |a: &str, end: End| {
            let key = (a.to_string(), end);
            remembered
                .entry(key)
                .or_insert_with(|| {
                    let rev = match end {
                        End::Parent => parent,
                        End::Commit => commit,
                    };
                    shown(c, a, rev)
                })
                .clone()
        };
        if let Some(n) = indexer_noise(commit_through, address, lookup) {
            eprintln!(
                "{commit}: {address}: counted as indexer noise: {}: at the parent {}, at the commit {}",
                n.member,
                symbols(&n.parent_only),
                symbols(&n.commit_only)
            );
            j.noise.insert(address.clone(), n);
        }
    }
    j
}

// Adds a compared commit's judgement to the totals, and its unexplained misses to the list.
fn count_compared_commit(
    totals: &mut Totals,
    unknown_misses: &mut Vec<(String, String)>,
    commit: &str,
    j: &Judgement,
) {
    totals.compared += 1;
    totals.listed += j.listed;
    totals.reached_of_listed += j.covered_by_reached;
    totals.only_cannot_speak_for += j.only_cannot_speak_for;
    for (address, _) in &j.misses {
        totals.misses += 1;
        if KNOWN_LIMIT.contains(&(commit, address.as_str())) {
            totals.known_limit += 1;
        } else if j.noise.contains_key(address) {
            totals.indexer_noise += 1;
        } else {
            unknown_misses.push((commit.to_string(), address.clone()));
        }
    }
    totals.extras_under_cause += j.extras_under_cause.len();
    totals.extras_apart += j.extras_apart.len();
}

// The two lines the run prints: the commits by what became of them, the definitions by
// whether the folder reached them.
fn print_httpx_totals(totals: &Totals, root: &Path) {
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
         (known limit {}, indexer noise {}); extras under a cause {}, extras apart {}; files in {}",
        totals.listed,
        totals.reached_of_listed,
        totals.only_cannot_speak_for,
        totals.misses,
        totals.known_limit,
        totals.indexer_noise,
        totals.extras_under_cause,
        totals.extras_apart,
        root.display()
    );
}

// The run's assertions: the two runs agree, enough commits were compared, some definition
// was listed, and every miss is explained.
fn assert_httpx_totals(totals: &Totals, differing: &[String], unknown_misses: &[(String, String)]) {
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
        "definitions the commit lists and the folder neither reaches nor declares, and that are \
neither the stated limit nor indexer noise: {unknown_misses:?}"
    );
}

#[cfg(test)]
mod noise_rule {
    use super::*;
    use serde_json::json;
    use std::cell::RefCell;
    use std::collections::HashMap;

    const MISS: &str = "src/a.py:miss";

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    fn shown_with(uses: &[&str], outside: &[&str]) -> Shown {
        Shown {
            kind: Some("function".to_string()),
            uses: Some(set(uses)),
            uses_outside: Some(set(outside)),
        }
    }

    fn module(uses: &[&str], outside: &[&str]) -> Shown {
        Shown {
            kind: Some("module".to_string()),
            ..shown_with(uses, outside)
        }
    }

    /// A planted `through_dependency`: the addresses in `unattributed`, and the entries
    /// (address, from) under one cause.
    fn through(unattributed: &[&str], under_cause: &[(&str, Option<&str>)]) -> Value {
        let defs: Vec<Value> = under_cause
            .iter()
            .map(|(a, f)| json!({"address": a, "from": f}))
            .collect();
        let un: Vec<Value> = unattributed
            .iter()
            .map(|a| json!({"address": a, "from": null}))
            .collect();
        json!({"causes": [{"cause": "src/c.py:cause", "definitions": defs}], "unattributed": un})
    }

    /// A planted `show`: what each (address, end) answers; the questions are kept.
    struct Planted {
        answers: HashMap<(String, End), Shown>,
        asked: RefCell<Vec<(String, End)>>,
    }

    impl Planted {
        fn new() -> Self {
            Planted {
                answers: HashMap::new(),
                asked: RefCell::new(Vec::new()),
            }
        }
        fn both(mut self, address: &str, parent: Shown, commit: Shown) -> Self {
            self.answers
                .insert((address.to_string(), End::Parent), parent);
            self.answers
                .insert((address.to_string(), End::Commit), commit);
            self
        }
        fn at(mut self, address: &str, end: End, s: Shown) -> Self {
            self.answers.insert((address.to_string(), end), s);
            self
        }
        fn noise(&self, through: &Value, miss: &str) -> Option<Noise> {
            indexer_noise(through, miss, |a, end| {
                self.asked.borrow_mut().push((a.to_string(), end));
                self.answers.get(&(a.to_string(), end)).cloned()
            })
        }
    }

    fn noise_of(member: &str, parent: &[&str], commit: &[&str]) -> Noise {
        Noise {
            member: member.to_string(),
            parent_only: parent.iter().map(|s| s.to_string()).collect(),
            commit_only: commit.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn a_miss_whose_outside_names_differ_is_noise() {
        let p = Planted::new().both(
            MISS,
            shown_with(
                &["src/b.py:b"],
                &["python-stdlib genericpath/exists().", "same"],
            ),
            shown_with(
                &["src/b.py:b"],
                &["python-stdlib genericpath/isdir().", "same"],
            ),
        );
        let t = through(&[MISS], &[]);
        assert_eq!(
            p.noise(&t, MISS),
            Some(noise_of(
                MISS,
                &["python-stdlib genericpath/exists()."],
                &["python-stdlib genericpath/isdir()."]
            ))
        );
    }

    #[test]
    fn a_miss_that_uses_a_listed_definition_whose_outside_names_differ_is_noise() {
        let listed = "src/b.py:listed";
        let p = Planted::new()
            .both(
                MISS,
                shown_with(&[listed], &["x"]),
                shown_with(&[listed], &["x"]),
            )
            .both(listed, shown_with(&[], &["old"]), shown_with(&[], &["new"]));
        let t = through(&[MISS], &[(listed, None)]);
        assert_eq!(
            p.noise(&t, MISS),
            Some(noise_of(listed, &["old"], &["new"]))
        );
    }

    #[test]
    fn a_miss_whose_uses_differ_is_no_noise() {
        let p = Planted::new().both(
            MISS,
            shown_with(&["src/b.py:b"], &["old"]),
            shown_with(&["src/b.py:c"], &["new"]),
        );
        assert_eq!(p.noise(&through(&[MISS], &[]), MISS), None);
    }

    #[test]
    fn a_miss_with_a_member_whose_uses_differ_is_no_noise() {
        let listed = "src/b.py:listed";
        let p = Planted::new()
            .both(
                MISS,
                shown_with(&[listed], &["old"]),
                shown_with(&[listed], &["new"]),
            )
            .both(
                listed,
                shown_with(&["src/d.py:d"], &[]),
                shown_with(&["src/e.py:e"], &[]),
            );
        let t = through(&[MISS], &[(listed, None)]);
        assert_eq!(p.noise(&t, MISS), None);
    }

    #[test]
    fn a_miss_with_no_outside_name_differing_is_no_noise() {
        let listed = "src/b.py:listed";
        let p = Planted::new()
            .both(
                MISS,
                shown_with(&[listed], &["x"]),
                shown_with(&[listed], &["x"]),
            )
            .both(listed, shown_with(&[], &["y"]), shown_with(&[], &["y"]));
        let t = through(&[MISS], &[(listed, None)]);
        assert_eq!(p.noise(&t, MISS), None);
    }

    #[test]
    fn a_miss_under_a_cause_is_no_noise() {
        let p = Planted::new().both(MISS, shown_with(&[], &["old"]), shown_with(&[], &["new"]));
        let t = through(&[], &[(MISS, None)]);
        assert_eq!(p.noise(&t, MISS), None);
    }

    #[test]
    fn a_miss_not_shown_at_an_end_is_no_noise() {
        let t = through(&[MISS], &[]);
        let p = Planted::new().at(MISS, End::Commit, shown_with(&[], &["new"]));
        assert_eq!(p.noise(&t, MISS), None);
        // A half that is not stored answers null.
        let p = Planted::new()
            .at(MISS, End::Commit, shown_with(&[], &["new"]))
            .at(
                MISS,
                End::Parent,
                Shown {
                    kind: Some("function".to_string()),
                    ..Shown::default()
                },
            );
        assert_eq!(p.noise(&t, MISS), None);
    }

    #[test]
    fn a_listed_module_is_no_member() {
        let m = "src/m.py";
        let t = through(&[MISS], &[(m, None)]);
        // The module's uses differ, the miss's own outside names differ: noise.
        let p = Planted::new()
            .both(MISS, shown_with(&[m], &["old"]), shown_with(&[m], &["new"]))
            .both(m, module(&["a"], &["o"]), module(&["b"], &["o"]));
        assert_eq!(p.noise(&t, MISS), Some(noise_of(MISS, &["old"], &["new"])));
        // The module's outside names differ, nothing of the miss does: no noise.
        let p = Planted::new()
            .both(MISS, shown_with(&[m], &["x"]), shown_with(&[m], &["x"]))
            .both(m, module(&[], &["old"]), module(&[], &["new"]));
        assert_eq!(p.noise(&t, MISS), None);
        // Nothing is walked from a module: it uses a listed definition whose outside
        // names differ, nothing of the miss does: no noise, and it is never asked for.
        let beyond = "src/b.py:beyond";
        let t = through(&[MISS], &[(m, None), (beyond, None)]);
        let p = Planted::new()
            .both(MISS, shown_with(&[m], &["x"]), shown_with(&[m], &["x"]))
            .both(m, module(&[beyond], &[]), module(&[beyond], &[]))
            .both(beyond, shown_with(&[], &["old"]), shown_with(&[], &["new"]));
        assert_eq!(p.noise(&t, MISS), None);
        assert!(p.asked.borrow().iter().all(|(a, _)| a != beyond));
    }

    #[test]
    fn a_definition_the_commit_does_not_list_is_not_followed() {
        let other = "src/z.py:unlisted";
        let p = Planted::new()
            .both(
                MISS,
                shown_with(&[other], &["x"]),
                shown_with(&[other], &["x"]),
            )
            .both(other, shown_with(&[], &["old"]), shown_with(&[], &["new"]));
        assert_eq!(p.noise(&through(&[MISS], &[]), MISS), None);
        assert!(p.asked.borrow().iter().all(|(a, _)| a != other));
    }

    #[test]
    fn definitions_that_use_each_other_end_the_walk() {
        let other = "src/b.py:other";
        let p = Planted::new()
            .both(
                MISS,
                shown_with(&[other], &["x"]),
                shown_with(&[other], &["x"]),
            )
            .both(
                other,
                shown_with(&[MISS], &["old"]),
                shown_with(&[MISS], &["new"]),
            );
        let t = through(&[MISS, other], &[]);
        assert_eq!(p.noise(&t, MISS), Some(noise_of(other, &["old"], &["new"])));
        assert_eq!(
            p.noise(&t, other),
            Some(noise_of(other, &["old"], &["new"]))
        );
    }

    #[test]
    fn the_address_at_the_parent_is_the_one_the_commit_gives() {
        let old = "src/old.py:miss";
        let p = Planted::new()
            .at(MISS, End::Commit, shown_with(&[], &["new"]))
            .at(old, End::Parent, shown_with(&[], &["old"]));
        let t = json!({
            "causes": [],
            "unattributed": [{"address": MISS, "from": old}],
        });
        assert_eq!(p.noise(&t, MISS), Some(noise_of(MISS, &["old"], &["new"])));
        let asked = p.asked.borrow();
        assert!(asked.contains(&(old.to_string(), End::Parent)));
        assert!(!asked.contains(&(MISS.to_string(), End::Parent)));
    }

    #[test]
    fn a_member_not_shown_at_an_end_is_no_noise() {
        let (one, two) = ("src/b.py:one", "src/b.py:two");
        let t = through(&[MISS], &[(one, None), (two, None)]);
        let miss = shown_with(&[one, two], &["x"]);
        let two_differs =
            |p: Planted| p.both(two, shown_with(&[], &["old"]), shown_with(&[], &["new"]));
        let base = || Planted::new().both(MISS, miss.clone(), miss.clone());
        // Sanity: with `one` shown at both ends, the same input is noise.
        let p = two_differs(base().both(one, shown_with(&[], &["y"]), shown_with(&[], &["y"])));
        assert_eq!(p.noise(&t, MISS), Some(noise_of(two, &["old"], &["new"])));
        // `one` is not answered at the parent.
        let p = two_differs(base().at(one, End::Commit, shown_with(&[], &["y"])));
        assert_eq!(p.noise(&t, MISS), None);
        // `one` is not answered at the commit.
        let p = two_differs(base().at(one, End::Parent, shown_with(&[], &["y"])));
        assert_eq!(p.noise(&t, MISS), None);
        // `one` is shown, but its `uses` is null at one end (the half is not stored).
        let unstored = Shown {
            kind: Some("function".to_string()),
            uses: None,
            uses_outside: Some(set(&["y"])),
        };
        let p = two_differs(base().both(one, shown_with(&[], &["y"]), unstored.clone()));
        assert_eq!(p.noise(&t, MISS), None);
        let p = two_differs(base().both(one, unstored, shown_with(&[], &["y"])));
        assert_eq!(p.noise(&t, MISS), None);
    }

    #[test]
    fn a_listed_member_other_than_the_miss_is_asked_at_the_parent_by_its_from() {
        let (member, old) = ("src/b.py:member", "src/old_b.py:member");
        let t = json!({
            "causes": [{"cause": "src/c.py:cause", "definitions": [{"address": member, "from": old}]}],
            "unattributed": [{"address": MISS, "from": null}],
        });
        let p = Planted::new()
            .both(
                MISS,
                shown_with(&[member], &["x"]),
                shown_with(&[member], &["x"]),
            )
            .at(member, End::Commit, shown_with(&[], &["new"]))
            .at(old, End::Parent, shown_with(&[], &["old"]));
        assert_eq!(
            p.noise(&t, MISS),
            Some(noise_of(member, &["old"], &["new"]))
        );
        assert!(
            !p.asked
                .borrow()
                .contains(&(member.to_string(), End::Parent))
        );
    }

    #[test]
    fn a_miss_that_is_a_module_is_no_noise() {
        let p = Planted::new().both(
            MISS,
            module(&["src/b.py:b"], &["old"]),
            module(&["src/b.py:b"], &["new"]),
        );
        assert_eq!(p.noise(&through(&[MISS], &[]), MISS), None);
    }

    #[test]
    fn a_definition_used_twice_is_asked_once() {
        let (left, right, base) = ("src/b.py:left", "src/b.py:right", "src/b.py:base");
        let t = through(&[MISS], &[(left, None), (right, None), (base, None)]);
        let p = Planted::new()
            .both(
                MISS,
                shown_with(&[left, right], &["x"]),
                shown_with(&[left, right], &["x"]),
            )
            .both(left, shown_with(&[base], &[]), shown_with(&[base], &[]))
            .both(right, shown_with(&[base], &[]), shown_with(&[base], &[]))
            .both(base, shown_with(&[], &["old"]), shown_with(&[], &["new"]));
        assert_eq!(p.noise(&t, MISS), Some(noise_of(base, &["old"], &["new"])));
        let asked = p.asked.borrow();
        let distinct: BTreeSet<_> = asked.iter().collect();
        assert_eq!(
            asked.len(),
            distinct.len(),
            "an (address, end) was asked twice"
        );
        assert_eq!(asked.len(), 8);
    }
}
