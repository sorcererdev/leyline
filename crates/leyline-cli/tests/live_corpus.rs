//! `leyline city --watch` on real repositories: httpx and Django. The answers served
//! must equal `leyline city --json` run on the same folder, and the tests print the
//! figures the design asks for: the time from a save to the answer, the time to the first
//! answer with nothing stored, the answers a burst of saves gives, and the memory the
//! command holds when left running. Every figure is printed beside the machine's load
//! average before and after, as `uptime` gives it; no test asserts on a time.
//!
//! "Save to answer" is the time from the moment the write (the rename, the commit)
//! returns to the moment the stream of events (`/events`) sends a message whose `state`
//! is `following` and whose `number` is higher than the one before the save.
//!
//! Every test is ignored: they need the clones made by `scripts/fetch-corpora.sh`. The
//! corpora are only read: each test makes its own local clone of one (no network) in a
//! temporary directory of the system's, with both stores there, edits only that clone,
//! and the directory is removed when the test ends, also when it fails. The command
//! watching has its own store; `city --json`, which each answer is compared with, has
//! another. Only `live_reach_on_httpx` needs the indexer: with `LEYLINE_SCIP_PYTHON`
//! unset it prints why it skips and returns, and with `LEYLINE_REQUIRE_TOOLS` set it
//! fails instead.
//!
//! Run: `scripts/fetch-corpora.sh && cargo test --release -p sorcerer-leyline --test live_corpus -- --ignored --nocapture`
//! (`LEYLINE_LIVE_MINUTES=60` for an hour of `live_left_running`;
//! `LEYLINE_SCIP_PYTHON=<scip-python>` for `live_reach_on_httpx`)
#![cfg(unix)]

mod common;

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use serde_json::Value;

use common::corpora::corpus;
use common::{Interrupting, NO_INDEXER, Watching, watch_with};

/// How long the first answer may take with nothing stored: Django's takes on the order
/// of 90 seconds in a release build.
const FIRST_PATIENCE: Duration = Duration::from_secs(600);

/// How long the indexer's run for HEAD's commit may take before the reach is in.
const REACH_PATIENCE: Duration = Duration::from_secs(1800);

/// How long a test waits for an answer after a save, or for a message.
const PATIENCE: Duration = Duration::from_secs(30);

/// The pause between two asks of the state.
const PAUSE: Duration = Duration::from_millis(50);

/// How many files the burst writes.
const BURST: usize = 50;

/// How often `live_left_running` edits.
const EVERY: Duration = Duration::from_secs(3);

/// A clone of a corpus made for one test, its two stores and an empty user's folder, all
/// in a temporary directory that is removed when this is dropped.
struct Work {
    repo: PathBuf,
    /// The store of the command watching.
    live: PathBuf,
    /// The store of `city --json`, which the answers are compared with.
    command: PathBuf,
    home: PathBuf,
    /// The `HOME` of every command the test runs, git's included, empty, so that no
    /// configuration or global excludes file of the machine's user applies.
    user: PathBuf,
    _dir: tempfile::TempDir,
}

