//! `leyline city --watch`: the command keeps running and serves the answer on this
//! machine. Every expected answer is what `leyline city` prints for the same folder.

mod common;

use std::collections::BTreeSet;
use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use common::{
    History, NO_INDEXER, PY_FIRST, PY_GONE, PY_KEEP, PY_NEW, PY_SECOND, RS_ONE, RS_THREE, RS_TWO,
    Reply, Watching, after_progress, history, run_in, run_in_within, watch, watch_with,
};
use serde_json::Value;
use sorcerer_leyline_platform::testing;
use sorcerer_leyline_testkit::StandIn;

/// The most a run that is expected to end at once may take before it fails.
const QUICK: Duration = Duration::from_secs(30);

/// [`history`] with the working folder edited under `src` and under `tests`.
fn edited() -> History {
    let h = history();
    h.write("src/order.py", format!("{PY_FIRST}\n\n{PY_SECOND}"))
        .write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    h
}

/// The three headers every response carries, and no `Access-Control-Allow-Origin`.
fn assert_guarded(reply: &Reply, what: &str) {
    assert_eq!(reply.header("Cache-Control"), Some("no-store"), "{what}");
    assert_eq!(
        reply.header("Referrer-Policy"),
        Some("no-referrer"),
        "{what}"
    );
    assert_eq!(
        reply.header("X-Content-Type-Options"),
        Some("nosniff"),
        "{what}"
    );
    assert_eq!(reply.header("Access-Control-Allow-Origin"), None, "{what}");
}

#[test]
fn the_answer_served_is_the_command_s() {
    let h = edited();
    let w = watch(&h, &[]);
    let state = w.settled(0);
    let (number, served) = w.answer();
    let printed = h.run(&["city", "--json"]).stdout;
    assert_eq!(served, printed);
    assert_eq!(number, 1);
    assert_eq!(state["state"], "following");
    assert_eq!(state["number"], 1);
    assert!(state["made"].as_u64().is_some(), "{state}");
    assert!(state["reach"].is_null(), "{state}");
    assert!(state["reason"].is_null(), "{state}");
    assert!(state["error"].is_null(), "{state}");
    // Nothing written beside the store or in the working tree.
    assert!(!h.store().parent().unwrap().join("city").exists());
    let status = h.r.git(&["status", "--short"]);
    assert_eq!(status.lines().count(), 2, "{status}");
}

#[test]
fn the_state_s_keys_come_in_their_order() {
    let h = edited();
    let w = watch(&h, &[]);
    w.settled(0);
    let line = w.get(&w.with_token("/state"), &[]).text();
    let keys = ["state", "number", "made", "reach", "reason", "error"];
    let mut at = 0;
    for key in keys {
        let found = line[at..]
            .find(&format!("\"{key}\":"))
            .unwrap_or_else(|| panic!("{key} after the others in {line}"));
        at += found;
    }
    assert_eq!(line.matches('\n').count(), 1, "{line}");
    assert!(line.ends_with("}\n"), "{line}");
    // These six, and no other.
    let parsed: serde_json::Value = serde_json::from_str(&line).unwrap();
    let found: BTreeSet<&str> = parsed
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(found, keys.into_iter().collect::<BTreeSet<_>>());
}

#[test]
fn with_a_path_only_what_is_under_it() {
    let h = edited();
    let w = watch(&h, &["src"]);
    w.settled(0);
    let (_, served) = w.answer();
    let under = h.run(&["city", "HEAD", "WORKTREE", "src", "--json"]).stdout;
    let all = h.run(&["city", "--json"]).stdout;
    assert_eq!(served, under);
    assert_ne!(served, all);
}

#[test]
fn the_address_is_on_this_machine_and_carries_a_token() {
    let h = edited();
    let one = watch(&h, &[]);
    let two = watch(&h, &[]);
    for w in [&one, &two] {
        let rest = w.address.strip_prefix("http://127.0.0.1:").unwrap();
        let (port, token) = rest.split_once("/?t=").unwrap();
        assert!(port.parse::<u16>().is_ok_and(|p| p > 0), "{}", w.address);
        assert_eq!(token.len(), 32, "{}", w.address);
        assert!(
            token
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
            "{}",
            w.address
        );
    }
    assert_ne!(one.token, two.token);
    // An answer is made, and the page still carries none: it fetches it.
    one.settled(0);
    let page = one.get(&format!("/?t={}", one.token), &[]);
    assert_eq!(page.status, 200);
    assert_eq!(
        page.header("Content-Type"),
        Some("text/html; charset=utf-8")
    );
    assert_guarded(&page, "the page");
    // The live page: it follows the stream, and holds no description until it fetches one.
    let text = page.text();
    assert_eq!(text, sorcerer_leyline_city::live_page());
    assert!(text.contains("EventSource("), "the page opens no stream");
    let open = "<script type=\"application/json\" id=\"city-description\">\nnull\n</script>";
    assert!(text.contains(open), "the description is null");
    assert!(
        !text.contains("\"version\":"),
        "the page carries a description"
    );
}

#[test]
fn what_does_not_belong_is_refused() {
    let h = edited();
    let w = watch(&h, &[]);
    w.settled(0);
    let port = w.port;
    let state = w.with_token("/state");
    let localhost = format!("localhost:{port}");
    let own_origin = format!("http://127.0.0.1:{port}");
    let mut seen: Vec<(String, Reply)> = Vec::new();
    let mut expect = |what: String, reply: Reply, status: u16| {
        assert_eq!(reply.status, status, "{what}: {}", reply.text());
        seen.push((what, reply));
    };
    expect(
        "Host example.test".into(),
        w.get(&state, &[("Host", "example.test")]),
        403,
    );
    expect(
        "Host localhost".into(),
        w.get(&state, &[("Host", &localhost)]),
        403,
    );
    expect(
        "Origin example.test".into(),
        w.get(&state, &[("Origin", "http://example.test")]),
        403,
    );
    expect(
        "the own Origin".into(),
        w.get(&state, &[("Origin", &own_origin)]),
        200,
    );
    for path in ["/", "/answer", "/state", "/events"] {
        expect(format!("{path} without t"), w.get(path, &[]), 403);
        let wrong = format!("{path}?t={}", "0".repeat(32));
        expect(format!("{path} with a wrong t"), w.get(&wrong, &[]), 403);
    }
    expect("POST".into(), w.request("POST", &state, &[]), 405);
    expect("/other".into(), w.get(&w.with_token("/other"), &[]), 404);
    expect("/state".into(), w.get(&state, &[]), 200);
    for (what, reply) in &seen {
        assert_guarded(reply, what);
    }
}

/// Each case breaks two checks at once and is answered by the one that comes first: the
/// host, the origin, the method, the token, the path. The method's place against each
/// check before it and after it, and the path's after the token, are told apart by the
/// status. The host, the origin and the token all refuse with 403, so the order among
/// those three cannot be told apart by the status alone: the last case breaks all three
/// and says only that one of them refuses.
#[test]
fn the_refusals_come_in_their_order() {
    let h = edited();
    let w = watch(&h, &[]);
    let state = w.with_token("/state");
    let other = w.with_token("/other");
    let bad_host = [("Host", "example.test")];
    let bad_origin = [("Origin", "http://example.test")];
    let cases: Vec<(&str, Reply, u16)> = vec![
        (
            "POST without t: the method before the token",
            w.request("POST", "/state", &[]),
            405,
        ),
        (
            "/other without t: the token before the path",
            w.get("/other", &[]),
            403,
        ),
        (
            "POST with another Host: the host before the method",
            w.request("POST", &state, &bad_host),
            403,
        ),
        (
            "POST with another Origin: the origin before the method",
            w.request("POST", &state, &bad_origin),
            403,
        ),
        (
            "/other with another Host: the host before the path",
            w.get(&other, &bad_host),
            403,
        ),
        (
            "/other with another Origin: the origin before the path",
            w.get(&other, &bad_origin),
            403,
        ),
        (
            "another Host and Origin, no t",
            w.get(
                "/state",
                &[("Host", "example.test"), ("Origin", "http://example.test")],
            ),
            403,
        ),
    ];
    for (what, reply, status) in &cases {
        assert_eq!(reply.status, *status, "{what}");
        assert_guarded(reply, what);
    }
}

