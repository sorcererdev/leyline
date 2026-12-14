//! The working folder against real histories: httpx and this repository's own history
//! (the corpus `montjoie`, its old name). Every test is ignored: they need the clones
//! made by `scripts/fetch-corpora.sh`.
//!
//! The corpora themselves are never written. Each test clones one into a folder of its
//! own under `target/` (a local clone, no network), checks commits out there, and keeps
//! its store beside the clone. No indexer runs: `users`, `uses` and `reach` are not asked.
//!
//! Run: `scripts/fetch-corpora.sh && cargo test --release -p sorcerer-leyline --test folder_corpus -- --ignored --nocapture`

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde_json::{Value, json};

use common::NO_INDEXER;
use common::corpora::{HTTPX_COMMIT, MONTJOIE_COMMIT, corpus, corpus_home, under_target};

const CORPORA: [(&str, &str); 2] = [("httpx", HTTPX_COMMIT), ("montjoie", MONTJOIE_COMMIT)];

/// How many commits before the pinned one are taken, and how many must be compared.
const WINDOW: usize = 50;
const AT_LEAST: usize = 40;
/// How many definitions the clean folder's `lineage` is asked of.
const LINEAGES: usize = 20;

/// Where a failing case is kept for the controller.
fn diffs_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.superpowers/sdd/2026-12-11-working-folder/task-5-diffs")
}

/// A clone of a corpus made for one test, and the store of its runs.
struct Clone {
    name: &'static str,
    repo: PathBuf,
    store: PathBuf,
}