impl Work {
    /// A local clone of the corpus `name` in a new temporary directory.
    fn of(name: &str) -> Work {
        let dir = tempfile::Builder::new()
            .prefix("leyline-live-corpus-")
            .tempdir()
            .unwrap();
        let root = dir.path().canonicalize().unwrap();
        let repo = root.join("repo");
        let source = corpus(name).canonicalize().unwrap();
        let user = root.join("user");
        std::fs::create_dir_all(user.join("xdg")).unwrap();
        let out = isolated(&mut Command::new("git"), &user)
            .args(["clone", "--quiet"])
            .arg(&source)
            .arg(&repo)
            .output()
            .expect("run git clone");
        assert!(
            out.status.success(),
            "git clone of {name} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let home = root.join("home");
        std::fs::create_dir_all(&home).unwrap();
        Work {
            repo,
            live: root.join("live.db"),
            command: root.join("command.db"),
            home,
            user,
            _dir: dir,
        }
    }

    /// The environment of both commands: the machine's git configuration and user's
    /// folder out of reach ([`isolation`]), the empty `LEYLINE_HOME`, and the indexer
    /// when one is given.
    fn env(&self, indexer: Option<&OsStr>) -> Vec<(&'static str, OsString)> {
        let mut env = isolation(&self.user);
        env.extend([
            ("LEYLINE_HOME", self.home.clone().into()),
            (
                "LEYLINE_SCIP_PYTHON",
                indexer.unwrap_or(NO_INDEXER.as_ref()).into(),
            ),
        ]);
        env
    }

    /// `leyline city --watch <args>` on the clone, with its own store, and when it was
    /// started.
    fn watch(&self, args: &[&str], indexer: Option<&OsStr>) -> (Watching, Instant) {
        let start = Instant::now();
        let w = watch_with(&self.repo, &self.live, args, &self.env(indexer));
        (w, start)
    }

    /// What `leyline city --json <args>` prints for the clone, on the other store; it
    /// must succeed.
    fn city(&self, args: &[&str], indexer: Option<&OsStr>) -> String {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_leyline"));
        for (name, value) in self.env(indexer) {
            cmd.env(name, value);
        }
        let out = cmd
            .arg("-C")
            .arg(&self.repo)
            .arg("--store")
            .arg(&self.command)
            .args(["city", "--json"])
            .args(args)
            .output()
            .expect("run leyline");
        assert!(
            out.status.success(),
            "city --json {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    /// `git <args>` in the clone, which must succeed.
    fn git(&self, args: &[&str]) {
        let out = isolated(Command::new("git").arg("-C").arg(&self.repo), &self.user)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.repo.join(rel)
    }
}

/// The variables that keep the machine's configuration out of reach, as
/// `folder_reach_corpus.rs` does: `HOME` and `XDG_CONFIG_HOME` in the empty folder `user`
/// (so no global excludes file, attribute or line-ending setting applies), and git's
/// global and system configuration.
fn isolation(user: &Path) -> Vec<(&'static str, OsString)> {
    vec![
        ("HOME", user.into()),
        ("XDG_CONFIG_HOME", user.join("xdg").into()),
        ("GIT_CONFIG_GLOBAL", "/dev/null".into()),
        ("GIT_CONFIG_SYSTEM", "/dev/null".into()),
        ("GIT_CONFIG_NOSYSTEM", "1".into()),
    ]
}

/// `cmd` with the machine's configuration out of reach ([`isolation`]).
fn isolated<'a>(cmd: &'a mut Command, user: &Path) -> &'a mut Command {
    for (name, value) in isolation(user) {
        cmd.env(name, value);
    }
    cmd
}

/// The machine's load averages, as `uptime` gives them.
fn load() -> String {
    let out = Command::new("uptime").output().expect("run uptime");
    let text = String::from_utf8_lossy(&out.stdout);
    match text.find("load average") {
        Some(at) => text[at..].trim().to_string(),
        None => text.trim().to_string(),
    }
}

/// The memory the process `pid` holds, in KiB, as `ps` gives it (its resident size).
fn memory(pid: u32) -> u64 {
    let out = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .expect("run ps");
    let text = String::from_utf8_lossy(&out.stdout);
    text.trim()
        .parse()
        .unwrap_or_else(|_| panic!("no size from ps for {pid}: {text:?}"))
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

fn ms(d: Duration) -> u128 {
    d.as_millis()
}

/// `path` with `from` replaced, once, by `to`; `from` must be there.
fn edit(path: &Path, from: &str, to: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.contains(from), "{from:?} is not in {}", path.display());
    std::fs::write(path, text.replacen(from, to, 1)).unwrap();
}

/// The number of the first answer, once it is current, and the time from `start` to
/// then; fails after `FIRST_PATIENCE`, or when the first answer cannot be made.
fn first_answer(w: &Watching, start: Instant) -> (u64, Duration) {
    loop {
        let state = w.state();
        if state["state"] == "following"
            && let Some(number) = state["number"].as_u64()
        {
            return (number, start.elapsed());
        }
        assert_ne!(state["state"], "failed", "{state}");
        assert!(
            start.elapsed() < FIRST_PATIENCE,
            "waited {FIRST_PATIENCE:?} for the first answer; the last state: {state}"
        );
        std::thread::sleep(PAUSE);
    }
}

/// The message of a line the stream sent.
fn message(line: &str) -> Value {
    json_of(line.strip_prefix("data: ").unwrap_or(line).trim_end())
}

/// Does `save` while answer `n` is current and followed, and gives the number of the
/// next answer and the time from the moment `save` returned to the moment the stream
/// said that answer is current. Fails when no answer follows within 30 seconds, or one
/// cannot be made.
fn save_to_answer(w: &Watching, n: u64, save: impl FnOnce()) -> (u64, Duration) {
    let mut events = w.events();
    let first = json_of(&events.next_message());
    assert_eq!(first["state"], "following", "{first}");
    assert_eq!(first["number"], n, "{first}");
    save();
    let saved = Instant::now();
    loop {
        let Some(line) = events.message_within(PATIENCE) else {
            panic!("no answer after {n} within 30 s of the save");
        };
        let said = message(&line);
        assert_ne!(said["state"], "failed", "{said}");
        if said["state"] == "following"
            && let Some(number) = said["number"].as_u64().filter(|&m| m > n)
        {
            return (number, saved.elapsed());
        }
    }
}

/// The current answer is numbered `n` and is what `city --json <args>` prints now: its
/// text.
fn same_as_command(
    w: &Watching,
    work: &Work,
    n: u64,
    args: &[&str],
    indexer: Option<&OsStr>,
) -> String {
    let (number, served) = w.answer();
    assert_eq!(number, n, "the answer moved");
    assert_eq!(served, work.city(args, indexer), "answer {n}");
    served
}

/// The addresses of a description's changes of this kind.
fn changes_of(description: &Value, change: &str) -> Vec<String> {
    description["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| change.is_empty() || c["change"] == change)
        .map(|c| c["address"].as_str().unwrap().to_string())
        .collect()
}

/// The middle value, the least and the most of `times`, in milliseconds.
fn spread(times: &[Duration]) -> (u128, u128, u128) {
    let mut sorted: Vec<u128> = times.iter().map(|&t| ms(t)).collect();
    sorted.sort_unstable();
    (
        sorted[sorted.len() / 2],
        sorted[0],
        sorted[sorted.len() - 1],
    )
}

/// One step of a sequence: `save`, the time to its answer printed and kept in `times`,
/// the answer compared with `city --json`. The new answer's number and text.
fn step(
    w: &Watching,
    work: &Work,
    n: u64,
    what: &str,
    times: &mut Vec<Duration>,
    save: impl FnOnce(),
) -> (u64, Value) {
    let (number, took) = save_to_answer(w, n, save);
    println!("save to answer: {} ms ({what})", ms(took));
    times.push(took);
    let text = same_as_command(w, work, number, &[], None);
    (number, json_of(&text))
}

/// The fixed sequence of judgment 1 on httpx, after answer `n`: a body edited, a
/// definition added, one removed, a file renamed, a commit made. After each, the answer
/// equals `city --json`. The last answer's number.
fn sequence(w: &Watching, work: &Work, mut n: u64, times: &mut Vec<Duration>) -> u64 {
    let utils = work.path("httpx/_utils.py");
    let unquote = "return value[1:-1] if value[0] == value[-1] == '\"' else value";
    let (next, said) = step(w, work, n, "a body edited", times, || {
        edit(
            &utils,
            unquote,
            "return value[1:-1] if value[:1] == value[-1:] == '\"' else value",
        );
    });
    assert!(changes_of(&said, "body_changed").contains(&"httpx/_utils.py:unquote".to_string()));
    n = next;
    let (next, said) = step(w, work, n, "a definition added", times, || {
        let mut text = std::fs::read_to_string(&utils).unwrap();
        text.push_str("\n\ndef added_now(value: str) -> str:\n    return value * 41\n");
        std::fs::write(&utils, text).unwrap();
    });
    assert!(changes_of(&said, "added").contains(&"httpx/_utils.py:added_now".to_string()));
    n = next;
    let gone = "def to_bytes_or_str(value: str, match_type_of: typing.AnyStr) -> typing.AnyStr:\n    return value if isinstance(match_type_of, str) else value.encode()\n\n\n";
    let (next, said) = step(w, work, n, "a definition removed", times, || {
        edit(&utils, gone, "");
    });
    assert!(changes_of(&said, "removed").contains(&"httpx/_utils.py:to_bytes_or_str".to_string()));
    n = next;
    let (next, said) = step(w, work, n, "a file renamed", times, || {
        std::fs::rename(
            work.path("httpx/_status_codes.py"),
            work.path("httpx/_status_names.py"),
        )
        .unwrap();
    });
    assert!(
        changes_of(&said, "")
            .iter()
            .any(|a| a.starts_with("httpx/_status_names.py"))
    );
    n = next;
    work.git(&["add", "-A"]);
    let (next, said) = step(w, work, n, "a commit made", times, || {
        work.git(&[
            "-c",
            "user.name=leyline test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "--quiet",
            "-m",
            "live",
        ]);
    });
    let head = {
        let out = isolated(Command::new("git").arg("-C").arg(&work.repo), &work.user)
            .args(["rev-parse", "HEAD"])
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    assert_eq!(
        said["from"],
        head.as_str(),
        "the answer is from the new commit"
    );
    next
}

/// How many of the burst's functions a description holds as added.
fn burst_held(text: &str) -> usize {
    changes_of(&json_of(text), "added")
        .iter()
        .filter(|a| a.starts_with("httpx/_burst_") && a.contains(".py:burst_"))
        .count()
}

/// Fifty files written one after another as fast as a loop writes them, after answer
/// `before`: every answer's number from `before` to the one that holds all fifty and is
/// followed, each fetched when the stream names it and counted complete when it holds
/// all fifty. Prints the count and the time from the last write to the complete answer,
/// checks that one against `city --json`, and gives its number.
fn burst(w: &Watching, work: &Work, before: u64) -> u64 {
    let mut events = w.events();
    let first = json_of(&events.next_message());
    assert_eq!(first["number"], before, "{first}");
    let start = Instant::now();
    for i in 0..BURST {
        std::fs::write(
            work.path(&format!("httpx/_burst_{i:02}.py")),
            format!("def burst_{i}(n: int) -> int:\n    return n * {i} + 1\n"),
        )
        .unwrap();
    }
    let written = Instant::now();
    // The answers fetched, and how many of the burst's definitions each holds.
    let mut fetched: BTreeMap<u64, usize> = BTreeMap::new();
    let mut last = before;
    // The time from the last write to the message that says the complete answer is
    // current, taken when the message arrives, before any fetch.
    let took = loop {
        let Some(line) = events.message_within(PATIENCE) else {
            panic!("no message within 30 s; fetched {fetched:?}");
        };
        let arrived = written.elapsed();
        let said = message(&line);
        assert_ne!(said["state"], "failed", "{said}");
        if said["number"].as_u64().is_some_and(|m| m > last) {
            let (number, text) = w.answer();
            fetched.insert(number, burst_held(&text));
            last = number;
        }
        if said["state"] == "following"
            && said["number"] == last
            && fetched.get(&last) == Some(&BURST)
        {
            break arrived;
        }
    };
    w.number_stays(last);
    let complete = fetched.values().filter(|&&held| held == BURST).count();
    println!(
        "burst: {BURST} files written in {} ms; {} answers ({}..={last}), {} fetched, {complete} complete; last write to answer: {} ms",
        ms(written - start),
        last - before,
        before + 1,
        fetched.len(),
        ms(took)
    );
    println!("burst answers fetched (number: definitions of the burst held): {fetched:?}");
    same_as_command(w, work, last, &[], None);
    last
}

/// Judgment 1 on httpx: the fixed sequence, each answer equal to `city --json`, and the
/// time from each save to its answer; then a burst of fifty files.
#[test]
#[ignore = "needs target/corpora/httpx (scripts/fetch-corpora.sh)"]
fn live_follows_httpx() {
    println!("load before: {}", load());
    let work = Work::of("httpx");
    let (w, start) = work.watch(&[], None);
    let (n, took) = first_answer(&w, start);
    println!("first answer: {:.1} s (nothing stored)", took.as_secs_f64());
    same_as_command(&w, &work, n, &[], None);
    let mut times = Vec::new();
    let n = sequence(&w, &work, n, &mut times);
    let (middle, least, most) = spread(&times);
    println!("save to answer over the sequence: middle {middle} ms, from {least} to {most} ms");
    burst(&w, &work, n);
    println!("load after: {}", load());
}

/// Judgment 7 on Django: the first answer with nothing stored, then one definition edited
/// five times, each answer equal to `city --json`.
#[test]
#[ignore = "needs target/corpora/django (scripts/fetch-corpora.sh)"]
fn live_times_on_django() {
    println!("load before: {}", load());
    let work = Work::of("django");
    let (w, start) = work.watch(&[], None);
    let (mut n, took) = first_answer(&w, start);
    println!("first answer: {:.1} s (nothing stored)", took.as_secs_f64());
    same_as_command(&w, &work, n, &[], None);
    let text = work.path("django/utils/text.py");
    let mut body = "return re_newlines.sub(\"\\n\", str(text))".to_string();
    let mut times = Vec::new();
    for i in 1..=5 {
        let next = format!("return re_newlines.sub(\"\\n\", str(text)) + \"\" * {i}");
        let (number, took) = save_to_answer(&w, n, || edit(&text, &body, &next));
        println!("save to answer: {} ms (edit {i})", ms(took));
        times.push(took);
        let said = json_of(&same_as_command(&w, &work, number, &[], None));
        assert!(
            changes_of(&said, "body_changed")
                .contains(&"django/utils/text.py:normalize_newlines".to_string())
        );
        (n, body) = (number, next);
    }
    let (middle, least, most) = spread(&times);
    println!("save to answer: middle {middle} ms, from {least} to {most} ms");
    println!("load after: {}", load());
}

/// Judgment 8: on httpx, an edit every 3 seconds for `LEYLINE_LIVE_MINUTES` minutes (2
/// when not set), each answered; the memory the command holds after the first answer
/// and after the last, as `ps` gives it. The last answer equals `city --json`, and the
/// interrupt ends the command with 0 and nothing on stderr. The pause between two edits
/// paces them; no answer is waited for by a fixed time.
#[test]
#[ignore = "needs target/corpora/httpx (scripts/fetch-corpora.sh)"]
fn live_left_running() {
    let minutes: u64 = std::env::var("LEYLINE_LIVE_MINUTES").ok().map_or(2, |m| {
        m.parse().expect("LEYLINE_LIVE_MINUTES: a whole number")
    });
    println!("load before: {}", load());
    let work = Work::of("httpx");
    let (w, start) = work.watch(&[], None);
    let (mut n, _) = first_answer(&w, start);
    let at_start = memory(w.pid());
    println!("memory at the start: {at_start} KiB (after the first answer)");
    let utils = work.path("httpx/_utils.py");
    let mut body = "return value[1:-1] if value[0] == value[-1] == '\"' else value".to_string();
    let mut times = Vec::new();
    let run = Duration::from_secs(minutes * 60);
    let begun = Instant::now();
    while begun.elapsed() < run {
        let edited = Instant::now();
        let next = format!(
            "return (value[1:-1] if value[0] == value[-1] == '\"' else value) + \"\" * {}",
            times.len() + 1
        );
        let (number, took) = save_to_answer(&w, n, || edit(&utils, &body, &next));
        times.push(took);
        (n, body) = (number, next);
        std::thread::sleep(EVERY.saturating_sub(edited.elapsed()));
    }
    let at_end = memory(w.pid());
    println!(
        "memory at the end: {at_end} KiB (after {} edits in {minutes} min)",
        times.len()
    );
    let (middle, least, most) = spread(&times);
    println!("save to answer: middle {middle} ms, from {least} to {most} ms");
    same_as_command(&w, &work, n, &[], None);
    let (code, stderr) = w.interrupt();
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stderr, "");
    println!("load after: {}", load());
}

/// The indexer `LEYLINE_SCIP_PYTHON` names; `None` after saying why the test skips, or
/// a failure when `LEYLINE_REQUIRE_TOOLS` is set.
fn real_indexer(test: &str) -> Option<OsString> {
    let found = std::env::var_os("LEYLINE_SCIP_PYTHON");
    if found.is_none() {
        assert!(
            std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
            "{test} needs LEYLINE_SCIP_PYTHON naming the indexer and LEYLINE_REQUIRE_TOOLS is set"
        );
        eprintln!("{test}: skipped: LEYLINE_SCIP_PYTHON is not set");
    }
    found
}

/// Judgments 1 and 7 with `--deps` and the real indexer, on httpx: the first answer,
/// made while the reach is worked out, equals `city --json`; the one made once the reach
/// is in equals `city --deps --json`, and so does the answer to an edit after it. Stderr
/// holds the indexer's two lines and nothing else.
#[test]
#[ignore = "needs target/corpora/httpx and the indexer LEYLINE_SCIP_PYTHON names"]
fn live_reach_on_httpx() {
    let Some(program) = real_indexer("live_reach_on_httpx") else {
        return;
    };
    let indexer = Some(program.as_os_str());
    println!("load before: {}", load());
    let work = Work::of("httpx");
    let (w, start) = work.watch(&["--deps"], indexer);
    // Should the test fail while the indexer runs, the command is interrupted, which
    // stops the indexer, before it is killed.
    let w = Interrupting::new(w);
    let (n, took) = first_answer(&w, start);
    println!(
        "first answer: {:.1} s (nothing stored, without the reach)",
        took.as_secs_f64()
    );
    let (number, served) = w.answer();
    let state = w.state();
    assert!(
        number == n && state["number"] == n && state["reach"] == "working",
        "the reach came before the answer without it could be read: {state}"
    );
    assert_eq!(served, work.city(&[], None), "the answer without the reach");
    let state = loop {
        let state = w.state();
        if state["state"] == "following" && state["reach"] != "working" {
            break state;
        }
        assert!(
            start.elapsed() < REACH_PATIENCE,
            "waited {REACH_PATIENCE:?} for the reach; the last state: {state}"
        );
        std::thread::sleep(PAUSE);
    };
    assert_eq!(state["reach"], "in", "{state}");
    println!(
        "reach in: {:.1} s after the start",
        start.elapsed().as_secs_f64()
    );
    let n = state["number"].as_u64().unwrap();
    same_as_command(&w, &work, n, &["--deps"], indexer);
    let utils = work.path("httpx/_utils.py");
    let unquote = "return value[1:-1] if value[0] == value[-1] == '\"' else value";
    let (n, took) = save_to_answer(&w, n, || {
        edit(
            &utils,
            unquote,
            "return value[1:-1] if value[:1] == value[-1:] == '\"' else value",
        );
    });
    println!(
        "save to answer: {} ms (a body edited, with the reach)",
        ms(took)
    );
    assert_eq!(w.state()["reach"], "in");
    same_as_command(&w, &work, n, &["--deps"], indexer);
    let (code, stderr) = w.interrupt();
    assert_eq!(code, 0, "{stderr}");
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(lines.len(), 2, "{stderr}");
    assert!(lines[0].starts_with("indexer started: "), "{stderr}");
    assert!(lines[1].starts_with("indexer ended: "), "{stderr}");
    println!("load after: {}", load());
}