/// [`history`] with 20 files of long lines edited: an answer of about 20 MB, more than
/// the buffers of a connection hold.
fn large() -> History {
    let mut h = History::new();
    let file = |op: &str| -> String {
        let long = "abcdefgh".repeat(1000);
        (0..20)
            .map(|i| {
                let lines: String = (0..3)
                    .map(|j| format!("    x{j} = a {op} b + {i} + len('{long}')\n"))
                    .collect();
                format!("def f{i}(a, b):\n{lines}    return x0\n\n\n")
            })
            .collect()
    };
    for k in 0..20 {
        h.write(&format!("big{k}.py"), file("+"));
    }
    h.commit("one");
    for k in 0..20 {
        h.write(&format!("big{k}.py"), file("-"));
    }
    h
}

#[test]
fn a_client_that_does_not_read_holds_no_one_up() {
    let h = large();
    let w = watch(&h, &["--code-limit", "1000000000"]);
    w.settled(0);
    let size = w.answer().1.len();
    assert!(size > 16_000_000, "the answer is only {size} bytes");
    // Asks for the answer, and reads none of it.
    let request = format!(
        "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
        w.with_token("/answer"),
        w.port
    );
    let _held = w.open(&request);
    // The response cannot all be written; another client is still answered.
    assert_eq!(w.state()["number"], 1);
    // The held client does not keep the command from ending: a command held would not
    // end at all, which the interrupt's patience catches.
    let (code, stderr) = w.interrupt();
    assert_eq!(code, 0, "{stderr}");
}

#[test]
fn a_request_behind_a_stream_holds_no_one_up() {
    let h = edited();
    let w = watch(&h, &[]);
    w.settled(0);
    let ask = |path: &str| {
        format!(
            "GET {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\n\r\n",
            w.with_token(path),
            w.port
        )
    };
    // A stream, and a second request on its connection, which waits for the stream.
    let _held = w.open(&format!("{}{}", ask("/events"), ask("/state")));
    assert_eq!(w.state()["number"], 1);
}

#[test]
fn the_events_say_the_state_at_once() {
    let h = edited();
    let w = watch(&h, &[]);
    w.settled(0);
    // So that no reading the first one owes changes the state between the two looks.
    w.at_rest();
    let (head, message) = w.first_event();
    assert_eq!(head.status, 200);
    assert_eq!(head.header("Content-Type"), Some("text/event-stream"));
    assert_guarded(&head, "/events");
    let state = w.get(&w.with_token("/state"), &[]).text();
    assert_eq!(format!("{message}\n"), state);
}

#[test]
fn watch_takes_no_revision_and_writes_no_file() {
    let h = edited();
    let (a, b) = (h.c[0].as_str(), h.c[1].as_str());
    for args in [
        vec!["city", "--watch", "--json"],
        vec!["city", "--watch", "--out", "d"],
        vec!["city", a, b, "--watch"],
        vec!["city", "--port", "1"],
    ] {
        let out = run_in_within(&h.store(), &h.r, &args, 2, QUICK);
        assert!(out.stdout.is_empty(), "{args:?}: {}", out.stdout);
    }
    assert!(!h.r.path().join("d").exists());
}

#[test]
fn a_first_answer_that_cannot_be_made_is_said() {
    let h = edited();
    let w = watch(&h, &["--code-limit", "1"]);
    let state = w.until("a failure", |s| s["state"] == "failed");
    let printed = run_in(&h.store(), &h.r, &["city", "--code-limit", "1"], 1);
    let said = after_progress(&printed);
    let said = said.strip_suffix('\n').unwrap();
    let no_answer = |state: &Value| {
        assert_eq!(state["error"], said, "{state}");
        assert!(state["number"].is_null(), "{state}");
        assert!(state["made"].is_null(), "{state}");
        let answer = w.get(&w.with_token("/answer"), &[]);
        assert_eq!(answer.status, 404);
        assert!(answer.body.is_empty());
    };
    no_answer(&state);
    // Still running: it answers again. Where the first reading watched directories of
    // its own, it owes one more, which fails as the first did; the state is `failed`
    // once that has come and gone ([`Watching::at_rest`]).
    let state = w.at_rest();
    assert_eq!(state["state"], "failed", "{state}");
    no_answer(&state);
}

/// A `PATH` that matches no file is not refused at the start: the address is printed,
/// each answer fails with the message `city` gives for that `PATH`, and an answer is
/// made once a file under it is read.
#[test]
fn a_path_that_matches_nothing_is_answered_once_it_does() {
    let h = history();
    let w = watch(&h, &["src/later"]);
    let state = w.until("a failure", |s| s["state"] == "failed");
    let printed = run_in(
        &h.store(),
        &h.r,
        &["city", "HEAD", "WORKTREE", "src/later"],
        2,
    );
    let said = after_progress(&printed);
    assert_eq!(state["error"], said.strip_suffix('\n').unwrap());
    assert!(state["number"].is_null(), "{state}");
    h.write("src/later/x.py", "def later(n):\n    return n + 7\n");
    let (_, text) = settled_as_command(&h, &w, 0, &["HEAD", "WORKTREE", "src/later"]);
    assert!(changes_of(&json_of(&text), "added").contains(&"src/later/x.py:later"));
}

#[test]
fn a_port_in_use_is_refused() {
    let h = edited();
    let held = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = held.local_addr().unwrap().port().to_string();
    let out = run_in_within(
        &h.store(),
        &h.r,
        &["city", "--watch", "--port", &port],
        1,
        QUICK,
    );
    let prefix = format!("leyline: cannot listen on 127.0.0.1:{port}: ");
    assert!(out.stderr.starts_with(&prefix), "{}", out.stderr);
    assert!(out.stderr.len() > prefix.len() + 1, "{}", out.stderr);
    assert_eq!(out.stderr.lines().count(), 1, "{}", out.stderr);
    assert!(out.stdout.is_empty(), "{}", out.stdout);
}

#[test]
fn outside_a_repository_it_fails_as_city_does() {
    let dir = tempfile::tempdir().unwrap();
    let home = common::empty_home();
    let run = |args: &[&str]| {
        let out = crate::common::leyline_command()
            .env("LEYLINE_HOME", home.path())
            .timeout(QUICK)
            .arg("-C")
            .arg(dir.path())
            .args(args)
            .assert()
            .code(1)
            .get_output()
            .clone();
        (out.stdout, String::from_utf8(out.stderr).unwrap())
    };
    let (_, city) = run(&["city"]);
    let (stdout, watching) = run(&["city", "--watch"]);
    assert_eq!(watching, city);
    assert!(stdout.is_empty());
}

/// A command that did not end would fail the interrupt's patience: how soon it ends is
/// not the property.
#[test]
fn an_interrupt_ends_it() {
    let h = edited();
    let w = watch(&h, &[]);
    w.settled(0);
    let (code, stderr) = w.interrupt();
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stderr, "");
}

/// `leyline -C <dir> --store <store> city --json <args>` as [`watch_with`] runs it,
/// expecting success: stdout.
fn city_at(dir: &Path, store: &Path, args: &[&str]) -> String {
    let home = common::empty_home();
    let out = crate::common::leyline_command()
        .env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env("LEYLINE_HOME", home.path())
        .timeout(QUICK)
        .arg("-C")
        .arg(dir)
        .arg("--store")
        .arg(store)
        .args(["city", "--json"])
        .args(args)
        .assert()
        .success()
        .get_output()
        .clone();
    String::from_utf8(out.stdout).unwrap()
}

/// Once an answer numbered above `after` is current: its number and text, the text
/// checked to be what `city --json <args>` prints then.
fn settled_as_command(h: &History, w: &Watching, after: u64, args: &[&str]) -> (u64, String) {
    settled_as_command_at(h.r.path(), &h.store(), w, after, args)
}

/// [`settled_as_command`] for the command run in `dir` on `store`.
fn settled_as_command_at(
    dir: &Path,
    store: &Path,
    w: &Watching,
    after: u64,
    args: &[&str],
) -> (u64, String) {
    w.settled(after);
    let (number, served) = w.answer();
    assert!(number > after, "{number} after {after}");
    let printed = city_at(dir, store, args);
    assert_eq!(served, printed, "answer {number}");
    (number, served)
}