/// Runs a command with the machine's git configuration out of reach, so that no global
/// excludes file, attribute or line-ending setting changes what the folder holds.
fn isolated(cmd: &mut Command) -> &mut Command {
    let home =
        std::env::temp_dir().join(format!("leyline-folder-corpus-home-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    cmd.env("HOME", &home)
        .env("XDG_CONFIG_HOME", home.join("xdg"))
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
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

/// A fresh clone of `name` under `target/folder-corpus/<test>-<name>/`: any folder of
/// an earlier run is removed first, through the standard library.
fn clone_of(test: &str, name: &'static str, pinned: &str) -> Clone {
    let source = corpus(name);
    let root = under_target(
        "the clone",
        &common::corpora::target_dir()
            .join("folder-corpus")
            .join(format!("{test}-{name}")),
    );
    if root.exists() {
        std::fs::remove_dir_all(&root).unwrap();
    }
    std::fs::create_dir_all(&root).unwrap();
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
        "git clone of {name} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        git(&repo, &["cat-file", "-t", pinned]),
        "commit",
        "{name}: the pinned commit is not in the clone"
    );
    Clone {
        name,
        repo,
        store: root.join("store.db"),
    }
}

/// How a run of the command ended.
struct Ran {
    code: i32,
    stdout: Vec<u8>,
    stderr: String,
}

impl Clone {
    fn run(&self, args: &[&str], threads: Option<u32>) -> Ran {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_leyline"));
        isolated(&mut cmd)
            .arg("-C")
            .arg(&self.repo)
            .arg("--store")
            .arg(&self.store)
            .args(args);
        if let Some(n) = threads {
            cmd.env("RAYON_NUM_THREADS", n.to_string());
        }
        let out = cmd.output().expect("run leyline");
        Ran {
            code: out.status.code().unwrap_or(-1),
            stdout: out.stdout,
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        }
    }

    /// The answer of a command that must succeed, as JSON.
    fn json(&self, args: &[&str]) -> Value {
        let ran = self.run(args, None);
        assert_eq!(
            ran.code, 0,
            "{}: leyline {args:?} failed: {}",
            self.name, ran.stderr
        );
        serde_json::from_slice(&ran.stdout).expect("--json gives JSON")
    }

    /// The commit checked out, with nothing left of an earlier one.
    fn check_out(&self, commit: &str) {
        git(
            &self.repo,
            &["checkout", "--quiet", "--force", "--detach", commit],
        );
    }

    /// Files whose bytes on disk are not the blob's: git's own filters changed them on
    /// checkout (`git ls-files --eol` shows the index's form and the folder's).
    fn converted_files(&self) -> Vec<String> {
        git(&self.repo, &["ls-files", "--eol"])
            .lines()
            .filter_map(|line| {
                let (info, path) = line.split_once('\t')?;
                let mut fields = info.split_whitespace();
                let index = fields.next()?.strip_prefix("i/")?;
                let work = fields.next()?.strip_prefix("w/")?;
                (index != work).then(|| path.to_string())
            })
            .collect()
    }
}

/// `value` with the folder's keys taken out and `WORKTREE` put back to `head`.
fn as_head(value: &Value, head: &str) -> Value {
    match value {
        Value::String(s) if s == "WORKTREE" => Value::String(head.to_string()),
        Value::Array(a) => Value::Array(a.iter().map(|v| as_head(v, head)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .filter(|(k, _)| !["base", "held", "broken"].contains(&k.as_str()))
                .map(|(k, v)| (k.clone(), as_head(v, head)))
                .collect(),
        ),
        v => v.clone(),
    }
}

/// Compares two answers; when they differ, keeps both in `task-5-diffs/` with the
/// case and panics. A difference is a fault to report, not a test to loosen.
fn same(case: &str, command: &str, left: &Value, right: &Value) {
    if left == right {
        return;
    }
    let dir = diffs_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let stem: String = case
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    let write = |side: &str, v: &Value| {
        std::fs::write(
            dir.join(format!("{stem}.{side}.json")),
            serde_json::to_vec_pretty(v).unwrap(),
        )
        .unwrap();
    };
    write("folder", left);
    write("other", right);
    std::fs::write(
        dir.join(format!("{stem}.command.txt")),
        format!("{case}\n{command}\n"),
    )
    .unwrap();
    panic!(
        "{case}: the answers differ ({command}); both kept in {}",
        dir.display()
    );
}

fn items(answer: &Value) -> &Vec<Value> {
    answer["answer"].as_array().expect("an answer with items")
}

fn definitions(answer: &Value) -> &Vec<Value> {
    answer["definitions"].as_array().expect("definitions")
}

fn is_clean_of_files_not_read(answer: &Value) -> bool {
    answer["held"] == json!([]) && answer["broken"] == json!([])
}

#[test]
#[ignore]
fn a_clean_folder_answers_as_head_on_the_corpora() {
    let started = Instant::now();
    for (name, pinned) in CORPORA {
        let c = clone_of("clean", name, pinned);
        c.check_out(pinned);
        assert_eq!(git(&c.repo, &["rev-parse", "HEAD"]), pinned);
        let converted = c.converted_files();
        assert!(
            converted.is_empty(),
            "{name}: git's filters changed {} file(s) on checkout, first {:?}: the folder's \
             bytes are not the commit's, by design, and the bar is not asked here",
            converted.len(),
            converted.first()
        );

        let at_folder = c.json(&["defs", "--at", "WORKTREE", "--json"]);
        let at_head = c.json(&["defs", "--at", "HEAD", "--json"]);
        assert_eq!(at_folder["base"], json!(pinned), "{name}");
        assert!(
            is_clean_of_files_not_read(&at_folder),
            "{name}: {}",
            at_folder["held"]
        );
        same(
            &format!("{name} clean defs"),
            "defs --at WORKTREE --json / defs --at HEAD --json",
            &as_head(&at_folder, pinned),
            &at_head,
        );
        let n = definitions(&at_head).len();
        assert!(n > 0, "{name}: no definitions");

        let changed = c.json(&["changed", "--json"]);
        assert!(
            items(&changed).is_empty(),
            "{name}: a clean folder changed: {changed}"
        );
        assert_eq!(changed["complete"], json!(true), "{name}");

        let mut addresses: Vec<&str> = definitions(&at_head)
            .iter()
            .map(|d| d["address"].as_str().unwrap())
            .collect();
        addresses.sort_unstable();
        addresses.dedup();
        for address in addresses.iter().take(LINEAGES) {
            let folder = c.json(&["lineage", address, "--at", "WORKTREE", "--json"]);
            let head = c.json(&["lineage", address, "--at", "HEAD", "--json"]);
            assert_eq!(folder["base"], json!(pinned), "{name} {address}");
            same(
                &format!("{name} clean lineage {address}"),
                &format!("lineage {address} --at WORKTREE --json / --at HEAD"),
                &as_head(&folder, pinned),
                &head,
            );
        }
        eprintln!(
            "{name}: clean folder at {pinned}: {n} definitions equal to HEAD's, no item in \
             changed, lineage equal for {} definitions",
            addresses.len().min(LINEAGES)
        );
    }
    eprintln!("clean folder: {:.1}s", started.elapsed().as_secs_f64());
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

/// The events of `lineage` with the `commit` and `time` of the last step's events (those
/// of `last_commit`) taken out, and the id of the lineage too when that step created it.
fn events_of(answer: &Value, last_commit: &str) -> Value {
    let mut events = answer["events"].as_array().expect("events").clone();
    let mut created_here = false;
    for event in events
        .iter_mut()
        .filter(|e| e["commit"] == json!(last_commit))
    {
        created_here |= event["kind"] == "created";
        let event = event.as_object_mut().unwrap();
        event.insert("commit".into(), Value::Null);
        event.insert("time".into(), Value::Null);
    }
    json!({
        "address": answer["address"],
        "lineage": if created_here { Value::Null } else { answer["lineage"].clone() },
        "events": events,
    })
}

#[test]
#[ignore]
fn the_folder_answers_as_the_commit_it_becomes_on_the_corpora() {
    let started = Instant::now();
    for (name, pinned) in CORPORA {
        let c = clone_of("becomes", name, pinned);
        let (commits, merges) = window(&c, pinned);
        let mut compared = 0;
        let mut with_files_not_read: Vec<String> = Vec::new();
        let mut converted: Vec<(String, usize)> = Vec::new();
        let mut lineages = 0;
        for (commit, parent) in &commits {
            become_the_commit(&c, commit, parent);
            let files = c.converted_files();
            if !files.is_empty() {
                converted.push((commit.clone(), files.len()));
                continue;
            }

            let case = |what: &str| format!("{name} {commit} {what}");
            let at_folder = c.json(&["changed", "HEAD", "WORKTREE", "--json"]);
            if !is_clean_of_files_not_read(&at_folder) {
                with_files_not_read.push(commit.clone());
                continue;
            }
            let at_commit = c.json(&["changed", parent, commit, "--json"]);
            same(
                &case("changed"),
                &format!("changed HEAD WORKTREE --json / changed {parent} {commit} --json (items)"),
                &json!(items(&at_folder)),
                &json!(items(&at_commit)),
            );

            let defs_folder = c.json(&["defs", "--at", "WORKTREE", "--json"]);
            let defs_commit = c.json(&["defs", "--at", commit, "--json"]);
            same(
                &case("defs"),
                &format!("defs --at WORKTREE --json / defs --at {commit} --json (definitions)"),
                &json!(definitions(&defs_folder)),
                &json!(definitions(&defs_commit)),
            );

            for item in items(&at_commit) {
                if item["change"] == "removed" {
                    continue;
                }
                let address = item["address"].as_str().unwrap();
                let folder = c.json(&["lineage", address, "--at", "WORKTREE", "--json"]);
                let stored = c.json(&["lineage", address, "--at", commit, "--json"]);
                same(
                    &case(&format!("lineage {address}")),
                    &format!(
                        "lineage {address} --at WORKTREE --json / --at {commit} --json (events)"
                    ),
                    &events_of(&folder, "WORKTREE"),
                    &events_of(&stored, commit),
                );
                lineages += 1;
            }
            compared += 1;
        }
        eprintln!(
            "{name}: {} commits taken before {pinned}; compared {compared}; merges left out {merges}; \
             with a file held or broken {} {with_files_not_read:?}; changed by git's filters on \
             checkout {} {converted:?}; lineages compared {lineages}",
            commits.len() + merges,
            with_files_not_read.len(),
            converted.len(),
        );
        assert!(
            compared >= AT_LEAST,
            "{name}: only {compared} commits compared, at least {AT_LEAST} are needed"
        );
    }
    eprintln!(
        "folder as its commit: {:.1}s",
        started.elapsed().as_secs_f64()
    );
}

#[test]
#[ignore]
fn the_folder_is_deterministic_on_the_corpora() {
    for (name, pinned) in CORPORA {
        let c = clone_of("determinism", name, pinned);
        let (commits, _) = window(&c, pinned);
        let (commit, parent) = commits.last().expect("a commit to stand on");
        become_the_commit(&c, commit, parent);
        for args in [
            ["changed", "--json"].as_slice(),
            ["defs", "--at", "WORKTREE", "--json"].as_slice(),
        ] {
            let first = c.run(args, None);
            assert_eq!(first.code, 0, "{name} {args:?}: {}", first.stderr);
            assert!(!first.stdout.is_empty());
            for (label, threads) in [
                ("again", None),
                ("one thread", Some(1)),
                ("eight threads", Some(8)),
            ] {
                let other = c.run(args, threads);
                assert_eq!(other.code, 0, "{name} {args:?}: {}", other.stderr);
                assert!(
                    first.stdout == other.stdout,
                    "{name} {commit}: {args:?} differs {label}"
                );
            }
        }
        eprintln!("{name}: {commit}: changed and defs equal twice, with one thread and with eight");
    }
}
