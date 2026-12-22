//! `leyline rename` on two real projects, with the real indexer (structural rename
//! design, "How it is judged", bars 1 to 5): httpx renamed and its own tests run after
//! each rename, Django renamed in dry runs, and one rename made twice. The sample is
//! picked by the rule of `scripts/rename-sample.md`.
//!
//! The three tests that run the indexer are ignored. They need the clones under
//! `target/corpora/` (httpx from `scripts/fetch-corpora.sh`; Django, a shallow clone at a
//! release tag, made by hand) and the program `LEYLINE_SCIP_PYTHON` names, with `node` on
//! `PATH`; the httpx test also needs `LEYLINE_HTTPX_PYTHON`, the Python of a virtual
//! environment that holds httpx's test dependencies and not httpx itself. Without them a
//! test says why and returns; with `LEYLINE_REQUIRE_TOOLS` set it fails instead.
//! `LEYLINE_HTTPX_PYTEST_ARGS`, when set, is split at whitespace and added to the pytest
//! command, and the check that port 8000 is free is not made.
//!
//! The corpus clones are never written. httpx is cloned locally into a folder of the
//! test's own under `target/rename-corpus/`, made anew at each run; Django is read in
//! place. Each test writes its lines and totals to `renames.tsv` in its folder.
//!
//! Bar 1 is judged at the end of the httpx test: it fails for a rename written with the
//! three lists empty that failed httpx's tests, for a rename that differs from its dry
//! run, and for a dry run in which the command failed. A rename written with a list not
//! empty that failed the tests does not fail it; the test reports it after the totals.
//!
//! Run: `LEYLINE_SCIP_PYTHON=... LEYLINE_HTTPX_PYTHON=... cargo test --release -p
//! sorcerer-leyline --test rename_corpus -- --ignored --nocapture --test-threads 1`

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::Value;
use sorcerer_leyline_deps::{DepsConfig, config_of, without_ordinals};
use sorcerer_leyline_history::IgnoreSet;
use sorcerer_leyline_platform::testing;

use common::corpora::{HTTPX_COMMIT, corpus, corpus_home, target_dir, under_target};
use common::empty_git_config;

/// How many of each group are renamed, as (the rest, methods).
const HTTPX_PICKS: (usize, usize) = (40, 20);
const DJANGO_PICKS: (usize, usize) = (14, 6);
/// How many of httpx's rest are renamed twice.
const TWICE: usize = 5;
/// What the new name adds to the old.
const SUFFIX: &str = "_renamed";
/// The kinds `defs` gives a function, a class and a constant.
const FUNCTION: &str = "function";
const CLASS: &str = "class";
const CONSTANT: &str = "constant";
/// How long one run of the project's tests may take.
const TEST_LIMIT: Duration = Duration::from_secs(300);
/// What httpx's own test server binds; its fixture waits for ever when it cannot.
const TEST_SERVER: &str = "127.0.0.1:8000";
const HTTPX_PYTHON: &str = "LEYLINE_HTTPX_PYTHON";
const PYTEST_ARGS: &str = "LEYLINE_HTTPX_PYTEST_ARGS";
const PYTEST: [&str; 6] = ["-m", "pytest", "-x", "-q", "-p", "no:cacheprovider"];

static HEAVY: Mutex<()> = Mutex::new(());

/// The lock every test that runs the indexer holds.
fn heavy() -> MutexGuard<'static, ()> {
    HEAVY.lock().unwrap_or_else(|e| e.into_inner())
}

/// Says why `test` does not run, or fails when `LEYLINE_REQUIRE_TOOLS` is set.
fn skip(test: &str, why: &str) {
    assert!(
        std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
        "{test} cannot run and LEYLINE_REQUIRE_TOOLS is set: {why}"
    );
    eprintln!("{test}: skipped: {why}");
}

/// Whether the indexer is found as the command line finds it; else [`skip`].
fn indexer(test: &str) -> bool {
    let python = sorcerer_leyline_lang::by_name("python").expect("python is registered");
    let config = config_of(python).expect("python has deps.toml");
    let why = match std::env::var_os("LEYLINE_SCIP_PYTHON") {
        None => "LEYLINE_SCIP_PYTHON is not set".to_string(),
        Some(_) => match sorcerer_leyline_deps::find(config) {
            Ok(_) => return true,
            Err(e) => e.reason(),
        },
    };
    skip(test, &why);
    false
}

// ---------------------------------------------------------------------------------------
// The sample rule.

/// Which group a picked definition is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    Rest,
    Methods,
}

impl Group {
    fn label(self) -> &'static str {
        match self {
            Group::Rest => "rest",
            Group::Methods => "methods",
        }
    }
}

/// A definition of the sample: its address without ordinals, and its own name.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pick {
    group: Group,
    address: String,
    own: String,
}

impl Pick {
    fn new_name(&self) -> String {
        format!("{}{SUFFIX}", self.own)
    }
}

/// `n` of `list` evenly spaced: the one at `floor(j * len / n)` for `j` in `0..n`; all of
/// it when it holds fewer than `n`.
fn evenly<T: Clone>(list: &[T], n: usize) -> Vec<T> {
    if list.len() < n {
        return list.to_vec();
    }
    (0..n).map(|j| list[j * list.len() / n].clone()).collect()
}

/// The two groups of the rule, each sorted by address: the rest, then the methods, from
/// the answer of `defs --json`.
fn groups(defs: &Value) -> (Vec<Pick>, Vec<Pick>) {
    let list = defs["definitions"].as_array().expect("definitions");
    // The kinds at each (path, qualified name), ordinals taken out.
    let mut kinds: BTreeMap<(&str, String), BTreeSet<&str>> = BTreeMap::new();
    for d in list {
        let path = d["path"].as_str().expect("a path");
        let name = without_ordinals(d["name"].as_str().expect("a name"));
        kinds
            .entry((path, name))
            .or_default()
            .insert(d["kind"].as_str().expect("a kind"));
    }
    let mut tests: BTreeMap<&str, IgnoreSet> = BTreeMap::new();
    let mut rest = BTreeMap::new();
    let mut methods = BTreeMap::new();
    for d in list {
        let kind = d["kind"].as_str().unwrap();
        if ![FUNCTION, CLASS, CONSTANT].contains(&kind) {
            continue;
        }
        let language = d["language"].as_str().expect("a language");
        let Some(lang) = sorcerer_leyline_lang::by_name(language) else {
            continue;
        };
        let Some(config) = config_of(lang) else {
            continue;
        };
        let path = d["path"].as_str().unwrap();
        let test = tests.entry(language).or_insert_with(|| {
            IgnoreSet::parse(&lang.test_paths().join("\n")).expect("valid test paths")
        });
        if test.is_ignored(path) {
            continue;
        }
        let name = without_ordinals(d["name"].as_str().unwrap());
        let own = name.rsplit('.').next().unwrap().to_string();
        if !named_freely(config, &own) {
            continue;
        }
        // The containers, innermost first.
        let mut containers = Vec::new();
        let mut outer = name.as_str();
        while let Some((head, _)) = outer.rsplit_once('.') {
            containers.push(kinds.get(&(path, head.to_string())));
            outer = head;
        }
        if containers
            .iter()
            .any(|k| k.is_none_or(|k| k.contains(FUNCTION)))
        {
            continue;
        }
        let in_class = containers
            .first()
            .is_some_and(|k| k.is_some_and(|k| k.contains(CLASS)));
        let address = without_ordinals(d["address"].as_str().expect("an address"));
        let (group, into) = if kind == FUNCTION && in_class {
            (Group::Methods, &mut methods)
        } else {
            (Group::Rest, &mut rest)
        };
        into.entry(address.clone()).or_insert(Pick {
            group,
            address,
            own,
        });
    }
    (
        rest.into_values().collect(),
        methods.into_values().collect(),
    )
}