/// The command at rest ([`Watching::at_rest`]) after answer `n`, before the action a
/// test is about: the number of the current answer, which is `n` or later, the state
/// `following`.
fn rested(w: &Watching, n: u64) -> u64 {
    let state = w.at_rest();
    assert_eq!(state["state"], "following", "{state}");
    let number = state["number"].as_u64().unwrap_or(0);
    assert!(number >= n, "{state}");
    number
}

fn json_of(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// The changes of a description of this kind.
fn changes_of<'a>(description: &'a Value, change: &str) -> Vec<&'a str> {
    description["changes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["change"] == change)
        .map(|i| i["address"].as_str().unwrap())
        .collect()
}

/// Every address the description names among its changes.
fn addresses(description: &Value) -> Vec<&str> {
    description["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["address"].as_str().unwrap())
        .collect()
}

#[test]
fn each_settled_answer_is_the_command_s() {
    let mut h = history();
    let w = watch(&h, &[]);
    let (mut n, _) = settled_as_command(&h, &w, 0, &[]);
    // A body edited.
    let three = RS_THREE.replace("x * x + 5", "x * x + 6");
    h.write("src/lib.rs", format!("{RS_TWO}\n{RS_ONE}\n{three}"));
    (n, _) = settled_as_command(&h, &w, n, &[]);
    // A definition added.
    let added = "def added_now(n):\n    return n * 41 + 2\n";
    h.write(
        "src/order.py",
        format!("{PY_SECOND}\n\n{PY_FIRST}\n\n{added}"),
    );
    let (next, text) = settled_as_command(&h, &w, n, &[]);
    assert!(changes_of(&json_of(&text), "added").contains(&"src/order.py:added_now"));
    n = next;
    // One removed.
    h.write("src/order.py", format!("{PY_SECOND}\n\n{added}"));
    let (next, text) = settled_as_command(&h, &w, n, &[]);
    assert!(changes_of(&json_of(&text), "removed").contains(&"src/order.py:first"));
    n = next;
    // A file renamed.
    std::fs::rename(h.r.path().join("tests/t.py"), h.r.path().join("tests/u.py")).unwrap();
    let (next, text) = settled_as_command(&h, &w, n, &[]);
    assert!(
        addresses(&json_of(&text))
            .iter()
            .any(|a| a.starts_with("tests/u.py"))
    );
    n = next;
    // A commit made: the answer is from it.
    let at = h.commit("three");
    let (_, text) = settled_as_command(&h, &w, n, &[]);
    assert_eq!(json_of(&text)["from"], h.c[at].as_str());
}

#[test]
fn a_burst_gives_few_answers() {
    let h = history();
    let w = watch(&h, &[]);
    let (before, _) = settled_as_command(&h, &w, 0, &[]);
    let start = Instant::now();
    for i in 0..50 {
        h.write(
            &format!("src/burst{i}.py"),
            format!("def burst_{i}(n):\n    return n * {i} + 1\n"),
        );
    }
    // A burst: written well inside the command's ceiling on the quiet time (2 s), which
    // would begin an answer in the middle of writes that took longer. Fifty small files
    // take a few hundredths of a second on a quiet machine.
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    let (after, _) = settled_as_command(&h, &w, before, &[]);
    assert!(after - before <= 2, "{before} then {after}");
}

#[test]
fn a_broken_file_removes_nothing() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    h.write(
        "src/a.py",
        format!("{PY_KEEP}\n\ndef edit_me(a, b):\n    return (a + b\n"),
    );
    let (_, text) = settled_as_command(&h, &w, n, &[]);
    let description = json_of(&text);
    assert_eq!(
        description["held"],
        serde_json::json!(["src/a.py"]),
        "{text}"
    );
    assert_eq!(changes_of(&description, "removed"), Vec::<&str>::new());
}

#[test]
fn a_save_by_rename_is_one_edit() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    let at_head = std::fs::read_to_string(h.r.path().join("src/a.py")).unwrap();
    let saved = at_head.replace("y = x + 1", "y = x + 100");
    assert_ne!(saved, at_head);
    let temporary = h.r.path().join("src/.a.py.swp");
    std::fs::write(&temporary, saved).unwrap();
    std::fs::rename(&temporary, h.r.path().join("src/a.py")).unwrap();
    let (number, text) = settled_as_command(&h, &w, n, &[]);
    assert_eq!(number, n + 1);
    let description = json_of(&text);
    assert_eq!(changes_of(&description, "removed"), Vec::<&str>::new());
    assert_eq!(changes_of(&description, "body_changed"), ["src/a.py:keep"]);
}

#[test]
fn a_new_directory_is_seen() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    h.write("fresh/deeper/made.py", PY_NEW);
    let (_, text) = settled_as_command(&h, &w, n, &[]);
    assert!(changes_of(&json_of(&text), "added").contains(&"fresh/deeper/made.py:brand_new"));
}

#[test]
fn writes_where_the_engine_does_not_look_give_no_answer() {
    let mut h = history();
    h.write(".gitignore", "build/\n");
    h.commit("ignore the build");
    h.write("build/first.py", PY_KEEP);
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    for i in 0..200 {
        h.write(&format!("build/out{i}.py"), format!("x = {i}\n"));
        if i == 100 {
            h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
        }
    }
    let (n, _) = settled_as_command(&h, &w, n, &[]);
    let n = rested(&w, n);
    for i in 0..200 {
        h.write(&format!("build/more{i}.py"), format!("y = {i}\n"));
    }
    w.stays(n);
}

#[test]
fn an_edit_to_an_ignore_file_is_a_change() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    h.write("src/extra.py", PY_NEW);
    let (n, text) = settled_as_command(&h, &w, n, &[]);
    assert!(addresses(&json_of(&text)).contains(&"src/extra.py:brand_new"));
    h.write(".gitignore", "src/extra.py\n");
    let (_, text) = settled_as_command(&h, &w, n, &[]);
    let description = json_of(&text);
    assert!(
        !addresses(&description)
            .iter()
            .any(|a| a.starts_with("src/extra.py")),
        "{text}"
    );
}

#[test]
fn a_failed_answer_keeps_the_last() {
    let h = history();
    let limit = ["--code-limit", "5000"];
    let w = watch(&h, &limit);
    let (n, _) = settled_as_command(&h, &w, 0, &limit);
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    let (small, small_text) = settled_as_command(&h, &w, n, &limit);
    let lines: String = (0..400).map(|i| format!("    x{i} = a + {i}\n")).collect();
    h.write("src/big.py", format!("def big(a):\n{lines}    return x0\n"));
    let state = w.until("a failure", |s| s["state"] == "failed");
    let printed = run_in(&h.store(), &h.r, &["city", "--code-limit", "5000"], 1);
    let said = after_progress(&printed);
    assert_eq!(state["error"], said.strip_suffix('\n').unwrap());
    assert_eq!(state["number"], small, "{state}");
    assert_eq!(w.answer(), (small, small_text));
    let lines: String = (0..4).map(|i| format!("    x{i} = a + {i}\n")).collect();
    h.write("src/big.py", format!("def big(a):\n{lines}    return x0\n"));
    let (_, _) = settled_as_command(&h, &w, small, &limit);
    assert_eq!(w.state()["state"], "following");
    assert!(w.state()["error"].is_null());
}

