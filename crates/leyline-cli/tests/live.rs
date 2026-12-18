//! `leyline city --watch`: the command keeps running and serves the answer on this
//! machine. Every expected answer is what `leyline city` prints for the same folder.

mod common;

use std::collections::BTreeSet;
use std::net::TcpListener;
use std::time::{Duration, Instant};

use assert_cmd::Command;
use common::{History, Reply, after_progress, run_in, run_in_within, watch};

/// The most a run that is expected to end at once may take before it fails.
const QUICK: Duration = Duration::from_secs(30);

const PY_KEEP: &str = "def keep(x):\n    y = x + 1\n    return y * 2\n";
const PY_EDIT: &str = "def edit_me(a, b):\n    return a + b\n";
const PY_EDIT_2: &str = "def edit_me(a, b):\n    total = a + b\n    return total * 3\n";
const PY_GONE: &str = "def gone(rows):\n    out = {}\n    for key, val in rows:\n        out.setdefault(key, []).append(val)\n    return {k: sorted(v) for k, v in out.items()}\n";
const PY_NEW: &str = "def brand_new(path):\n    with open(path) as handle:\n        lines = handle.read().splitlines()\n    return [line.strip() for line in lines if line]\n";
const PY_RENAME_ME: &str = "def rename_me(items):\n    total = 0\n    for item in items:\n        total += item * 2\n    return total + len(items)\n";
const PY_FIRST: &str = "def first(a):\n    return a * 11 + 3\n";
const PY_SECOND: &str = "def second(b):\n    return b - 7 * b\n";
const RS_ONE: &str = "pub fn one(x: u32) -> u32 {\n    let y = x + 1;\n    y * 2\n}\n";
const RS_TWO: &str = "pub fn two(x: u32) -> u32 {\n    let y = x + 2;\n    y * 3\n}\n";
const RS_THREE: &str = "pub fn three(x: u32) -> u32 {\n    x * x + 5\n}\n";

/// The history `tests/city.rs` makes: two commits in two languages, a function added,
/// one removed, one edited, one renamed, two reordered.
fn history() -> History {
    let mut h = History::new();
    h.write(
        "src/a.py",
        format!("{PY_KEEP}\n\n{PY_EDIT}\n\n{PY_GONE}\n\n{PY_RENAME_ME}"),
    )
    .write("src/order.py", format!("{PY_FIRST}\n\n{PY_SECOND}"))
    .write("src/lib.rs", format!("{RS_ONE}\n{RS_TWO}"))
    .write("tests/t.py", PY_KEEP);
    h.commit("one");
    h.write(
        "src/a.py",
        format!(
            "{PY_KEEP}\n\n{PY_EDIT_2}\n\n{}\n\n{PY_NEW}",
            PY_RENAME_ME.replace("rename_me", "renamed")
        ),
    )
    .write("src/order.py", format!("{PY_SECOND}\n\n{PY_FIRST}"))
    .write("src/lib.rs", format!("{RS_TWO}\n{RS_ONE}\n{RS_THREE}"))
    .write("tests/t.py", format!("{PY_KEEP}\n\n{PY_EDIT_2}"));
    h.commit("two");
    h
}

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