/// Whether the language calls neither `own` nor the name it is renamed to.
fn named_freely(config: &DepsConfig, own: &str) -> bool {
    !config.calls(own) && !config.calls(&format!("{own}{SUFFIX}"))
}

/// The picks of `defs`: `n.0` of the rest, then `n.1` methods.
fn sample(defs: &Value, n: (usize, usize)) -> Vec<Pick> {
    let (rest, methods) = groups(defs);
    let mut picks = evenly(&rest, n.0);
    picks.extend(evenly(&methods, n.1));
    picks
}

// ---------------------------------------------------------------------------------------
// What a run says.

/// The time of each check that ran, from the line `checks: ...` of the error stream.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Checks {
    read_back: Option<f64>,
    indexed_again: Option<f64>,
}

/// The checks' times of the last line of `stderr` that starts with `checks: `.
fn checks_of(stderr: &str) -> Checks {
    let Some(line) = stderr
        .lines()
        .rev()
        .find_map(|l| l.strip_prefix("checks: "))
    else {
        return Checks::default();
    };
    let seconds = |label: &str| {
        line.split(", ").find_map(|part| {
            part.strip_prefix(label)?
                .strip_suffix(" s")?
                .trim()
                .parse()
                .ok()
        })
    };
    Checks {
        read_back: seconds("read back "),
        indexed_again: seconds("indexed again "),
    }
}

/// The first line of `stderr` that starts with `leyline: `, that prefix taken off.
fn message_of(stderr: &str) -> Option<&str> {
    stderr.lines().find_map(|l| l.strip_prefix("leyline: "))
}

const CHECK_FAILED: &str = "the rename fails the check ";
const PUNCTUATION: &[char] = &['(', ')', ',', ';', ':', '"', '\''];
const REPLACED: &str = "…";

/// The reason of a refusal, by the rule of `scripts/rename-sample.md`: a failed check by
/// its name, any other message with the names, paths and numbers it holds replaced.
fn reason_of(message: &str, old: &str, new: &str) -> String {
    if let Some(rest) = message.strip_prefix(CHECK_FAILED) {
        let name = rest.split([':', ';']).next().unwrap_or(rest);
        return format!("check {}", name.trim());
    }
    let words: Vec<String> = message
        .split(' ')
        .map(|word| {
            let start = word.len() - word.trim_start_matches(PUNCTUATION).len();
            let mut core = &word[start..];
            core = core.trim_end_matches(PUNCTUATION);
            if let Some(c) = core.strip_suffix('.') {
                core = c.trim_end_matches(PUNCTUATION);
            }
            let end = start + core.len();
            let kept = !core.is_empty()
                && core
                    .chars()
                    .all(|c| c.is_ascii_alphabetic() || c == '\'' || c == '-')
                && (core == core.to_ascii_lowercase() || core == core.to_ascii_uppercase())
                && core != old
                && core != new;
            if kept || core.is_empty() {
                word.to_string()
            } else {
                format!("{}{REPLACED}{}", &word[..start], &word[end..])
            }
        })
        .collect();
    let mut out = words.join(" ");
    let pair = format!("{REPLACED}, {REPLACED}");
    while out.contains(&pair) {
        out = out.replace(&pair, REPLACED);
    }
    out
}

/// How a run of the project's tests ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tests {
    Passed,
    Failed,
    TimedOut,
}

impl Tests {
    fn label(self) -> &'static str {
        match self {
            Tests::Passed => "passed",
            Tests::Failed => "failed",
            Tests::TimedOut => "timed out",
        }
    }
}

/// How a rename that was written stands against design bar 1: no rename that ends with the
/// three lists empty may fail the tests; one that ends with a list not empty and fails them
/// is reported, with whether a list names what failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Judged {
    /// Written with the three lists empty, and the tests failed.
    FailsTheBar,
    /// Written with a list not empty, and the tests failed.
    Reported,
    /// The tests passed, or the rename was not written.
    Neither,
}

/// What one rename of the sample gave.
#[derive(Debug, Clone, Default)]
struct Outcome {
    group: Option<Group>,
    address: String,
    /// The dry run's status.
    status: i32,
    /// For a rename that would write: the places edited, the counts of `not_settled`,
    /// `mentions` and `files_not_read`, and `read_as_changed`.
    places: Option<u64>,
    lists: Option<[usize; 3]>,
    read_as_changed: Vec<String>,
    checks: Checks,
    /// For a refusal: the reason normalised, and the message as written.
    reason: Option<String>,
    message: Option<String>,
    /// For a dry run that neither would write nor was refused (a status outside 0, 1 and
    /// 3, or 1 with no message of the command): its status and what it said.
    failed: Option<String>,
    /// For a rename that would write: its `exports` entries, as (path, line).
    exports: Vec<(String, u64)>,
    /// httpx: how the rename made after its dry run differs from it, in its status or in
    /// its answer but for `written`.
    disagrees: Option<String>,
    /// httpx: how the project's tests ended after the rename was written.
    tests: Option<Tests>,
    /// httpx: the definitions `changed` reads as `body_changed` beyond the read-back's two
    /// exceptions, or why `changed` gave none.
    unexplained: Option<Result<Vec<String>, String>>,
    /// httpx, when the tests failed: the first failing test and the first `E ` line.
    pytest: Option<(String, String)>,
}

/// How a run of the command failed, when it neither succeeded (0, 3) nor refused with a
/// message of its own (1 and a `leyline: ` line): its status and what it said.
fn command_failed(ran: &Ran) -> Option<String> {
    let message = message_of(&ran.stderr);
    if matches!(ran.code, 0 | 3) || (ran.code == 1 && message.is_some()) {
        return None;
    }
    let lines = || ran.stderr.lines().map(str::trim).filter(|l| !l.is_empty());
    let said = message
        .map(|m| format!("leyline: {m}"))
        .or_else(|| lines().find(|l| l.contains("panicked")).map(str::to_string))
        .or_else(|| lines().next_back().map(str::to_string))
        .unwrap_or_else(|| "no message".to_string());
    Some(format!("status {}: {said}", ran.code))
}

/// The names of the three lists of what was not updated.
const LISTS: [&str; 3] = ["not_settled", "mentions", "files_not_read"];

impl Outcome {
    /// The outcome of the dry run of `pick`.
    fn of(pick: &Pick, ran: &Ran) -> Outcome {
        let mut o = Outcome {
            group: Some(pick.group),
            address: pick.address.clone(),
            status: ran.code,
            checks: checks_of(&ran.stderr),
            ..Outcome::default()
        };
        if o.would_write() {
            match serde_json::from_slice::<Value>(&ran.stdout) {
                Ok(answer) => o.read_answer(&answer),
                Err(e) => o.message = Some(format!("the answer is not JSON: {e}")),
            }
        } else if let Some(failed) = command_failed(ran) {
            o.failed = Some(failed);
        } else {
            let message = message_of(&ran.stderr).expect("a refusal's message");
            o.reason = Some(reason_of(message, &pick.own, &pick.new_name()));
            o.message = Some(message.to_string());
        }
        o
    }