#[test]
fn a_checkout_and_a_commit_in_a_linked_worktree_are_seen() {
    let h = history();
    let place = tempfile::tempdir().unwrap();
    let wt = place.path().join("wt");
    let wt_arg = wt.to_str().unwrap();
    h.r.git(&["worktree", "add", "--quiet", "-b", "side", wt_arg]);
    let store = h.store();
    let w = watch_with(&wt, &store, &[], &[]);
    let (n, _) = settled_as_command_at(&wt, &store, &w, 0, &[]);
    let head = || h.r.git(&["-C", wt_arg, "rev-parse", "HEAD"]);
    let commit = |message: &str| {
        h.r.git(&["-C", wt_arg, "commit", "--quiet", "-am", message]);
        head()
    };
    // A commit there.
    std::fs::write(wt.join("tests/t.py"), format!("{PY_KEEP}\n\n{PY_GONE}")).unwrap();
    let made = commit("three");
    let (n, text) = settled_as_command_at(&wt, &store, &w, n, &[]);
    assert_eq!(json_of(&text)["from"], made.as_str());
    // One after the refs are packed.
    h.r.git(&["pack-refs", "--all"]);
    std::fs::write(wt.join("tests/t.py"), PY_KEEP).unwrap();
    let made = commit("four");
    let (n, text) = settled_as_command_at(&wt, &store, &w, n, &[]);
    assert_eq!(json_of(&text)["from"], made.as_str());
    // A checkout.
    h.r.git(&["-C", wt_arg, "checkout", "--quiet", "--detach", &h.c[0]]);
    let (_, text) = settled_as_command_at(&wt, &store, &w, n, &[]);
    assert_eq!(json_of(&text)["from"], h.c[0].as_str());
}

#[test]
fn staging_is_not_a_change() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    let (n, _) = settled_as_command(&h, &w, n, &[]);
    let n = rested(&w, n);
    h.r.git(&["add", "tests/t.py"]);
    w.stays(n);
}

#[test]
fn an_empty_repository_is_answered_once_it_has_a_commit() {
    let mut h = History::new();
    let w = watch(&h, &[]);
    w.until("a failure", |s| s["state"] == "failed");
    h.write("a.py", PY_KEEP);
    h.commit("one");
    settled_as_command(&h, &w, 0, &[]);
}

#[test]
fn streams_come_and_go() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    let n = rested(&w, n);
    for _ in 0..20 {
        drop(w.events());
    }
    let mut kept = w.events();
    kept.next_message();
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    let message = loop {
        let message = kept.next_message();
        let state = json_of(&message);
        if state["state"] == "following" && state["number"].as_u64().is_some_and(|m| m > n) {
            break message;
        }
    };
    let (m, _) = settled_as_command(&h, &w, n, &[]);
    assert_eq!(json_of(&message)["number"], m);
    assert_eq!(
        format!("{message}\n"),
        w.get(&w.with_token("/state"), &[]).text()
    );
}

/// The store in the working folder: its files, written by an answer of the command
/// itself and by `city --json` run on the same store, are dropped. Were they heard, a
/// reading would follow them, and the stream would say it within the second.
///
/// The store's directory, `data`, is made by the first answer, after its walk: the
/// reading that first walks it owes one more ([`Watching::at_rest`]), which may follow
/// the second answer. So the command is first at rest; then two things are checked, each
/// the only thing that can make the stream say anything in the second watched:
///
/// - an answer's own writes. A file is edited and the answer it brings, which writes the
///   store, is watched for a second at once, with nothing run between. After a rest
///   nothing is owed: no directory is new to the watch, and no reading is running when
///   the edit lands. Were the answer's own writes heard, the reading they bring would say
///   `working` within that second.
/// - another command's writes: `city --json` opens and closes the store, and nothing
///   follows.
#[test]
fn the_engine_s_own_writes_give_no_answer() {
    let h = history();
    let store = h.r.path().join("data").join("s.db");
    let w = watch_with(h.r.path(), &store, &[], &[]);
    let (n, _) = settled_as_command_at(h.r.path(), &store, &w, 0, &[]);
    // A second answer, the store open and closed again in its directory.
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    let (n, _) = settled_as_command_at(h.r.path(), &store, &w, n, &[]);
    let n = rested(&w, n);
    // An answer, and its own writes to the store: nothing follows.
    h.write("tests/t.py", PY_KEEP);
    w.settled(n);
    w.stays(n + 1);
    // The store opened and closed again by another command: nothing follows.
    city_at(h.r.path(), &store, &[]);
    w.stays(n + 1);
}

/// How long the program that saves a file holds it open after writing it, tied to the
/// live command's quiet time (`QUIET`, 200 ms, in `src/live/follow.rs`): more than it, so
/// that a reading begun a quiet time after the write meets the file held, and less than
/// twice it, so that the file is free when it is read again one quiet time later.
const HELD_FOR_MS: u64 = 300;

/// A file another program holds open for writing while it saves it, past the quiet time:
/// where the system lets that program refuse it to others, the reading is made again
/// after the quiet time and is no failure. Nothing says the state `failed` meanwhile, and
/// the answer that follows is what `city --json` prints once the file is saved.
///
/// This proves the rule only where the system refuses the read, and only as timing falls;
/// where a held file is read as any other, it proves that a save is answered. The rule
/// itself is proved without timing in the live module's `follow` tests.
#[test]
fn a_file_held_open_while_it_is_saved_is_read_again_and_is_no_error() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    let mut events = w.events();
    assert_eq!(json_of(&events.next_message())["number"], n);
    let saver = StandIn::new(h.tools(), "saver")
        .save_holding(
            &h.r.path().join("tests/t.py"),
            &format!("{PY_KEEP}\n\n{PY_GONE}"),
            HELD_FOR_MS,
        )
        .write();
    let saved = std::process::Command::new(&saver)
        .current_dir(h.r.path())
        .stdin(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(saved.success(), "{saved}");
    loop {
        let message = json_of(&events.next_message());
        assert_ne!(message["state"], "failed", "{message}");
        if message["state"] == "following" && message["number"].as_u64().is_some_and(|m| m > n) {
            break;
        }
    }
    let (_, text) = settled_as_command(&h, &w, n, &[]);
    assert!(
        addresses(&json_of(&text)).contains(&"tests/t.py:gone"),
        "{text}"
    );
}

/// Stamps the store at `store` with the schema version before this one, as a store an
/// older `leyline` left: the next to open it deletes it and makes it again. The store must
/// be closed, its log empty, so that its header says its version.
fn make_stale(store: &Path) {
    use std::io::{Seek, SeekFrom};
    let stale = sorcerer_leyline_store::SCHEMA_VERSION - 1;
    let mut file = std::fs::OpenOptions::new().write(true).open(store).unwrap();
    // `user_version`: four bytes, big-endian, at 60 in SQLite's header.
    file.seek(SeekFrom::Start(60)).unwrap();
    file.write_all(&stale.to_be_bytes()).unwrap();
    drop(file);
    assert_eq!(
        sorcerer_leyline_store::SqliteStore::probe(store),
        sorcerer_leyline_store::StoreState::Schema(stale)
    );
}

/// Whether the store at `store` is of this schema version.
fn is_current(store: &Path) -> bool {
    sorcerer_leyline_store::SqliteStore::probe(store)
        == sorcerer_leyline_store::StoreState::Schema(sorcerer_leyline_store::SCHEMA_VERSION)
}

/// The store is made again while the command runs: first by another command on the same
/// store, then by the command's own next answer. Neither is refused, so the command holds
/// the store open only while it makes an answer; and each answer is what `city --json`
/// prints.
#[test]
fn a_store_made_again_while_the_command_runs_is_followed() {
    let h = history();
    let store = h.store();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    // By another command.
    make_stale(&store);
    let (_, served) = w.answer();
    assert_eq!(served, city_at(h.r.path(), &store, &[]));
    assert!(is_current(&store));
    // By the command's own next answer.
    make_stale(&store);
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    w.settled(n);
    assert!(
        is_current(&store),
        "the answer did not make the store again"
    );
    settled_as_command(&h, &w, n, &[]);
}

/// A soft limit of 256 open files, the usual one in a terminal, with sixty directories:
/// more than the few places some backends can watch apart. Every directory is followed,
/// and no watch fails.
#[test]
fn many_directories_are_followed_with_few_open_files() {
    let mut h = History::new();
    let body = |i: usize, k: usize| format!("def f{i}(a):\n    return a * {k} + {i}\n");
    for i in 0..60 {
        h.write(&format!("d{i:02}/m.py"), body(i, 2));
    }
    h.commit("sixty");
    let Some(w) = common::watch_with_open_files(&h, &[], 256) else {
        testing::cannot_here(
            "many_directories_are_followed_with_few_open_files",
            "a process has no limit on open files to lower",
        );
        return;
    };
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    // The last directory in the walk's order, then the first.
    h.write("d59/m.py", body(59, 3));
    let (n, _) = settled_as_command(&h, &w, n, &[]);
    h.write("d00/m.py", body(0, 3));
    settled_as_command(&h, &w, n, &[]);
    let (code, stderr) = w.interrupt();
    assert_eq!(code, 0, "{stderr}");
    assert!(!stderr.contains("cannot watch"), "{stderr}");
}

