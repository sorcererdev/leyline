//! `leyline city --watch`: the command keeps running and serves the answer on this
//! machine. Every expected answer is what `leyline city` prints for the same folder.

mod common;

use std::collections::BTreeSet;
use std::net::TcpListener;
use std::path::Path;
use std::time::{Duration, Instant};

use assert_cmd::Command;
use common::{
    History, NO_INDEXER, PY_FIRST, PY_GONE, PY_KEEP, PY_NEW, PY_SECOND, RS_ONE, RS_THREE, RS_TWO,
    Reply, Watching, after_progress, history, run_in, run_in_within, watch, watch_with,
};
use serde_json::Value;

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
    let page = one.get(&format!("/?t={}", one.token), &[]);
    assert_eq!(page.status, 200);
    assert_eq!(
        page.header("Content-Type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(page.text(), "the live city\n");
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
    #[cfg(unix)]
    {
        let start = Instant::now();
        let (code, stderr) = w.interrupt();
        assert_eq!(code, 0, "{stderr}");
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{:?}",
            start.elapsed()
        );
    }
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
    assert_eq!(state["error"], said.strip_suffix('\n').unwrap());
    assert!(state["number"].is_null(), "{state}");
    assert!(state["made"].is_null(), "{state}");
    let answer = w.get(&w.with_token("/answer"), &[]);
    assert_eq!(answer.status, 404);
    assert!(answer.body.is_empty());
    // Still running: it answers again.
    assert_eq!(w.state()["state"], "failed");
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
        let out = Command::cargo_bin("leyline")
            .unwrap()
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

#[cfg(unix)]
#[test]
fn an_interrupt_ends_it() {
    let h = edited();
    let w = watch(&h, &[]);
    w.settled(0);
    let start = Instant::now();
    let (code, stderr) = w.interrupt();
    assert_eq!(code, 0, "{stderr}");
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(stderr, "");
}

/// `leyline -C <dir> --store <store> city --json <args>` as [`watch_with`] runs it,
/// expecting success: stdout.
fn city_at(dir: &Path, store: &Path, args: &[&str]) -> String {
    let home = common::empty_home();
    let out = Command::cargo_bin("leyline")
        .unwrap()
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

#[test]
fn the_engine_s_own_writes_give_no_answer() {
    let h = history();
    let store = h.r.path().join("data").join("s.db");
    let w = watch_with(h.r.path(), &store, &[], &[]);
    let (n, _) = settled_as_command_at(h.r.path(), &store, &w, 0, &[]);
    // A second answer, the store open and closed again in its directory.
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    let (n, _) = settled_as_command_at(h.r.path(), &store, &w, n, &[]);
    w.stays(n);
}

/// A soft limit of 256 open files, the usual one in a terminal, with sixty directories:
/// more than the few places some backends can watch apart. Every directory is followed,
/// and no watch fails.
#[cfg(unix)]
#[test]
fn many_directories_are_followed_with_few_open_files() {
    let mut h = History::new();
    let body = |i: usize, k: usize| format!("def f{i}(a):\n    return a * {k} + {i}\n");
    for i in 0..60 {
        h.write(&format!("d{i:02}/m.py"), body(i, 2));
    }
    h.commit("sixty");
    let w = common::watch_with_open_files(&h, &[], 256);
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

#[cfg(unix)]
#[test]
fn a_new_link_is_a_change() {
    let h = history();
    let w = watch(&h, &[]);
    let (n, _) = settled_as_command(&h, &w, 0, &[]);
    std::os::unix::fs::symlink("a.py", h.r.path().join("src/link.py")).unwrap();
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
/// it is gone, the answer follows again.
#[cfg(unix)]
#[test]
fn a_reading_that_failed_leaves_it_listening() {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let h = history();
    let w = watch(&h, &[]);
    assert_eq!(w.settled(0)["number"], 1);
    let deep = h.r.path().join("src/deep");
    std::fs::create_dir(&deep).unwrap();
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o000)
        .open(deep.join("locked.py"))
        .unwrap()
        .write_all(b"def locked():\n    return 1\n")
        .unwrap();
    if std::fs::File::open(deep.join("locked.py")).is_ok() {
        println!("skipped: a file of mode 000 can be read here (run as root), so no reading fails");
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
        eprintln!("skipped: {} is not there on this volume", other.display());
        return;
    }
    let store = h.store();
    let w = watch_with(&other, &store, &[], &[]);
    let (n, _) = settled_as_command_at(&other, &store, &w, 0, &[]);
    h.write("tests/t.py", format!("{PY_KEEP}\n\n{PY_GONE}"));
    settled_as_command_at(&other, &store, &w, n, &[]);
}