    fn read_answer(&mut self, answer: &Value) {
        let len = |key: &str| answer[key].as_array().map_or(0, Vec::len);
        self.places = Some(
            answer["files"]
                .as_array()
                .map_or(0, |f| f.iter().filter_map(|f| f["places"].as_u64()).sum()),
        );
        self.lists = Some(LISTS.map(len));
        self.read_as_changed = answer["read_as_changed"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        self.exports = answer["exports"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|e| Some((e["path"].as_str()?.to_string(), e["line"].as_u64()?)))
                    .collect()
            })
            .unwrap_or_default();
    }

    /// Whether the command refused the rename, with a reason.
    fn refused(&self) -> bool {
        !self.would_write() && self.failed.is_none()
    }

    /// Whether the rename passed both checks and would be written.
    fn would_write(&self) -> bool {
        self.status == 0 || self.status == 3
    }

    fn failed_the_tests(&self) -> bool {
        self.would_write() && matches!(self.tests, Some(Tests::Failed | Tests::TimedOut))
    }

    /// Where the rename stands against design bar 1.
    fn judged(&self) -> Judged {
        match (self.failed_the_tests(), self.lists == Some([0; 3])) {
            (false, _) => Judged::Neither,
            (true, true) => Judged::FailsTheBar,
            (true, false) => Judged::Reported,
        }
    }

    /// The line that reports a rename ended with a list not empty and failed the tests:
    /// its address, the lists not empty with their counts, the first failing test and the
    /// first `E ` line (`-` for one not recorded).
    fn report_line(&self) -> String {
        let lists = self.lists.unwrap_or_default();
        let named: Vec<String> = LISTS
            .iter()
            .zip(lists)
            .filter(|(_, n)| *n > 0)
            .map(|(list, n)| format!("{list} {n}"))
            .collect();
        let (test, error) = self
            .pytest
            .clone()
            .unwrap_or_else(|| ("-".to_string(), "-".to_string()));
        format!(
            "{}: {} not empty; first failing test {test}; {error}",
            self.address,
            named.join(", ")
        )
    }

    /// The line of the rename: group, address, status, places, the three lists' counts,
    /// the checks' times, the tests, `changed`'s count, the reason.
    fn line(&self) -> String {
        let dash = || "-".to_string();
        let seconds = |s: Option<f64>| s.map_or_else(dash, |s| format!("{s:.3}"));
        let lists = self.lists.unwrap_or_default();
        let count = |i: usize| self.lists.map_or_else(dash, |_| lists[i].to_string());
        let tests = match (self.tests, &self.disagrees) {
            (Some(t), None) => t.label().to_string(),
            (Some(t), Some(d)) => format!("{} ({d})", t.label()),
            (None, Some(d)) => format!("not run: {d}"),
            (None, None) => dash(),
        };
        let unexplained = match &self.unexplained {
            Some(Ok(names)) => names.len().to_string(),
            Some(Err(_)) => "?".to_string(),
            None => dash(),
        };
        [
            self.group.map_or("-", Group::label).to_string(),
            self.address.clone(),
            self.status.to_string(),
            self.places.map_or_else(dash, |p| p.to_string()),
            count(0),
            count(1),
            count(2),
            seconds(self.checks.read_back),
            seconds(self.checks.indexed_again),
            tests,
            unexplained,
            match &self.failed {
                Some(failed) => format!("the command failed: {failed}"),
                None => self.reason.clone().unwrap_or_else(dash),
            },
        ]
        .join("\t")
    }

    /// [`Outcome::line`], then the definitions `changed` read as changed beyond the two
    /// exceptions, the message as written, and, when the tests failed, the first failing
    /// test and the first `E ` line: the line of the file.
    fn file_line(&self) -> String {
        let names = match &self.unexplained {
            Some(Ok(names)) => names.join(", "),
            Some(Err(why)) => why.clone(),
            None => "-".to_string(),
        };
        let message = self.message.clone().unwrap_or_else(|| "-".to_string());
        let (test, error) = self
            .pytest
            .clone()
            .unwrap_or_else(|| ("-".to_string(), "-".to_string()));
        format!("{}\t{names}\t{message}\t{test}\t{error}", self.line())
    }
}

const HEADER: &str = "group\taddress\tstatus\tplaces\tnot_settled\tmentions\tfiles_not_read\t\
                      read back s\tindexed again s\ttests\tbody_changed beyond the two exceptions\t\
                      reason";
const FILE_HEADER: &str = "\tbody_changed beyond the two exceptions (names)\tmessage\t\
                           first failing test\tfirst E line";

/// The median and the largest of `values`.
fn median_and_largest(values: &[f64]) -> Option<(f64, f64)> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let n = sorted.len();
    let largest = *sorted.last()?;
    let median = if n % 2 == 1 {
        sorted[n / 2]
    } else {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    };
    Some((median, largest))
}

/// The totals of design bar 3, the rest and the methods apart: one line each,
/// `group<TAB>what<TAB>value`. `written` is the word for a rename that passed both checks
/// (`written`, or `would be written` for dry runs); `with_tests` adds the count of
/// renames that passed both checks and failed the tests.
fn totals(outcomes: &[Outcome], written: &str, with_tests: bool) -> Vec<String> {
    let mut lines = Vec::new();
    for group in [Group::Rest, Group::Methods] {
        let of: Vec<&Outcome> = outcomes.iter().filter(|o| o.group == Some(group)).collect();
        let label = group.label();
        let mut say = |what: String, value: String| lines.push(format!("{label}\t{what}\t{value}"));
        say("renames".into(), of.len().to_string());
        let empty = of
            .iter()
            .filter(|o| o.would_write() && o.lists == Some([0; 3]))
            .count();
        let listed: Vec<&&Outcome> = of
            .iter()
            .filter(|o| o.would_write() && o.lists != Some([0; 3]))
            .collect();
        say(
            format!("{written} with the three lists empty"),
            empty.to_string(),
        );
        say(
            format!("{written} with a list not empty"),
            listed.len().to_string(),
        );
        for (i, list) in LISTS.iter().enumerate() {
            let n = listed
                .iter()
                .filter(|o| o.lists.is_some_and(|l| l[i] > 0))
                .count();
            say(format!("{written} with {list} not empty"), n.to_string());
        }
        let refused: Vec<&&Outcome> = of.iter().filter(|o| o.refused()).collect();
        say("refused".into(), refused.len().to_string());
        let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
        for o in &refused {
            *reasons
                .entry(o.reason.as_deref().unwrap_or("-"))
                .or_default() += 1;
        }
        for (reason, n) in reasons {
            say(format!("refused: {reason}"), n.to_string());
        }
        let failed = of.iter().filter(|o| o.failed.is_some()).count();
        say("the command failed".into(), failed.to_string());
        if with_tests {
            let disagree = of.iter().filter(|o| o.disagrees.is_some()).count();
            say(
                "the rename and its dry run disagree".into(),
                disagree.to_string(),
            );
            let failed: Vec<&&Outcome> = of.iter().filter(|o| o.failed_the_tests()).collect();
            say(
                "passed both checks and failed the tests".into(),
                failed.len().to_string(),
            );
            let unsettled = failed
                .iter()
                .filter(|o| o.lists.is_some_and(|l| l[0] > 0))
                .count();
            say(
                "passed both checks and failed the tests, not_settled not empty".into(),
                unsettled.to_string(),
            );
            let settled = failed.iter().filter(|o| o.lists == Some([0; 3])).count();
            say(
                "passed both checks and failed the tests, the three lists empty".into(),
                settled.to_string(),
            );
        }
        for (check, time) in [
            (
                "read back",
                (|c: &Checks| c.read_back) as fn(&Checks) -> Option<f64>,
            ),
            ("indexed again", |c: &Checks| c.indexed_again),
        ] {
            let times: Vec<f64> = of.iter().filter_map(|o| time(&o.checks)).collect();
            let (median, largest) = match median_and_largest(&times) {
                Some((m, l)) => (format!("{m:.3}"), format!("{l:.3}")),
                None => ("-".into(), "-".into()),
            };
            say(format!("{check}, median s"), median);
            say(format!("{check}, largest s"), largest);
        }
    }
    lines
}

// ---------------------------------------------------------------------------------------
// Running things.