#[test]
fn a_directory_made_again_is_followed() {
    let mut h = history();
    h.write("src/pkg/p.py", PY_KEEP);
    h.commit("a package");
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    // Removed and made again before the next reading.
    std::fs::remove_dir_all(h.r.path().join("src/pkg")).unwrap();
    h.write("src/pkg/p.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    let (n, _) = settled_as_command(&h, &w, n, &[]);
    // An edit in the directory made again.
    h.write("src/pkg/p.py", format!("{PY_KEEP}\n\n{PY_NEW}"));
    let (_, text) = settled_as_command(&h, &w, n, &[]);
    assert!(addresses(&json_of(&text)).contains(&"src/pkg/p.py:brand_new"));
}

#[test]
fn a_directory_moved_away_and_made_again_is_followed() {
    let mut h = history();
    h.write("src/pkg/p.py", PY_KEEP);
    h.commit("a package");
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    // Moved away and made again before the next reading.
    std::fs::rename(h.r.path().join("src/pkg"), h.r.path().join("src/old")).unwrap();
    h.write("src/pkg/p.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    let (n, _) = settled_as_command(&h, &w, n, &[]);
    // An edit in the directory made again.
    h.write("src/pkg/p.py", format!("{PY_KEEP}\n\n{PY_NEW}"));
    let (_, text) = settled_as_command(&h, &w, n, &[]);
    assert!(addresses(&json_of(&text)).contains(&"src/pkg/p.py:brand_new"));
}

#[test]
fn a_new_link_is_a_change() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    if let Err(e) = testing::link_to(Path::new("a.py"), &h.r.path().join("src/link.py")) {
        testing::not_run(
            "a_new_link_is_a_change",
            &format!("a symbolic link cannot be made: {e}"),
        );
        return;
    }
    settled_as_command(&h, &w, n, &[]);
}

#[test]
fn a_committed_file_under_an_ignored_directory_is_followed() {
    let mut h = history();
    h.write(".gitignore", "build/\n");
    h.write("build/kept.py", PY_KEEP);
    h.r.git(&["add", "-A"]);
    h.r.git(&["add", "-f", "build/kept.py"]);
    let at = h.r.commit_index("a file kept under build");
    h.record(at);
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    h.write("build/kept.py", format!("{PY_KEEP}\n\n{PY_NEW}"));
    let (n, text) = settled_as_command(&h, &w, n, &[]);
    assert!(addresses(&json_of(&text)).contains(&"build/kept.py:brand_new"));
    // Beside it, a file git ignores: the directory is watched, so the write is heard,
    // and the answer it would make is the current one.
    h.write("build/loose.py", PY_GONE);
    w.number_stays(n);
}

#[test]
fn the_engine_s_own_ignore_file_is_a_change() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    h.write("src/extra.py", PY_NEW);
    let (n, text) = settled_as_command(&h, &w, n, &[]);
    assert!(addresses(&json_of(&text)).contains(&"src/extra.py:brand_new"));
    // Its directory made after the start.
    h.write(".leyline/ignore", "src/extra.py\n");
    let (_, text) = settled_as_command(&h, &w, n, &[]);
    assert!(
        !addresses(&json_of(&text))
            .iter()
            .any(|a| a.starts_with("src/extra.py")),
        "{text}"
    );
}

/// A file that cannot be read fails the reading, whatever the machine's speed. It is
/// made, unreadable from the first, in a new directory that no reading has walked; once
/// it is gone, the answer follows again. The file is written and closed to reading
/// beside the repository, then moved in: no reading can find it readable.
#[test]
fn a_reading_that_failed_leaves_it_listening() {
    let h = history();
    let w = watch(&h, &[]);
    assert_eq!(w.settled(0)["number"], 1);
    let beside = tempfile::tempdir_in(h.r.path().parent().unwrap()).unwrap();
    let made = beside.path().join("locked.py");
    std::fs::write(&made, b"def locked():\n    return 1\n").unwrap();
    testing::set_mode(&made, 0o000).unwrap();
    if testing::mode_of(&made).unwrap().is_none() {
        testing::cannot_here(
            "a_reading_that_failed_leaves_it_listening",
            "files have no mode, so a file cannot be closed to reading by its mode",
        );
        return;
    }
    let deep = h.r.path().join("src/deep");
    std::fs::create_dir(&deep).unwrap();
    std::fs::rename(&made, deep.join("locked.py")).unwrap();
    if std::fs::File::open(deep.join("locked.py")).is_ok() {
        testing::not_run(
            "a_reading_that_failed_leaves_it_listening",
            "the process is the superuser, for whom a mode stops no one",
        );
        return;
    }
    let failed = w.until("a failure", |s| s["state"] == "failed");
    assert!(
        failed["error"]
            .as_str()
            .unwrap()
            .contains("cannot read src/deep/locked.py"),
        "{failed}"
    );
    h.remove("src/deep/locked.py");
    let state = w.until("following again", |s| s["state"] == "following");
    assert_eq!(state["number"], 1, "{state}");
    let (_, served) = w.answer();
    assert_eq!(served, city_at(h.r.path(), &h.store(), &[]));
}

#[test]
fn a_working_directory_named_in_other_letter_case_is_followed() {
    let h = history();
    let path = h.r.path();
    let last = path.file_name().unwrap().to_str().unwrap();
    let other = path.with_file_name(last.to_uppercase());
    if last == last.to_uppercase() || !other.exists() {
        testing::cannot_here(
            "a_working_directory_named_in_other_letter_case_is_followed",
            &format!(
                "the file system keeps names apart by letter case, or the folder's name has \
                 no lower-case letter: {} is not there",
                other.display()
            ),
        );
        return;
    }
    let store = h.store();
    let w = watch_with(&other, &store, &[], &[]);
    let (n, _) = settled_as_command_at(&other, &store, &w, 0, &[]);
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    settled_as_command_at(&other, &store, &w, n, &[]);
}

/// A line appended to a file every 50 milliseconds, on a thread of the test, until it
/// is dropped: also when the test fails.
struct Noise {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Noise {
    fn at(path: PathBuf) -> Noise {
        let stop = Arc::new(AtomicBool::new(false));
        let thread = {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || {
                let mut line = 0u64;
                while !stop.load(Ordering::SeqCst) {
                    let mut file = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&path)
                        .unwrap();
                    writeln!(file, "line {line}").unwrap();
                    line += 1;
                    drop(file);
                    std::thread::sleep(Duration::from_millis(50));
                }
            })
        };
        Noise {
            stop,
            thread: Some(thread),
        }
    }
}