/// `target/rename-corpus/<test>`, empty.
fn work(test: &str) -> PathBuf {
    let dir = under_target(
        "the test's folder",
        &target_dir().join("rename-corpus").join(test),
    );
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `cmd` with the machine's git configuration out of reach.
fn isolated(cmd: &mut Command) -> &mut Command {
    cmd.env("GIT_CONFIG_GLOBAL", empty_git_config())
        .env("GIT_CONFIG_NOSYSTEM", "1")
}

/// `git <args>` in `dir`, which must succeed: trimmed stdout.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = isolated(Command::new("git").arg("-C").arg(dir).args(args))
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?} in {} failed: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// A local clone of httpx at `dest`, under `target/`, with the pinned commit checked out.
fn clone_httpx(dest: &Path) -> PathBuf {
    let dest = under_target("the clone", dest);
    assert!(!dest.exists(), "{} exists already", dest.display());
    std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
    let out = isolated(
        Command::new("git")
            .args([
                "clone",
                "--quiet",
                "--local",
                "--no-hardlinks",
                "--no-checkout",
            ])
            .arg(corpus("httpx"))
            .arg(&dest),
    )
    .output()
    .expect("run git clone");
    assert!(
        out.status.success(),
        "git clone of httpx failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    git(&dest, &["checkout", "--quiet", "--detach", HTTPX_COMMIT]);
    dest
}

/// The clone of httpx put back exactly as checked out: tracked files restored, every
/// file git does not track removed, ignored ones included; then checked clean.
fn put_back(repo: &Path) {
    let repo = under_target("the clone that is cleaned", repo);
    assert!(
        repo.starts_with(under_target("", &target_dir().join("rename-corpus"))),
        "{} is not a clone of this test",
        repo.display()
    );
    git(&repo, &["reset", "--quiet", "--hard", HTTPX_COMMIT]);
    git(&repo, &["clean", "-ffdxq"]);
    assert_eq!(git(&repo, &["rev-parse", "HEAD"]), HTTPX_COMMIT);
    let status = git(
        &repo,
        &[
            "status",
            "--porcelain",
            "--ignored",
            "--untracked-files=all",
        ],
    );
    assert!(status.is_empty(), "the clone is not clean:\n{status}");
}

/// How a run of the command ended.
struct Ran {
    code: i32,
    stdout: Vec<u8>,
    stderr: String,
}

/// `leyline -C <repo> --store <store> <args>` with this process's environment (the
/// indexer included).
fn leyline(repo: &Path, store: &Path, args: &[&str]) -> Ran {
    let out = isolated(&mut Command::new(env!("CARGO_BIN_EXE_leyline")))
        .env("LEYLINE_HOME", corpus_home())
        .arg("-C")
        .arg(repo)
        .arg("--store")
        .arg(store)
        .args(args)
        .output()
        .expect("run leyline");
    Ran {
        code: out.status.code().unwrap_or(-1),
        stdout: out.stdout,
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
    }
}

/// The answer of `defs --json` at the folder's HEAD.
fn defs(repo: &Path, store: &Path) -> Value {
    let ran = leyline(repo, store, &["defs", "--json"]);
    assert_eq!(ran.code, 0, "leyline defs failed: {}", ran.stderr);
    serde_json::from_slice(&ran.stdout).expect("defs --json gives JSON")
}

/// The dry run of `pick`.
fn dry_run(repo: &Path, store: &Path, pick: &Pick) -> Ran {
    let new = pick.new_name();
    leyline(
        repo,
        store,
        &["rename", &pick.address, &new, "--dry-run", "--json"],
    )
}

/// The addresses, without ordinals, of the definitions of `defs` (the answer of `defs
/// --json` at HEAD) whose lines hold one of `exports`, as (path, line): the holders of an
/// edited export entry.
fn export_holders(defs: &Value, exports: &[(String, u64)]) -> BTreeSet<String> {
    let list = defs["definitions"].as_array().expect("definitions");
    list.iter()
        .filter(|d| {
            let (Some(path), Some(start), Some(end)) = (
                d["path"].as_str(),
                d["start_line"].as_u64(),
                d["end_line"].as_u64(),
            ) else {
                return false;
            };
            exports
                .iter()
                .any(|(p, line)| p == path && (start..=end).contains(line))
        })
        .filter_map(|d| d["address"].as_str().map(without_ordinals))
        .collect()
}

/// The definitions the answer of `changed --json` reads as `body_changed` beyond the
/// read-back's two exceptions: those in `read_as_changed`, and those that hold an edited
/// export entry (`holders`). Design bar 5, observed.
fn beyond_exceptions(
    changed: &Value,
    read_as_changed: &[String],
    holders: &BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let items = changed["answer"]
        .as_array()
        .ok_or("changed gave no items")?;
    let mut beyond: Vec<String> = items
        .iter()
        .filter(|i| i["change"] == "body_changed")
        .filter_map(|i| i["address"].as_str())
        .map(without_ordinals)
        .filter(|a| !read_as_changed.contains(a) && !holders.contains(a))
        .collect();
    beyond.dedup();
    Ok(beyond)
}

/// [`beyond_exceptions`] of `changed --json` run on the folder, against HEAD.
fn beyond_the_exceptions(
    repo: &Path,
    store: &Path,
    read_as_changed: &[String],
    holders: &BTreeSet<String>,
) -> Result<Vec<String>, String> {
    let ran = leyline(repo, store, &["changed", "--json"]);
    if ran.code != 0 {
        return Err(format!(
            "changed exited {}: {}",
            ran.code,
            message_of(&ran.stderr).unwrap_or("no message")
        ));
    }
    let answer: Value = serde_json::from_slice(&ran.stdout).map_err(|e| e.to_string())?;
    beyond_exceptions(&answer, read_as_changed, holders)
}

/// The first failing test of pytest's `output` (from its `FAILED ` or `ERROR ` summary
/// line) and the first line that starts with `E `, trimmed, tabs replaced by spaces;
/// `-` for what is not there.
fn pytest_failure(output: &str) -> (String, String) {
    let test = output
        .lines()
        .find_map(|l| {
            l.strip_prefix("FAILED ")
                .or_else(|| l.strip_prefix("ERROR "))
        })
        .map(|rest| rest.split(" - ").next().unwrap_or(rest).trim().to_string());
    let error = output
        .lines()
        .find(|l| l.starts_with("E "))
        .map(|l| l.replace('\t', " ").trim().to_string());
    let dash = || "-".to_string();
    (test.unwrap_or_else(dash), error.unwrap_or_else(dash))
}

/// `address` made safe for a file name: every character but a letter, a digit, `.`, `-`
/// and `_` replaced by `_`.
fn safe_name(address: &str) -> String {
    address
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// The extra words of the pytest command, when `LEYLINE_HTTPX_PYTEST_ARGS` is set.
fn pytest_extra() -> Option<Vec<String>> {
    std::env::var(PYTEST_ARGS)
        .ok()
        .map(|v| v.split_whitespace().map(str::to_string).collect())
}

/// `path` made absolute against the current directory when it is a path; a bare name
/// (no separator) is left as it is, for the `PATH` to find.
fn absolute(path: &OsStr) -> PathBuf {
    let path = Path::new(path);
    if path.is_absolute() || path.components().count() < 2 {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap().join(path)
    }
}

/// Panics, saying so, when the test server's port cannot be bound.
fn test_server_port_is_free() {
    if let Err(e) = std::net::TcpListener::bind(TEST_SERVER) {
        panic!(
            "{TEST_SERVER} cannot be bound ({e}): httpx's tests start a server there, and \
             their fixture waits for ever when it cannot. Free the port, or set {PYTEST_ARGS} \
             to run the tests without that check"
        );
    }
}

/// The project's tests, run from the clone's root with this process's environment, the
/// output in `log`; killed past [`TEST_LIMIT`]. The log is removed when they pass.
fn project_tests(python: &Path, repo: &Path, extra: &[String], log: &Path) -> Tests {
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    let out = std::fs::File::create(log).unwrap();
    let mut child = testing::start_in_group(
        Command::new(python)
            .args(PYTEST)
            .args(extra)
            .current_dir(repo)
            .stdin(Stdio::null())
            .stdout(out.try_clone().unwrap())
            .stderr(out),
    )
    .unwrap_or_else(|e| panic!("cannot run {}: {e}", python.display()));
    let started = Instant::now();
    let ended = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break if status.success() {
                Tests::Passed
            } else {
                Tests::Failed
            };
        }
        if started.elapsed() > TEST_LIMIT {
            // The whole group, so that no server it started is left running.
            testing::stop_group_of(&mut child);
            break Tests::TimedOut;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    if ended == Tests::Passed {
        std::fs::remove_file(log).unwrap();
    }
    ended
}

/// The test's lines, said on the error stream as soon as known and written to its file.
struct Report {
    path: PathBuf,
    file: std::fs::File,
}

impl Report {
    fn new(path: PathBuf) -> Report {
        let file = std::fs::File::create(&path).unwrap();
        Report { path, file }
    }

    /// `line` on the error stream, and `in_file` in the file.
    fn say_and_write(&mut self, line: &str, in_file: &str) {
        eprintln!("{line}");
        writeln!(self.file, "{in_file}").unwrap();
        self.file.flush().unwrap();
    }

    fn say(&mut self, line: &str) {
        self.say_and_write(line, line);
    }

    fn rename(&mut self, o: &Outcome) {
        self.say_and_write(&o.line(), &o.file_line());
    }

    /// The totals, then (httpx) one line for each rename reported by bar 1, then the
    /// file's path, last.
    fn finish(mut self, outcomes: &[Outcome], written: &str, with_tests: bool) -> PathBuf {
        for line in totals(outcomes, written, with_tests) {
            self.say(&line);
        }
        for o in outcomes.iter().filter(|o| o.judged() == Judged::Reported) {
            self.say(&format!(
                "# reported, a list not empty: {}",
                o.report_line()
            ));
        }
        eprintln!("{}", self.path.display());
        self.path
    }
}

// ---------------------------------------------------------------------------------------
// The three tests on real code.

#[test]
#[ignore]
fn httpx_renames_pass_its_tests() {
    let test = "httpx_renames_pass_its_tests";
    if !indexer(test) {
        return;
    }
    let Some(python) = std::env::var_os(HTTPX_PYTHON) else {
        skip(test, &format!("{HTTPX_PYTHON} is not set"));
        return;
    };
    let python = absolute(&python);
    let extra = pytest_extra();
    let _lock = heavy();
    let work = work(test);
    let repo = clone_httpx(&work.join("httpx"));
    let store = work.join("store.db");
    let logs = work.join("tests");
    let mut report = Report::new(work.join("renames.tsv"));

    let mut command: Vec<OsString> = vec![python.clone().into()];
    command.extend(PYTEST.iter().map(OsString::from));
    command.extend(extra.iter().flatten().map(OsString::from));
    let command = command
        .iter()
        .map(|w| w.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ");
    report.say(&format!(
        "# httpx at {HTTPX_COMMIT}; tests: {command}{}; the rest {}, methods {}",
        if extra.is_some() {
            format!(" ({PYTEST_ARGS} set: port {TEST_SERVER} not checked)")
        } else {
            String::new()
        },
        HTTPX_PICKS.0,
        HTTPX_PICKS.1
    ));
    let waived = extra.is_some();
    let extra = extra.unwrap_or_default();
    if !waived {
        test_server_port_is_free();
    }
    let baseline = project_tests(&python, &repo, &extra, &logs.join("baseline.log"));
    assert_eq!(
        baseline,
        Tests::Passed,
        "httpx's tests do not pass before any rename ({}); see {}",
        baseline.label(),
        logs.join("baseline.log").display()
    );
    put_back(&repo);

    let listing = defs(&repo, &store);
    let picks = sample(&listing, HTTPX_PICKS);
    report.say_and_write(HEADER, &format!("{HEADER}{FILE_HEADER}"));
    let mut outcomes = Vec::new();
    for pick in &picks {
        let dry = dry_run(&repo, &store, pick);
        let mut o = Outcome::of(pick, &dry);
        if o.would_write() {
            let new = pick.new_name();
            let ran = leyline(&repo, &store, &["rename", &pick.address, &new, "--json"]);
            o.disagrees = disagreement(&dry, &ran);
            if ran.code == 0 || ran.code == 3 {
                let holders = export_holders(&listing, &o.exports);
                o.unexplained = Some(beyond_the_exceptions(
                    &repo,
                    &store,
                    &o.read_as_changed,
                    &holders,
                ));
                // Beside the file of lines; kept only when the tests do not pass.
                let log = work.join(format!("{}.log", safe_name(&pick.address)));
                let tests = project_tests(&python, &repo, &extra, &log);
                if tests != Tests::Passed {
                    let output = std::fs::read(&log).unwrap_or_default();
                    o.pytest = Some(pytest_failure(&String::from_utf8_lossy(&output)));
                }
                o.tests = Some(tests);
            }
            put_back(&repo);
        }
        report.rename(&o);
        outcomes.push(o);
    }
    report.finish(&outcomes, "written", true);

    let failed: Vec<&str> = outcomes
        .iter()
        .filter(|o| o.judged() == Judged::FailsTheBar)
        .map(|o| o.address.as_str())
        .collect();
    let disagree: Vec<&str> = outcomes
        .iter()
        .filter(|o| o.disagrees.is_some())
        .map(|o| o.address.as_str())
        .collect();
    let broke = failed_commands(&outcomes);
    assert!(
        failed.is_empty() && disagree.is_empty() && broke.is_empty(),
        "renames that ended with the three lists empty and failed httpx's tests: {failed:?}; \
         renames that differ from their dry run: {disagree:?}; dry runs in which the command failed: \
         {broke:?} (outputs in {})",
        work.display()
    );
}

/// Each dry run in which the command failed, with how: none of them is a refusal.
fn failed_commands(outcomes: &[Outcome]) -> Vec<String> {
    outcomes
        .iter()
        .filter_map(|o| Some(format!("{}: {}", o.address, o.failed.as_ref()?)))
        .collect()
}

/// How the rename differs from its dry run: its status, or its answer but for `written`.
fn disagreement(dry: &Ran, ran: &Ran) -> Option<String> {
    if ran.code != dry.code {
        return Some(format!(
            "the rename exited {}: {}",
            ran.code,
            message_of(&ran.stderr).unwrap_or("no message")
        ));
    }
    let parse = |bytes: &[u8]| serde_json::from_slice::<Value>(bytes).ok();
    let (Some(dry), Some(mut ran)) = (parse(&dry.stdout), parse(&ran.stdout)) else {
        return Some("an answer is not JSON".into());
    };
    if ran["written"] != Value::Bool(true) {
        return Some("the rename says it wrote nothing".into());
    }
    ran["written"] = Value::Bool(false);
    (ran != dry).then(|| "the rename's answer differs from the dry run's".into())
}

#[test]
#[ignore]
fn django_renames_pass_the_checks() {
    let test = "django_renames_pass_the_checks";
    if !indexer(test) {
        return;
    }
    let _lock = heavy();
    let work = work(test);
    let repo = corpus("django");
    let store = work.join("store.db");
    let head = git(&repo, &["rev-parse", "HEAD"]);
    let status = || git(&repo, &["status", "--porcelain", "--untracked-files=all"]);
    let before = status();
    let mut report = Report::new(work.join("renames.tsv"));
    report.say(&format!(
        "# django at {head}, read in place; dry runs only; the rest {}, methods {}",
        DJANGO_PICKS.0, DJANGO_PICKS.1
    ));
    let picks = sample(&defs(&repo, &store), DJANGO_PICKS);
    report.say_and_write(HEADER, &format!("{HEADER}{FILE_HEADER}"));
    let mut outcomes = Vec::new();
    for pick in &picks {
        let o = Outcome::of(pick, &dry_run(&repo, &store, pick));
        report.rename(&o);
        outcomes.push(o);
    }
    report.finish(&outcomes, "would be written", false);
    assert_eq!(
        git(&repo, &["rev-parse", "HEAD"]),
        head,
        "the Django clone moved"
    );
    assert_eq!(status(), before, "the Django clone's files changed");
    let broke = failed_commands(&outcomes);
    assert!(
        broke.is_empty(),
        "dry runs in which the command failed: {broke:?}"
    );
}

/// Files by path, with their bytes (`None` for a file removed).
type Files = BTreeMap<String, Option<Vec<u8>>>;

/// The files of `repo` that differ from HEAD or are new.
fn edited_files(repo: &Path) -> Files {
    let out = isolated(Command::new("git").arg("-C").arg(repo).args([
        "status",
        "--porcelain",
        "-z",
        "--untracked-files=all",
    ]))
    .output()
    .expect("run git status");
    assert!(out.status.success());
    out.stdout
        .split(|&b| b == 0)
        .filter(|entry| entry.len() > 3)
        .map(|entry| {
            let path = String::from_utf8(entry[3..].to_vec()).expect("a UTF-8 path");
            let bytes = std::fs::read(repo.join(&path)).ok();
            (path, bytes)
        })
        .collect()
}

#[test]
#[ignore]
fn a_rename_twice_gives_the_same_bytes() {
    let test = "a_rename_twice_gives_the_same_bytes";
    if !indexer(test) {
        return;
    }
    let _lock = heavy();
    let work = work(test);
    let first = clone_httpx(&work.join("sample").join("httpx"));
    let picks: Vec<Pick> = sample(
        &defs(&first, &work.join("sample").join("store.db")),
        HTTPX_PICKS,
    )
    .into_iter()
    .filter(|p| p.group == Group::Rest)
    .take(TWICE)
    .collect();
    let mut report = Report::new(work.join("renames.tsv"));
    report.say(&format!(
        "# httpx at {HTTPX_COMMIT}; the first {TWICE} of the rest, each renamed in two fresh clones"
    ));
    let mut differ = Vec::new();
    let mut written = 0;
    for (k, pick) in picks.iter().enumerate() {
        let new = pick.new_name();
        let runs: Vec<(Ran, Files)> = ["a", "b"]
            .iter()
            .map(|side| {
                let dir = work.join(format!("{k}-{side}"));
                let repo = clone_httpx(&dir.join("httpx"));
                let ran = leyline(
                    &repo,
                    &dir.join("store.db"),
                    &["rename", &pick.address, &new, "--json"],
                );
                let files = edited_files(&repo);
                (ran, files)
            })
            .collect();
        let (a, b) = (&runs[0], &runs[1]);
        let mut what = Vec::new();
        for (side, run) in [("first", &a.0), ("second", &b.0)] {
            if let Some(failed) = command_failed(run) {
                what.push(format!("the command failed in the {side} run: {failed}"));
            }
        }
        if matches!(a.0.code, 0 | 3) {
            written += 1;
        }
        if a.0.code != b.0.code {
            what.push(format!("status {} and {}", a.0.code, b.0.code));
        }
        if a.0.stdout != b.0.stdout {
            what.push("standard output".to_string());
        }
        if a.1 != b.1 {
            what.push("edited files".to_string());
        }
        let line = format!(
            "{}\tstatus {}\t{} files edited\t{}",
            pick.address,
            a.0.code,
            a.1.len(),
            if what.is_empty() {
                "the same".to_string()
            } else {
                format!("differ: {}", what.join(", "))
            }
        );
        report.say(&line);
        if !what.is_empty() {
            differ.push(format!("{}: {}", pick.address, what.join(", ")));
        }
    }
    eprintln!("{}", report.path.display());
    assert!(
        differ.is_empty(),
        "renamed twice, not the same or the command failed: {differ:?}"
    );
    assert!(
        written > 0,
        "none of the {} renames was written: nothing was compared",
        picks.len()
    );
}

// ---------------------------------------------------------------------------------------
// The harness's own parts, on planted input.

#[test]
fn the_sample_is_evenly_spaced() {
    let ten: Vec<u32> = (0..10).collect();
    assert_eq!(evenly(&ten, 4), [0, 2, 5, 7]);
    assert_eq!(evenly(&ten, 3), [0, 3, 6]);
    assert_eq!(evenly(&ten, 1), [0]);
    assert_eq!(evenly(&ten, 10), ten);
    assert_eq!(evenly(&ten, 0), Vec::<u32>::new());
    assert_eq!(evenly(&ten, 12), ten, "fewer than asked: all of them");
}

/// One definition of a planted `defs` answer.
fn planted(path: &str, name: &str, kind: &str) -> Value {
    let address = if name.is_empty() {
        path.to_string()
    } else {
        format!("{path}:{name}")
    };
    serde_json::json!({
        "address": address, "path": path, "name": name, "kind": kind, "language": "python"
    })
}

#[test]
fn the_rule_keeps_functions_classes_constants_and_methods_outside_tests() {
    let defs = serde_json::json!({ "definitions": [
        planted("pkg/b.py", "", "module"),
        planted("pkg/b.py", "LIMIT", "constant"),
        planted("pkg/b.py", "Shop", "class"),
        planted("pkg/b.py", "Shop.__init__", "function"),
        planted("pkg/b.py", "Shop.open", "function"),
        planted("pkg/b.py", "Shop.Inner", "class"),
        planted("pkg/b.py", "Shop.Inner.close", "function"),
        planted("pkg/b.py", "helper", "function"),
        planted("pkg/b.py", "helper.inner", "function"),
        planted("pkg/b.py", "helper#2", "function"),
        planted("pkg/b.py", "orphan.method", "function"),
        planted("pkg/a.py", "run", "function"),
        planted("pkg/a.py", "__version__", "constant"),
        planted("tests/test_b.py", "test_open", "function"),
        planted("pkg/conftest.py", "fixture", "function"),
        planted("pkg/test_c.py", "check", "function"),
    ]});
    let (rest, methods) = groups(&defs);
    let addresses =
        |picks: &[Pick]| -> Vec<String> { picks.iter().map(|p| p.address.clone()).collect() };
    assert_eq!(
        addresses(&rest),
        [
            "pkg/a.py:run",
            "pkg/b.py:LIMIT",
            "pkg/b.py:Shop",
            "pkg/b.py:Shop.Inner",
            "pkg/b.py:helper",
        ]
    );
    assert_eq!(
        addresses(&methods),
        ["pkg/b.py:Shop.Inner.close", "pkg/b.py:Shop.open"]
    );
    assert!(rest.iter().all(|p| p.group == Group::Rest));
    assert!(methods.iter().all(|p| p.group == Group::Methods));
    assert_eq!(methods[1].own, "open");
    assert_eq!(methods[1].new_name(), "open_renamed");

    let picks = sample(&defs, (2, 1));
    assert_eq!(
        addresses(&picks),
        ["pkg/a.py:run", "pkg/b.py:Shop", "pkg/b.py:Shop.Inner.close"]
    );
}

#[test]
fn the_checks_line_is_read() {
    let both = "indexing...\nchecks: read back 0.004 s, indexed again 1.812 s\n";
    assert_eq!(
        checks_of(both),
        Checks {
            read_back: Some(0.004),
            indexed_again: Some(1.812)
        }
    );
    let one = "checks: read back 0.250 s\nleyline: the rename fails the check read back; \
               nothing written\n";
    assert_eq!(
        checks_of(one),
        Checks {
            read_back: Some(0.25),
            indexed_again: None
        }
    );
    assert_eq!(checks_of("leyline: x is a module\n"), Checks::default());
    assert_eq!(checks_of(""), Checks::default());
}

#[test]
fn reasons_are_normalised() {
    let stderr = "progress\nchecks: read back 0.1 s\nleyline: the rename fails the check read \
                  back: two names; nothing written\n  a.py:3  expected x, found y\n";
    let message = message_of(stderr).unwrap();
    assert_eq!(reason_of(message, "f", "f_renamed"), "check read back");
    assert_eq!(
        reason_of(
            "the rename fails the check indexed again; nothing written",
            "f",
            "f_renamed"
        ),
        "check indexed again"
    );

    let base = |address: &str, base: &str| {
        format!(
            "{address} names the base {base}, which is not settled: what {address} \
             implements cannot be worked out"
        )
    };
    let one = reason_of(
        &base("httpx/_client.py:Client.send", "BaseClient"),
        "send",
        "send_renamed",
    );
    let other = reason_of(
        &base("httpx/_models.py:Response.read", "_Base"),
        "read",
        "read_renamed",
    );
    assert_eq!(
        one,
        "… names the base …, which is not settled: what … implements cannot be worked out"
    );
    assert_eq!(one, other);

    assert_eq!(
        reason_of(
            "these files to be edited differ from HEAD in the working folder: a/b.py, c.py",
            "f",
            "f_renamed"
        ),
        "these files to be edited differ from HEAD in the working folder: …"
    );
    assert_eq!(
        reason_of(
            "two edits overlap in a.py, at bytes 3..5 and 4..9: nothing is edited",
            "f",
            "f_renamed"
        ),
        "two edits overlap in …, at bytes … and …: nothing is edited"
    );
    assert_eq!(
        reason_of("\"go\" is not an identifier", "stop", "go"),
        "\"…\" is not an identifier"
    );
    assert_eq!(
        reason_of("stop is a name the language itself calls", "stop", "go"),
        "… is a name the language itself calls"
    );
    assert_eq!(
        reason_of(
            "open_renamed is already bound at the top of pkg/b.py",
            "open",
            "open_renamed"
        ),
        "… is already bound at the top of …"
    );
}

/// A planted outcome.
fn outcome(group: Group, status: i32, lists: [usize; 3], reason: Option<&str>) -> Outcome {
    let writes = status == 0 || status == 3;
    Outcome {
        group: Some(group),
        address: format!("a.py:f{status}"),
        status,
        places: writes.then_some(2),
        lists: writes.then_some(lists),
        reason: reason.map(str::to_string),
        tests: writes.then_some(Tests::Passed),
        ..Outcome::default()
    }
}

/// A planted rename that was written, its tests ended as `tests`.
fn written_with(lists: [usize; 3], tests: Tests) -> Outcome {
    let mut o = outcome(
        Group::Rest,
        if lists == [0; 3] { 0 } else { 3 },
        lists,
        None,
    );
    o.tests = Some(tests);
    o
}

#[test]
fn a_rename_with_the_lists_empty_that_failed_the_tests_fails_the_bar() {
    assert_eq!(
        written_with([0; 3], Tests::Failed).judged(),
        Judged::FailsTheBar
    );
    assert_eq!(
        written_with([0; 3], Tests::TimedOut).judged(),
        Judged::FailsTheBar
    );
}

#[test]
fn a_rename_with_a_list_not_empty_that_failed_the_tests_is_reported_not_failed() {
    assert_eq!(
        written_with([0, 2, 0], Tests::Failed).judged(),
        Judged::Reported
    );
    assert_eq!(
        written_with([1, 0, 0], Tests::Failed).judged(),
        Judged::Reported
    );
    assert_eq!(
        written_with([0, 0, 3], Tests::TimedOut).judged(),
        Judged::Reported
    );
}

#[test]
fn a_rename_that_passed_the_tests_or_was_refused_is_neither_failed_nor_reported() {
    assert_eq!(
        written_with([0; 3], Tests::Passed).judged(),
        Judged::Neither
    );
    assert_eq!(
        written_with([1, 1, 0], Tests::Passed).judged(),
        Judged::Neither
    );
    let refused = outcome(Group::Rest, 1, [0; 3], Some("the target is not a name"));
    assert_eq!(refused.judged(), Judged::Neither);
}

#[test]
fn the_report_line_names_the_lists_the_first_test_and_the_first_error() {
    let mut o = written_with([2, 0, 1], Tests::Failed);
    o.address = "a.py:f3".into();
    o.pytest = Some((
        "tests/test_a.py::test_x".into(),
        "E   AssertionError: no".into(),
    ));
    assert_eq!(
        o.report_line(),
        "a.py:f3: not_settled 2, files_not_read 1 not empty; first failing test \
         tests/test_a.py::test_x; E   AssertionError: no"
    );
    o.pytest = None;
    assert_eq!(
        o.report_line(),
        "a.py:f3: not_settled 2, files_not_read 1 not empty; first failing test -; -"
    );
}

#[test]
fn the_totals_count_by_group_list_and_reason() {
    let timed = |mut o: Outcome, read: f64, again: Option<f64>| {
        o.checks = Checks {
            read_back: Some(read),
            indexed_again: again,
        };
        o
    };
    let mut failed = outcome(Group::Rest, 3, [1, 0, 0], None);
    failed.tests = Some(Tests::TimedOut);
    let mut failed_settled = outcome(Group::Rest, 0, [0; 3], None);
    failed_settled.tests = Some(Tests::Failed);
    let mut broke = outcome(Group::Rest, 101, [0; 3], None);
    broke.failed = Some("status 101: thread 'main' panicked".into());
    let outcomes = vec![
        failed_settled,
        broke,
        timed(outcome(Group::Rest, 0, [0; 3], None), 0.1, Some(2.0)),
        timed(failed, 0.3, Some(4.0)),
        timed(outcome(Group::Rest, 3, [2, 5, 0], None), 0.2, Some(3.0)),
        timed(
            outcome(Group::Rest, 1, [0; 3], Some("check read back")),
            0.4,
            None,
        ),
        outcome(Group::Rest, 1, [0; 3], Some("… is a module")),
        outcome(Group::Rest, 1, [0; 3], Some("… is a module")),
        outcome(Group::Methods, 3, [0, 1, 0], None),
    ];
    let lines = totals(&outcomes, "written", true);
    let expected = [
        "rest\trenames\t8",
        "rest\twritten with the three lists empty\t2",
        "rest\twritten with a list not empty\t2",
        "rest\twritten with not_settled not empty\t2",
        "rest\twritten with mentions not empty\t1",
        "rest\twritten with files_not_read not empty\t0",
        "rest\trefused\t3",
        "rest\trefused: check read back\t1",
        "rest\trefused: … is a module\t2",
        "rest\tthe command failed\t1",
        "rest\tthe rename and its dry run disagree\t0",
        "rest\tpassed both checks and failed the tests\t2",
        "rest\tpassed both checks and failed the tests, not_settled not empty\t1",
        "rest\tpassed both checks and failed the tests, the three lists empty\t1",
        "rest\tread back, median s\t0.250",
        "rest\tread back, largest s\t0.400",
        "rest\tindexed again, median s\t3.000",
        "rest\tindexed again, largest s\t4.000",
        "methods\trenames\t1",
        "methods\twritten with the three lists empty\t0",
        "methods\twritten with a list not empty\t1",
        "methods\twritten with not_settled not empty\t0",
        "methods\twritten with mentions not empty\t1",
        "methods\twritten with files_not_read not empty\t0",
        "methods\trefused\t0",
        "methods\tthe command failed\t0",
        "methods\tthe rename and its dry run disagree\t0",
        "methods\tpassed both checks and failed the tests\t0",
        "methods\tpassed both checks and failed the tests, not_settled not empty\t0",
        "methods\tpassed both checks and failed the tests, the three lists empty\t0",
        "methods\tread back, median s\t-",
        "methods\tread back, largest s\t-",
        "methods\tindexed again, median s\t-",
        "methods\tindexed again, largest s\t-",
    ];
    assert_eq!(lines, expected);

    let dry = totals(&outcomes, "would be written", false);
    assert!(dry.contains(&"rest\twould be written with the three lists empty\t2".to_string()));
    assert!(dry.contains(&"rest\tthe command failed\t1".to_string()));
    assert!(!dry.iter().any(|l| l.contains("failed the tests")));
}

#[test]
fn an_outcome_is_read_from_the_run() {
    let pick = Pick {
        group: Group::Methods,
        address: "pkg/b.py:Shop.open".into(),
        own: "open".into(),
    };
    let answer = serde_json::json!({
        "target": "pkg/b.py:Shop.open", "new": "open_renamed", "family": [],
        "edits": [], "files": [{"path": "pkg/b.py", "places": 2}, {"path": "pkg/c.py", "places": 1}],
        "exports": [], "not_settled": [{"path": "pkg/d.py"}], "mentions": [],
        "files_not_read": [], "read_as_changed": ["pkg/d.py:use"], "written": false
    });
    let ran = Ran {
        code: 3,
        stdout: serde_json::to_vec(&answer).unwrap(),
        stderr: "checks: read back 0.004 s, indexed again 1.812 s\n".into(),
    };
    let mut o = Outcome::of(&pick, &ran);
    assert!(o.would_write());
    assert_eq!(o.places, Some(3));
    assert_eq!(o.lists, Some([1, 0, 0]));
    assert_eq!(o.read_as_changed, ["pkg/d.py:use"]);
    o.tests = Some(Tests::Passed);
    o.unexplained = Some(Ok(vec!["pkg/e.py:other".into()]));
    assert_eq!(
        o.line(),
        "methods\tpkg/b.py:Shop.open\t3\t3\t1\t0\t0\t0.004\t1.812\tpassed\t1\t-"
    );
    assert!(o.file_line().ends_with("\tpkg/e.py:other\t-\t-\t-"));
    o.tests = Some(Tests::Failed);
    o.pytest = Some(("tests/test_a.py::test_b".into(), "E   NameError".into()));
    assert!(
        o.file_line()
            .ends_with("\tpkg/e.py:other\t-\ttests/test_a.py::test_b\tE   NameError")
    );
    assert!(o.line().contains("\tfailed\t"));

    let refused = Ran {
        code: 1,
        stdout: Vec::new(),
        stderr: "leyline: open_renamed is already bound at the top of pkg/b.py\n".into(),
    };
    let o = Outcome::of(&pick, &refused);
    assert!(!o.would_write());
    assert_eq!(
        o.reason.as_deref(),
        Some("… is already bound at the top of …")
    );
    assert_eq!(
        o.line(),
        "methods\tpkg/b.py:Shop.open\t1\t-\t-\t-\t-\t-\t-\t-\t-\t… is already bound at the top of …"
    );

    let mut written = answer.clone();
    written["written"] = Value::Bool(true);
    let run = Ran {
        code: 3,
        stdout: serde_json::to_vec(&written).unwrap(),
        stderr: String::new(),
    };
    assert_eq!(disagreement(&ran, &run), None);
    let other = Ran {
        code: 1,
        stdout: Vec::new(),
        stderr: "leyline: pkg/b.py changed in the working folder after it was read\n".into(),
    };
    assert!(
        disagreement(&ran, &other)
            .unwrap()
            .starts_with("the rename exited 1")
    );
}

#[test]
fn a_command_that_failed_is_no_refusal() {
    let pick = Pick {
        group: Group::Rest,
        address: "pkg/b.py:run".into(),
        own: "run".into(),
    };
    let ran = |code: i32, stderr: &str| Ran {
        code,
        stdout: Vec::new(),
        stderr: stderr.into(),
    };
    let refused = Outcome::of(&pick, &ran(1, "leyline: pkg/b.py:run is a module\n"));
    assert!(refused.refused() && refused.failed.is_none());

    for (code, stderr) in [
        (101, "thread 'main' panicked at src/x.rs:1:1\n"),
        (-1, ""),
        (2, "leyline: no definition matches pkg/b.py:run\n"),
        (1, "indexing...\nsomething went wrong\n"),
    ] {
        let o = Outcome::of(&pick, &ran(code, stderr));
        assert!(!o.would_write() && !o.refused(), "{code} {stderr}");
        let failed = o.failed.as_deref().expect("the command failed");
        assert!(failed.starts_with(&format!("status {code}")), "{failed}");
        assert_eq!(o.reason, None);
        assert!(
            o.line()
                .ends_with(&format!("\tthe command failed: {failed}"))
        );
    }
    let o = Outcome::of(&pick, &ran(101, "thread 'main' panicked at src/x.rs:1:1\n"));
    assert_eq!(
        o.failed.as_deref(),
        Some("status 101: thread 'main' panicked at src/x.rs:1:1")
    );
}

#[test]
fn only_a_path_is_made_absolute() {
    assert_eq!(absolute(OsStr::new("python3")), PathBuf::from("python3"));
    // `/usr/bin/python3`, under the system's root (with its drive, where it has drives).
    let root = std::env::current_dir()
        .unwrap()
        .ancestors()
        .last()
        .unwrap()
        .to_path_buf();
    let usr_bin_python3 = root.join("usr").join("bin").join("python3");
    assert_eq!(absolute(usr_bin_python3.as_os_str()), usr_bin_python3);
    assert_eq!(
        absolute(OsStr::new("venv/bin/python")),
        std::env::current_dir().unwrap().join("venv/bin/python")
    );
}

/// A planted definition with its lines.
fn planted_at(path: &str, name: &str, kind: &str, lines: (u64, u64)) -> Value {
    let mut d = planted(path, name, kind);
    d["start_line"] = lines.0.into();
    d["end_line"] = lines.1.into();
    d
}

#[test]
fn changed_is_read_beyond_the_two_exceptions_of_the_read_back() {
    let defs = serde_json::json!({ "definitions": [
        planted_at("pkg/__init__.py", "", "module", (1, 20)),
        planted_at("pkg/__init__.py", "__all__", "constant", (4, 8)),
        planted_at("pkg/__init__.py", "__all__#2", "constant", (10, 12)),
        planted_at("pkg/__init__.py", "helper", "function", (14, 20)),
        planted_at("pkg/b.py", "", "module", (1, 30)),
        planted_at("pkg/b.py", "Shop", "class", (3, 30)),
    ]});
    let exports = vec![
        ("pkg/__init__.py".to_string(), 5),
        ("pkg/__init__.py".to_string(), 11),
    ];
    let holders = export_holders(&defs, &exports);
    assert_eq!(
        holders.into_iter().collect::<Vec<_>>(),
        ["pkg/__init__.py", "pkg/__init__.py:__all__"]
    );

    let changed = serde_json::json!({ "answer": [
        {"address": "pkg/__init__.py:__all__", "change": "body_changed"},
        {"address": "pkg/__init__.py:__all__#2", "change": "body_changed"},
        {"address": "pkg/b.py:Shop", "change": "references_updated"},
        {"address": "pkg/c.py:use", "change": "body_changed"},
        {"address": "pkg/d.py:other", "change": "body_changed"},
    ]});
    let read_as_changed = vec!["pkg/c.py:use".to_string()];
    assert_eq!(
        beyond_exceptions(&changed, &read_as_changed, &export_holders(&defs, &exports)),
        Ok(vec!["pkg/d.py:other".to_string()])
    );
}

#[test]
fn a_failed_test_run_is_read_for_its_cause() {
    let output = "....F\n\
                  =================================== FAILURES ===================================\n\
                  ___________________________________ test_get ___________________________________\n\
                  \n    def test_get():\n>       assert f()\n\
                  E       NameError: name 'f' is not defined\tsomewhere\n\
                  E       second line\n\
                  =========================== short test summary info ============================\n\
                  FAILED tests/test_api.py::test_get - NameError: name 'f' is not defined\n\
                  !!!!!!!!!!!!!!!!!!!!!!!!!! stopping after 1 failures !!!!!!!!!!!!!!!!!!!!!!!!!!!\n";
    assert_eq!(
        pytest_failure(output),
        (
            "tests/test_api.py::test_get".to_string(),
            "E       NameError: name 'f' is not defined somewhere".to_string()
        )
    );
    let error = "ERROR tests/test_x.py - ImportError: cannot import name 'g'\n";
    assert_eq!(
        pytest_failure(error),
        ("tests/test_x.py".to_string(), "-".to_string())
    );
    assert_eq!(pytest_failure(""), ("-".to_string(), "-".to_string()));
    assert_eq!(
        safe_name("httpx/_client.py:Client.send"),
        "httpx__client.py_Client.send"
    );
}