impl Drop for Noise {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// [`history`] with `noise.log`, at the root, ignored.
fn noisy() -> History {
    let mut h = history();
    h.write(".gitignore", "noise.log\n");
    h.commit("ignore the noise");
    h
}

/// An ignored file at the root written without pause, as a log is: an edit is answered
/// all the same, by the ceiling on the quiet time.
#[test]
fn a_file_written_without_pause_holds_no_answer_back() {
    let h = noisy();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    let _noise = Noise::at(h.r.path().join("noise.log"));
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    settled_as_command(&h, &w, n, &[]);
}

/// The same file written without pause and nothing else: the folder is read again at
/// each ceiling, and finding nothing new, makes no answer. Watched over more than two
/// ceilings of 2 seconds.
#[test]
fn a_file_written_without_pause_makes_no_answer_of_its_own() {
    let h = noisy();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    let _noise = Noise::at(h.r.path().join("noise.log"));
    let mut events = w.events();
    let first = json_of(&events.next_message());
    assert_eq!(first["number"], n, "{first}");
    let watched = Duration::from_secs(5);
    let start = Instant::now();
    let mut readings = 0;
    while let Some(line) = events.message_within(watched.saturating_sub(start.elapsed())) {
        let message = json_of(line.strip_prefix("data: ").unwrap().trim_end());
        assert_eq!(message["number"], n, "the number moved: {message}");
        readings += 1;
    }
    assert!(readings > 0, "the folder was never read again");
    assert_eq!(w.state()["number"], n);
}

/// Stderr closed by the reader, as `city --watch 2>&1 | head -1` does: an answer that
/// fails is still said on the page, and the answers go on.
#[test]
fn a_closed_stderr_ends_no_answer() {
    let h = history();
    let path = ["HEAD", "WORKTREE", "src/later"];
    let w = common::watch_stderr_closed(&h, &path[2..]);
    let mut events = w.events();
    let failed = |events: &mut common::Events| loop {
        let message = json_of(&events.next_message());
        if message["state"] == "failed" {
            return message;
        }
    };
    failed(&mut events);
    // At rest, so that the failure awaited next is the edit's and not that of a reading
    // the first one owes ([`Watching::at_rest`]); on a stream opened then.
    let state = w.at_rest();
    assert_eq!(state["state"], "failed", "{state}");
    let mut events = w.events();
    let first = json_of(&events.next_message());
    assert_eq!(first["state"], "failed", "{first}");
    // Another answer that fails, its message written to the closed stderr.
    h.write("src/other.py", PY_NEW);
    failed(&mut events);
    assert_eq!(w.state()["state"], "failed");
    h.write("src/later/x.py", "def later(n):\n    return n + 7\n");
    settled_as_command(&h, &w, 0, &path);
}

/// The policy of the page: its own script, style and connections, and nothing else.
const POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; \
                      style-src 'unsafe-inline'; connect-src 'self'; \
                      frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

#[test]
fn only_the_page_carries_a_content_security_policy() {
    let h = edited();
    let w = watch(&h, &[]);
    w.settled(0);
    let page = w.get(&w.with_token("/"), &[]);
    assert_eq!(page.status, 200);
    assert_eq!(page.header("Content-Security-Policy"), Some(POLICY));
    assert_guarded(&page, "the page");
    let (events, _) = w.first_event();
    for (what, reply) in [
        ("/answer", w.get(&w.with_token("/answer"), &[])),
        ("/state", w.get(&w.with_token("/state"), &[])),
        ("/events", events),
        ("a refusal", w.get("/", &[])),
    ] {
        assert_eq!(reply.header("Content-Security-Policy"), None, "{what}");
    }
}

/// The host and the origin are compared exactly, byte for byte: each case and the
/// status it is given.
#[test]
fn the_host_and_the_origin_are_compared_exactly() {
    let h = edited();
    let w = watch(&h, &[]);
    let (port, state) = (w.port, w.with_token("/state"));
    let other = if port == u16::MAX { port - 1 } else { port + 1 };
    let cases: Vec<(&str, (&str, String), u16)> = vec![
        (
            "Host with another port",
            ("Host", format!("127.0.0.1:{other}")),
            403,
        ),
        ("Host without a port", ("Host", "127.0.0.1".into()), 403),
        (
            "Host with a trailing dot",
            ("Host", format!("127.0.0.1.:{port}")),
            403,
        ),
        (
            "Host in capitals",
            ("Host", format!("LOCALHOST:{port}")),
            403,
        ),
        ("Host localhost", ("Host", "localhost".into()), 403),
        (
            "Host localhost with the port",
            ("Host", format!("localhost:{port}")),
            403,
        ),
        ("Host [::1]", ("Host", format!("[::1]:{port}")), 403),
        (
            "the name Host in capitals",
            ("HOST", format!("127.0.0.1:{port}")),
            200,
        ),
        (
            "Origin with another port",
            ("Origin", format!("http://127.0.0.1:{other}")),
            403,
        ),
        ("Origin null", ("Origin", "null".into()), 403),
        (
            "Origin https",
            ("Origin", format!("https://127.0.0.1:{port}")),
            403,
        ),
    ];
    for (what, (name, value), status) in &cases {
        let reply = w.get(&state, &[(name, value.as_str())]);
        assert_eq!(reply.status, *status, "{what}: {}", reply.text());
        assert_guarded(&reply, what);
    }
    let without = w.raw(&format!(
        "GET {state} HTTP/1.1\r\nConnection: close\r\n\r\n"
    ));
    assert_eq!(without.status, 403, "no Host: {}", without.text());
}

/// With `--deps`: the answers without the reach come first, the indexer runs beside
/// them, and the answers carry the reach once it is in for HEAD's commit.
mod reach {
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use serde_json::Value;
    use sorcerer_leyline_deps::testing::{At, FakeIndex};
    use sorcerer_leyline_platform::testing::{cannot_here, is_running};
    use sorcerer_leyline_testkit::StandIn;

    use super::{city_at, common, json_of, rested};
    use common::{
        History, Interrupting, Watching, after_progress, run_in_env, watch_env, watch_with,
    };

    const A: &str = "def f():\n    return 1\n";
    const A_EDITED: &str = "def f():\n    y = 3\n    return 1 + y\n";
    const A_AGAIN: &str = "def f():\n    y = 4\n    return 2 + y\n";
    const B: &str = "from a import f\n\n\ndef g():\n    return f()\n";
    const B_EDITED: &str = "from a import f\n\n\ndef g():\n    return f() + 1\n";
    const C: &str = "from b import g\n\n\ndef h():\n    return g()\n";

    /// How long a test asks again before it fails with what it last saw.
    const PATIENCE: Duration = Duration::from_secs(30);

    fn python() -> &'static sorcerer_leyline_lang::Language {
        sorcerer_leyline_lang::by_name("python").expect("python is registered")
    }

    /// The index of the package with `a` as `a.py`: `g`'s `f` refers to `a.py:f` and
    /// `h`'s `g` to `b.py:g`.
    fn index(a: &str) -> Vec<u8> {
        FakeIndex::new(python(), &[("a.py", a), ("b.py", B), ("c.py", C)])
            .refer(At("b.py", "f", 2), "a.py:f")
            .refer(At("c.py", "g", 2), "b.py:g")
            .scip()
    }

    /// Commits the package with `a` as `a.py`, its tree indexed under `key`, one of
    /// those [`package`] gives the stand-ins.
    fn commit(h: &mut History, key: &str, a: &str) {
        h.write("a.py", a)
            .write("b.py", B)
            .write("c.py", C)
            .write(".fake-index.pyi", format!("{key}\n"));
        h.commit(key);
    }

    /// The package at one commit, `f`'s body edited in the folder, and the path of the
    /// stand-in that waits for `go`, as the testkit wrote it (with the system's extension
    /// for a program). The fake indexer and the stand-in that waits are written once,
    /// here, with the index under `one` and, with `f` as in `A_AGAIN`, under `two`: a
    /// stand-in is never written again while it may run.
    fn package() -> (History, PathBuf) {
        let mut h = History::new();
        let indexes = [("one", index(A)), ("two", index(A_AGAIN))];
        sorcerer_leyline_testkit::fake_indexer(h.tools(), &indexes);
        let waiting = sorcerer_leyline_testkit::waiting_indexer(h.tools(), &indexes);
        commit(&mut h, "one", A);
        h.write("a.py", A_EDITED);
        (h, waiting)
    }

    /// The variables that make `program` the indexer found, with `h`'s helper.
    fn indexer(h: &History, program: &Path) -> Vec<(&'static str, OsString)> {
        vec![
            ("LEYLINE_SCIP_PYTHON", program.as_os_str().to_owned()),
            ("LEYLINE_NODE", h.node().as_os_str().to_owned()),
        ]
    }

    /// `leyline city --deps --json` with `program` the indexer: stdout.
    fn city_deps(h: &History, program: &Path) -> String {
        h.run_with(program, &["city", "--deps", "--json"], 0).stdout
    }

    /// Lets the stand-in that waits end its run.
    fn go(h: &History) {
        std::fs::write(h.tools().join("go"), "").unwrap();
    }

    /// The id of the stand-in's process, once it has begun a run.
    fn pid_once_running(h: &History) -> u32 {
        let pid = h.tools().join("pid");
        until("the indexer to begin", || pid.exists());
        std::fs::read_to_string(pid)
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }

    /// Asks again until `holds`; fails, saying `what`, after 30 seconds.
    fn until(what: &str, holds: impl Fn() -> bool) {
        let start = Instant::now();
        while !holds() {
            assert!(start.elapsed() < PATIENCE, "waited 30 s for {what}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The state once an answer numbered above `after` is current, the reach still
    /// being worked out.
    fn following_without(w: &Watching, after: u64) -> Value {
        let state = w.until(&format!("an answer after {after}"), |s| {
            s["state"] == "following" && s["number"].as_u64().is_some_and(|n| n > after)
        });
        assert_eq!(state["reach"], "working", "{state}");
        assert_eq!(state["reason"], Value::Null, "{state}");
        state
    }

    /// The text of the first answer numbered above `after` that stands on `commit`, once
    /// it is current and the state is `following`.
    fn answer_at(w: &Watching, commit: &str, after: u64) -> String {
        let start = Instant::now();
        loop {
            let state = w.state();
            if state["state"] == "following" && state["number"].as_u64().is_some_and(|n| n > after)
            {
                let (_, served) = w.answer();
                if json_of(&served)["base"] == commit {
                    return served;
                }
            }
            assert!(
                start.elapsed() < PATIENCE,
                "waited 30 s for an answer on {commit}; the last state: {state}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn the_answer_comes_first_and_the_reach_after() {
        let (h, program) = package();
        let w = watch_env(&h, &["--deps"], &indexer(&h, &program));
        let state = following_without(&w, 0);
        let (n, served) = w.answer();
        assert_eq!(state["number"], n);
        assert_eq!(served, city_at(h.r.path(), &h.store(), &[]));
        pid_once_running(&h);
        // An edit while the indexer runs is answered, still without the reach.
        h.write("b.py", B_EDITED);
        let state = following_without(&w, n);
        let (n, served) = w.answer();
        assert_eq!(state["number"], n);
        assert_eq!(served, city_at(h.r.path(), &h.store(), &[]));
        go(&h);
        let state = w.settled(n);
        assert_eq!(state["reach"], "in", "{state}");
        let (_, served) = w.answer();
        assert_eq!(served, city_deps(&h, &program));
        assert!(!json_of(&served)["reach"].is_null(), "{served}");
        assert_eq!(h.fake_runs(), 1);
    }

    #[test]
    fn a_reach_that_cannot_be_had_is_said_and_tried_at_the_next_commit() {
        let (mut h, _) = package();
        let failing = h.failing("cannot read the project");
        // What `city --deps` says, on a dependency file of its own, which remembers
        // the failure apart.
        let elsewhere = tempfile::tempdir().unwrap();
        let said = run_in_env(
            &elsewhere.path().join("s.db"),
            &h.r,
            &["city", "--deps"],
            1,
            &indexer(&h, &failing),
        );
        let first = after_progress(&said).lines().next().unwrap().to_string();
        let reason = first
            .strip_prefix("leyline: ")
            .unwrap_or(&first)
            .to_string();
        let w = watch_env(&h, &["--deps"], &indexer(&h, &failing));
        let state = w.settled(0);
        assert_eq!(state["reach"], "failed", "{state}");
        assert_eq!(state["reason"], reason.as_str(), "{state}");
        let (n, served) = w.answer();
        assert_eq!(served, city_at(h.r.path(), &h.store(), &[]));
        // An edit is answered without the reach, and the indexer is not run again.
        let runs = h.fake_runs();
        h.write("b.py", B_EDITED);
        let state = w.settled(n);
        assert_eq!(state["reach"], "failed", "{state}");
        let (n, served) = w.answer();
        assert_eq!(served, city_at(h.r.path(), &h.store(), &[]));
        assert_eq!(h.fake_runs(), runs);
        // After a commit it is run again, for the new one.
        h.write("a.py", A_AGAIN);
        let two = h.commit("two");
        until("the indexer to run again", || h.fake_runs() > runs);
        let served = answer_at(&w, &h.c[two], n);
        let state = w.until("the reach failed at the new commit", |s| {
            s["state"] == "following" && s["reach"] == "failed"
        });
        assert!(state["reason"].as_str().is_some(), "{state}");
        assert_eq!(served, city_at(h.r.path(), &h.store(), &[]));
        assert_eq!(w.answer().1, served);
    }

    #[test]
    fn a_commit_during_a_run_waits_for_it() {
        let (mut h, program) = package();
        let w = watch_env(&h, &["--deps"], &indexer(&h, &program));
        following_without(&w, 0);
        let (n, _) = w.answer();
        pid_once_running(&h);
        // The commit while the indexer waits: answered without the reach.
        commit(&mut h, "two", A_AGAIN);
        let served = answer_at(&w, &h.c[1], n);
        assert_eq!(w.state()["reach"], "working");
        assert_eq!(served, city_at(h.r.path(), &h.store(), &[]));
        let (n, _) = w.answer();
        assert_eq!(h.fake_runs(), 1);
        go(&h);
        let state = w.settled(n);
        assert_eq!(state["reach"], "in", "{state}");
        assert_eq!(h.fake_runs(), 2);
        let (_, served) = w.answer();
        assert_eq!(served, city_deps(&h, &program));
        assert_eq!(
            json_of(&served)["base"],
            h.c[1].as_str(),
            "the answer is from the new commit"
        );
        assert_eq!(h.fake_runs(), 2);
    }

    #[test]
    fn an_interrupt_during_a_run_leaves_nothing() {
        a_signal_during_a_run_leaves_nothing("an_interrupt_during_a_run_leaves_nothing", |w| {
            Some(w.interrupt())
        });
    }

    #[test]
    fn sigterm_during_a_run_leaves_nothing() {
        a_signal_during_a_run_leaves_nothing(
            "sigterm_during_a_run_leaves_nothing",
            Interrupting::terminate,
        );
    }

    /// How long the command may take to end once signalled during a run: the run is
    /// stopped, not waited for. On a quiet machine it ends in well under a second; a run
    /// waited for would end only when the stand-in gives up, after 30 seconds.
    const STOPPED_WITHIN: Duration = Duration::from_secs(10);

    /// Ends the command with `end` during a run of the stand-in that waits: exit code 0,
    /// within [`STOPPED_WITHIN`], the stand-in gone, and nothing of the run left. `test`
    /// says it cannot run where `end` gives `None`: the system cannot send that stop.
    fn a_signal_during_a_run_leaves_nothing(
        test: &str,
        end: fn(Interrupting) -> Option<(i32, String)>,
    ) {
        let (h, program) = package();
        let w = Interrupting::new(watch_env(&h, &["--deps"], &indexer(&h, &program)));
        following_without(&w, 0);
        let pid = pid_once_running(&h);
        let start = Instant::now();
        let Some((code, stderr)) = end(w) else {
            cannot_here(
                test,
                "a program cannot be asked to end short of being killed",
            );
            return;
        };
        assert_eq!(code, 0, "{stderr}");
        assert!(start.elapsed() < STOPPED_WITHIN, "{:?}", start.elapsed());
        // One line when the indexer started, one when it ended; nothing else.
        let lines: Vec<&str> = stderr.lines().collect();
        assert_eq!(lines.len(), 2, "{stderr}");
        assert!(lines[0].starts_with("indexer started: "), "{stderr}");
        assert!(lines[1].starts_with("indexer ended: "), "{stderr}");
        let dir = h.store().parent().unwrap().to_path_buf();
        let left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("export-") || n.starts_with("scratch-"))
            .collect();
        assert!(left.is_empty(), "left behind: {left:?}");
        assert!(!is_running(pid), "the indexer {pid} is still running");
    }

    /// A stand-in that answers as the fake indexer, except that, run in a tree, it writes
    /// its process id to `TOOLS/pid` and waits until `TOOLS/go` exists, `TOOLS` is gone,
    /// or 1200 asks (about a minute) have passed. Unlike the testkit's stand-in that
    /// waits, it does not end when the command that started it is gone: no more does the
    /// real indexer. Asked its version, and after the wait, it runs the fake indexer with
    /// its own arguments and ends as it ends; a wait that gives up ends with 1.
    fn heedless(h: &History) -> PathBuf {
        let tools = h.tools();
        StandIn::new(tools, "heedless-indexer")
            .if_argument("--version", |s| {
                s.run_other(&h.fake_program());
            })
            .write_pid(&tools.join("pid"))
            .wait_for(&tools.join("go"), 1200, false)
            .run_other(&h.fake_program())
            .write()
    }

    /// A test that fails while the indexer runs, its command watched by [`Interrupting`]:
    /// the drop that the failure's unwinding makes interrupts the command, which stops
    /// the indexer, though the indexer would not end by itself; nothing of the run is
    /// left.
    #[test]
    fn a_test_that_fails_during_a_run_leaves_no_indexer() {
        let (h, _) = package();
        let program = heedless(&h);
        let w = Interrupting::new(watch_env(&h, &["--deps"], &indexer(&h, &program)));
        following_without(&w, 0);
        let pid = pid_once_running(&h);
        // As the unwinding of a failed assertion would.
        drop(w);
        until("the indexer to end", || !is_running(pid));
        let dir = h.store().parent().unwrap().to_path_buf();
        let left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with("export-") || n.starts_with("scratch-"))
            .collect();
        assert!(left.is_empty(), "left behind: {left:?}");
    }

    /// Two stops at once during a run of a stand-in that does not end when the command is
    /// gone: the stand-in is stopped. The second ends the command with 130, once the
    /// stand-in is stopped; or, when the first's ordinary shutdown is done before the
    /// second is handled, the command ends with 0. The second is a request to end, which
    /// the command takes as it takes an interrupt: two interrupt signals sent at once may
    /// reach it as one. Where the system cannot ask one program to end, the second is
    /// another interrupt: a console's events are each handled.
    #[test]
    fn a_second_interrupt_at_once_leaves_no_indexer() {
        let (h, _) = package();
        let program = heedless(&h);
        let w = Interrupting::new(watch_env(&h, &["--deps"], &indexer(&h, &program)));
        following_without(&w, 0);
        let pid = pid_once_running(&h);
        assert!(is_running(pid));
        w.interrupt_now()
            .unwrap_or_else(|e| panic!("send the interrupt: {e}"));
        // The command may have ended before the test sends it: that is no failure.
        if let Err(e) = w.terminate_now()
            && e.kind() == std::io::ErrorKind::Unsupported
        {
            let _ = w.interrupt_now();
        }
        let (code, stderr) = w.ended("an interrupt and a second stop");
        assert!(code == 130 || code == 0, "{code}: {stderr}");
        until("the indexer to end", || !is_running(pid));
    }

    /// A stand-in that answers as the fake indexer (it runs it with its own arguments and
    /// ends as it ends), except that, asked its version while `TOOLS/hold` exists, it
    /// writes its process id to `TOOLS/vpid` and waits until its parent is gone (600
    /// asks, 30 seconds, at most), then fails. The wait is one for `TOOLS/never`, which no
    /// one makes.
    fn holding(h: &History) -> PathBuf {
        let tools = h.tools();
        StandIn::new(tools, "holding-indexer")
            .if_exists(&tools.join("hold"), |s| {
                s.if_argument("--version", |s| {
                    s.write_pid(&tools.join("vpid"))
                        .wait_for(&tools.join("never"), 600, true)
                        .exit(1);
                });
            })
            .run_other(&h.fake_program())
            .write()
    }

    /// Interrupted while an answer with the reach waits on the indexer's version: the
    /// answer that the stop ends is no failure to say. Stderr holds the two lines of
    /// the first run and nothing else.
    #[test]
    fn an_interrupt_during_an_answer_with_the_reach_says_no_failure() {
        let (h, _) = package();
        let program = holding(&h);
        let w = watch_env(&h, &["--deps"], &indexer(&h, &program));
        let state = w.settled(0);
        assert_eq!(state["reach"], "in", "{state}");
        std::fs::write(h.tools().join("hold"), "").unwrap();
        h.write("b.py", B_EDITED);
        let vpid = h.tools().join("vpid");
        until("the answer to ask the indexer's version", || vpid.exists());
        let (code, stderr) = w.interrupt();
        assert_eq!(code, 0, "{stderr}");
        let lines: Vec<&str> = stderr.lines().collect();
        assert_eq!(lines.len(), 2, "{stderr}");
        assert!(lines[0].starts_with("indexer started: "), "{stderr}");
        assert!(lines[1].starts_with("indexer ended: "), "{stderr}");
    }

    /// The store in the working folder: while the indexer runs, its export of the tree
    /// stands in the folder. An answer made meanwhile holds the edit and nothing of the
    /// export, as `city --json` run then on the same store says.
    #[test]
    fn an_answer_during_a_run_takes_in_nothing_of_the_export() {
        let (h, program) = package();
        let store = h.r.path().join("data").join("s.db");
        let w = watch_with(h.r.path(), &store, &["--deps"], &indexer(&h, &program));
        following_without(&w, 0);
        let (n, _) = w.answer();
        pid_once_running(&h);
        let data = store.parent().unwrap();
        let exported = std::fs::read_dir(data).unwrap().any(|e| {
            e.unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("export-")
        });
        assert!(exported, "no export in the folder while the indexer runs");
        h.write("b.py", B_EDITED);
        following_without(&w, n);
        let (_, served) = w.answer();
        assert!(!served.contains("export-"), "{served}");
        assert!(served.contains("b.py:g"), "{served}");
        assert_eq!(served, city_at(h.r.path(), &store, &[]));
        go(&h);
        let state = w.settled(n);
        assert_eq!(state["reach"], "in", "{state}");
    }

    #[test]
    fn the_live_answer_has_the_lines_the_command_gives() {
        let (h, _) = package();
        let w = watch_env(&h, &["--deps"], &h.fake_env());
        let state = w.settled(0);
        assert_eq!(state["reach"], "in", "{state}");
        let (n, _) = w.answer();
        // A save: `g`'s text changed.
        h.write("b.py", B_EDITED);
        let state = w.settled(n);
        assert_eq!(state["reach"], "in", "{state}");
        let (_, served) = w.answer();
        let printed = h.run_fake(&["city", "--deps", "--json"], 0).stdout;
        assert_eq!(served, printed);
        let v = json_of(&served);
        let things: Vec<&str> = ["blocks", "buildings"]
            .iter()
            .flat_map(|key| v[*key].as_array().unwrap())
            .map(|t| t["address"].as_str().unwrap())
            .collect();
        let number = |address: &str| things.iter().position(|a| *a == address).unwrap();
        // HEAD's lines: `g` uses `f`, and `h` uses `g`; `g`'s are not certain.
        let lines = &v["lines"];
        let ends: Vec<(usize, usize)> = lines["between"]
            .as_array()
            .unwrap_or_else(|| panic!("no lines: {lines}"))
            .iter()
            .map(|r| {
                (
                    r[0].as_u64().unwrap() as usize,
                    r[1].as_u64().unwrap() as usize,
                )
            })
            .collect();
        assert_eq!(
            ends,
            [
                (number("b.py:g"), number("a.py:f")),
                (number("c.py:h"), number("b.py:g"))
            ],
            "{lines}"
        );
        assert_eq!(lines["not_certain"], serde_json::json!([number("b.py:g")]));
    }

    #[test]
    fn the_store_in_the_folder_gives_no_loop() {
        let (h, _) = package();
        let store = h.r.path().join("data").join("s.db");
        let w = watch_with(h.r.path(), &store, &["--deps"], &h.fake_env());
        let state = w.settled(0);
        assert_eq!(state["reach"], "in", "{state}");
        let (n, _) = w.answer();
        // A second answer, the store and the dependency file opened and closed again in
        // their directory.
        h.write("b.py", B_EDITED);
        let state = w.settled(n);
        assert_eq!(state["reach"], "in", "{state}");
        let (n, _) = w.answer();
        // At rest before the store and the dependency file are opened and closed by
        // another command ([`Watching::at_rest`]).
        let n = rested(&w, n);
        let (_, served) = w.answer();
        let printed = run_in_env(
            &store,
            &h.r,
            &["city", "--deps", "--json"],
            0,
            &h.fake_env(),
        )
        .stdout;
        assert_eq!(served, printed);
        w.stays(n);
    }
}
