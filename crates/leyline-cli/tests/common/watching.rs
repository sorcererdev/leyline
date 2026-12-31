//! `leyline city --watch` running beside a test: its address, what it serves, its end.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::Value;
use sorcerer_leyline_platform::testing;

use super::history::History;
use super::run::NO_INDEXER;

/// How long a test asks again before it fails with what it last saw.
const PATIENCE: Duration = Duration::from_secs(30);

/// The pause between two asks.
const PAUSE: Duration = Duration::from_millis(50);

/// How long the stream must send nothing for [`Watching::at_rest`]: five times the
/// command's quiet time (`QUIET`, 200 ms, in `src/adapters/live/follow.rs`), and the
/// same second that [`Watching::stays`] watches.
const REST: Duration = Duration::from_secs(1);

/// One response, as read off the socket.
pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Reply {
    /// The value of the header `name`, whatever its case; `None` when it is not there.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    pub fn text(&self) -> String {
        String::from_utf8(self.body.clone()).unwrap()
    }
}

/// The command running, with the address it printed. Dropping it kills the process.
pub struct Watching {
    pub address: String,
    pub port: u16,
    pub token: String,
    child: Option<Child>,
    /// Kept open, so that the command never writes into a closed pipe.
    stdout_kept: BufReader<ChildStdout>,
    /// Everything the command writes on stderr, read as it comes.
    stderr: Option<JoinHandle<String>>,
    _home: tempfile::TempDir,
}

/// `leyline -C <repo> --store <store> city --watch <args>`, with the environment
/// `run_in_env` gives, once it has printed its address.
pub fn watch(h: &History, args: &[&str]) -> Watching {
    watch_env(h, args, &[])
}

/// [`watch`] with these variables set after `LEYLINE_SCIP_PYTHON` set to `NO_INDEXER`
/// and `LEYLINE_HOME` to an empty folder of this run's own, which they may replace.
pub fn watch_env(h: &History, args: &[&str], env: &[(&str, OsString)]) -> Watching {
    watch_with(h.r.path(), &h.store(), args, env)
}

/// `leyline -C <dir> --store <store> city --watch <args>`, with the environment
/// [`watch_env`] gives, once it has printed its address: for a run in another worktree
/// of the repository, or with the store elsewhere.
pub fn watch_with(dir: &Path, store: &Path, args: &[&str], env: &[(&str, OsString)]) -> Watching {
    start(
        crate::common::leyline_program(),
        dir,
        store,
        args,
        env,
        Stderr::Read,
    )
}

/// [`watch`], its stderr a pipe that the test closes once the address is read: every
/// later write of the command to stderr fails.
pub fn watch_stderr_closed(h: &History, args: &[&str]) -> Watching {
    start(
        crate::common::leyline_program(),
        h.r.path(),
        &h.store(),
        args,
        &[],
        Stderr::Closed,
    )
}

/// What becomes of the command's stderr.
#[derive(PartialEq, Eq)]
enum Stderr {
    /// Read as it comes, and given when the command ends.
    Read,
    /// Closed once the address is read.
    Closed,
}

/// [`watch`] with the command's soft limit on open files set to `open_files`: the test's
/// own limit is left as it is. `None`, and nothing started, where a process has no such
/// limit to lower ([`testing::limit_open_files`]).
pub fn watch_with_open_files(h: &History, args: &[&str], open_files: u64) -> Option<Watching> {
    let mut cmd = crate::common::leyline_program();
    if !testing::limit_open_files(&mut cmd, open_files) {
        return None;
    }
    Some(start(cmd, h.r.path(), &h.store(), args, &[], Stderr::Read))
}

/// Starts `cmd` with `-C <dir> --store <store> city --watch <args>` and the environment
/// [`watch_env`] gives, so that [`Watching::interrupt`] reaches it, and reads the address
/// it prints; its stderr as `stderr` says.
fn start(
    mut cmd: Command,
    dir: &Path,
    store: &Path,
    args: &[&str],
    env: &[(&str, OsString)],
    stderr: Stderr,
) -> Watching {
    let home = tempfile::tempdir().unwrap();
    cmd.env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env("LEYLINE_HOME", home.path());
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd.arg("-C")
        .arg(dir)
        .arg("--store")
        .arg(store)
        .args(["city", "--watch"])
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    testing::interruptible(&mut cmd);
    let mut child = cmd.spawn().unwrap();
    let stdout = BufReader::new(child.stdout.take().unwrap());
    let mut pipe = child.stderr.take().unwrap();
    let (reader, closed) = if stderr == Stderr::Read {
        let reader = std::thread::spawn(move || {
            let mut text = String::new();
            pipe.read_to_string(&mut text).unwrap();
            text
        });
        (Some(reader), None)
    } else {
        (None, Some(pipe))
    };
    let mut watching = Watching {
        address: String::new(),
        port: 0,
        token: String::new(),
        child: Some(child),
        stdout_kept: stdout,
        stderr: reader,
        _home: home,
    };
    let mut line = String::new();
    watching.stdout_kept.read_line(&mut line).unwrap();
    drop(closed);
    if !line.ends_with('\n') {
        let (code, stderr) = watching.end();
        panic!("no address: stdout {line:?}, exit {code}, stderr {stderr}");
    }
    line.pop();
    let rest = line
        .strip_prefix("http://127.0.0.1:")
        .unwrap_or_else(|| panic!("not on this machine: {line}"));
    let (port, token) = rest
        .split_once("/?t=")
        .unwrap_or_else(|| panic!("no token: {line}"));
    watching.port = port.parse().unwrap_or_else(|_| panic!("no port: {line}"));
    watching.token = token.to_string();
    watching.address = line;
    watching
}

impl Watching {
    /// `GET path_and_query` with `Host: 127.0.0.1:PORT`, unless `headers` names another
    /// `Host`, and these headers.
    pub fn get(&self, path_and_query: &str, headers: &[(&str, &str)]) -> Reply {
        self.request("GET", path_and_query, headers)
    }

    /// [`Watching::get`] with another method.
    pub fn request(&self, method: &str, path_and_query: &str, headers: &[(&str, &str)]) -> Reply {
        let mut stream = self.send(method, path_and_query, headers);
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        parse(&bytes)
    }

    /// The process id of the command, while it runs.
    pub fn pid(&self) -> u32 {
        self.child.as_ref().expect("the command is running").id()
    }

    /// The path with this run's token: `/answer` gives `/answer?t=TOKEN`.
    pub fn with_token(&self, path: &str) -> String {
        format!("{path}?t={}", self.token)
    }

    /// The state the command says, parsed.
    pub fn state(&self) -> Value {
        let reply = self.get(&self.with_token("/state"), &[]);
        assert_eq!(reply.status, 200, "{}", reply.text());
        assert_eq!(reply.header("Content-Type"), Some("application/json"));
        serde_json::from_slice(&reply.body).unwrap_or_else(|e| panic!("{e}: {}", reply.text()))
    }

    /// The state once `holds` is true of it; fails, saying `what` and the last state seen,
    /// after 30 seconds.
    pub fn until(&self, what: &str, holds: impl Fn(&Value) -> bool) -> Value {
        let start = Instant::now();
        loop {
            let state = self.state();
            if holds(&state) {
                return state;
            }
            assert!(
                start.elapsed() < PATIENCE,
                "waited 30 s for {what}; the last state: {state}"
            );
            std::thread::sleep(PAUSE);
        }
    }

    /// The state once an answer numbered above `after` is current and the reach is not
    /// being worked out.
    pub fn settled(&self, after: u64) -> Value {
        self.until(&format!("an answer after {after}"), |s| {
            s["state"] == "following"
                && s["number"].as_u64().is_some_and(|n| n > after)
                && s["reach"] != "working"
        })
    }

    /// Waits until the command is at rest, and gives its state then: no answer is being
    /// worked out (the state is neither `working` nor `first`), and the stream of events
    /// has sent no message for [`REST`]. Fails, with the last state seen, after 30
    /// seconds.
    ///
    /// Why it exists: where the system watches each directory on its own (inotify, on
    /// Linux), a reading that watches a directory for the first time owes one more
    /// reading, a quiet time later, for what may have changed between the walk that found
    /// the directory and its watch. That reading says `working` (`first` while there is
    /// no answer yet) and then what it found, about 200 ms after the answer before it; a
    /// change made while it reads can owe one more. A test that looks once at the state,
    /// or watches for silence, just after an answer can land inside it. Where the tree is
    /// watched whole (macOS, Windows), nothing is owed this way.
    ///
    /// The stretch, 1 s, is five times the quiet time that the owed reading waits before
    /// it begins, which leaves room for a loaded machine; and it is the second that
    /// [`Watching::stays`] watches, so that a message `stays` would catch from what came
    /// before is caught here first. Call it before the action a test is about, never
    /// after it: after it, it would wait out the very message the test exists to catch.
    pub fn at_rest(&self) -> Value {
        let start = Instant::now();
        let mut events = self.events();
        let mut last: Value = serde_json::from_str(&events.next_message()).unwrap();
        loop {
            match events.message_within(REST) {
                Some(line) => {
                    let text = line.strip_prefix("data: ").unwrap_or(&line).trim_end();
                    last = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {line}"));
                }
                None if last["state"] != "working" && last["state"] != "first" => return last,
                None => {}
            }
            assert!(
                start.elapsed() < PATIENCE,
                "waited 30 s for the command to be at rest; the last state: {last}"
            );
        }
    }

    /// Watches for one second: the state is `following` with the number `number`, and
    /// the stream of events sends no message all along (comments do not count): no
    /// answer is made, and none is worked out. Gives the state.
    pub fn stays(&self, number: u64) -> Value {
        let mut events = self.events();
        let first: Value = serde_json::from_str(&events.next_message()).unwrap();
        assert_eq!(first["state"], "following", "not following: {first}");
        assert_eq!(first["number"], number, "the number moved: {first}");
        if let Some(message) = events.message_within(Duration::from_secs(1)) {
            panic!("a message within the second: {message}");
        }
        let state = self.state();
        assert_eq!(state["number"], number, "the number moved: {state}");
        assert_eq!(state["state"], "following", "not following: {state}");
        state
    }

    /// Watches the state for one second: the number is `number` all along. Then waits
    /// until the state is `following`, and gives it. Messages may come meanwhile: for a
    /// change that is heard and leaves the answer as it is.
    pub fn number_stays(&self, number: u64) -> Value {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(1) {
            let state = self.state();
            assert_eq!(state["number"], number, "the number moved: {state}");
            std::thread::sleep(PAUSE);
        }
        let state = self.until("following", |s| s["state"] == "following");
        assert_eq!(state["number"], number, "the number moved: {state}");
        state
    }

    /// The current answer's number and text.
    pub fn answer(&self) -> (u64, String) {
        let reply = self.get(&self.with_token("/answer"), &[]);
        assert_eq!(reply.status, 200, "{}", reply.text());
        assert_eq!(reply.header("Content-Type"), Some("application/json"));
        let number = reply
            .header("Leyline-Answer")
            .expect("the answer's number")
            .parse()
            .unwrap();
        (number, reply.text())
    }

    /// The headers of `/events` and the first message it sends: the text after `data: `.
    pub fn first_event(&self) -> (Reply, String) {
        let mut events = self.events();
        let message = events.next_message();
        (events.head, message)
    }

    /// A stream of `/events`, its headers read.
    pub fn events(&self) -> Events {
        let stream = self.send("GET", &self.with_token("/events"), &[]);
        let mut reader = BufReader::new(stream);
        let mut head = Vec::new();
        loop {
            let mut line = Vec::new();
            reader.read_until(b'\n', &mut line).unwrap();
            assert!(!line.is_empty(), "the stream ended in its headers");
            head.extend_from_slice(&line);
            if line == b"\r\n" {
                break;
            }
        }
        Events {
            head: parse(&head),
            reader,
        }
    }

    /// Sends the interrupt ([`testing::interrupt`]), and gives the exit code and stderr
    /// once the command has ended; fails when it cannot be sent, and after 30 seconds.
    pub fn interrupt(mut self) -> (i32, String) {
        self.interrupt_now()
            .unwrap_or_else(|e| panic!("send the interrupt: {e}"));
        self.wait_for_end("the interrupt")
    }

    /// Asks the command to end ([`testing::terminate`]), and gives the exit code and
    /// stderr once it has ended; fails after 30 seconds. `None`, and nothing sent, where
    /// the system cannot ask one program to end; fails on any other error.
    pub fn terminate(mut self) -> Option<(i32, String)> {
        match self.terminate_now() {
            Ok(()) => Some(self.wait_for_end("the request to end")),
            Err(e) if e.kind() == ErrorKind::Unsupported => None,
            Err(e) => panic!("ask the command to end: {e}"),
        }
    }

    /// Sends the interrupt and does not wait: [`testing::interrupt`]'s answer.
    pub fn interrupt_now(&self) -> std::io::Result<()> {
        testing::interrupt(self.child.as_ref().expect("the command is running"))
    }

    /// Asks the command to end and does not wait: [`testing::terminate`]'s answer.
    pub fn terminate_now(&self) -> std::io::Result<()> {
        testing::terminate(self.child.as_ref().expect("the command is running"))
    }

    /// The exit code (-1 when a signal ended it) and stderr once the command has ended,
    /// after what `after` says; fails after 30 seconds.
    fn wait_for_end(&mut self, after: &str) -> (i32, String) {
        let start = Instant::now();
        let child = self.child.as_mut().unwrap();
        loop {
            if let Some(status) = child.try_wait().unwrap() {
                let code = status.code().unwrap_or(-1);
                let stderr = self
                    .stderr
                    .take()
                    .map(|s| s.join().unwrap())
                    .unwrap_or_default();
                self.child = None;
                return (code, stderr);
            }
            assert!(
                start.elapsed() < PATIENCE,
                "the command did not end within 30 s of {after}"
            );
            std::thread::sleep(PAUSE);
        }
    }

    /// While the command runs: sends the interrupt and waits, up to 30 seconds, for it
    /// to end, which stops a run of the indexer. Never fails, so that it may run while a
    /// test unwinds; a command that has ended already is left as it is, at once.
    fn interrupt_and_wait(&mut self) {
        let Some(child) = self.child.as_mut() else {
            return;
        };
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        if testing::interrupt(child).is_err() {
            return;
        }
        let start = Instant::now();
        while matches!(child.try_wait(), Ok(None)) && start.elapsed() < PATIENCE {
            std::thread::sleep(PAUSE);
        }
    }

    /// A fresh connection with `text` written on it as it is, left open: for requests
    /// that [`Watching::get`] does not write, several on one connection, say.
    pub fn open(&self, text: &str) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.write_all(text.as_bytes()).unwrap();
        stream
    }

    /// `text` written as it is on a fresh connection, and the response read to its end:
    /// for a request that [`Watching::get`] cannot write, one without `Host`, say.
    pub fn raw(&self, text: &str) -> Reply {
        let mut stream = self.open(text);
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes).unwrap();
        parse(&bytes)
    }

    /// Kills the process: its exit code (-1 when killed) and stderr.
    fn end(&mut self) -> (i32, String) {
        let Some(mut child) = self.child.take() else {
            return (-1, String::new());
        };
        let _ = child.kill();
        let status = child.wait().unwrap();
        let stderr = self
            .stderr
            .take()
            .map(|s| s.join().unwrap())
            .unwrap_or_default();
        (status.code().unwrap_or(-1), stderr)
    }

    /// The request written on a fresh connection, closed after the response.
    fn send(&self, method: &str, path_and_query: &str, headers: &[(&str, &str)]) -> TcpStream {
        let mut stream = TcpStream::connect(("127.0.0.1", self.port)).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        let mut head = format!("{method} {path_and_query} HTTP/1.1\r\n");
        if !headers.iter().any(|(n, _)| n.eq_ignore_ascii_case("Host")) {
            head.push_str(&format!("Host: 127.0.0.1:{}\r\n", self.port));
        }
        for (name, value) in headers {
            head.push_str(&format!("{name}: {value}\r\n"));
        }
        head.push_str("Connection: close\r\n\r\n");
        stream.write_all(head.as_bytes()).unwrap();
        stream
    }
}

/// An open stream of `/events`.
pub struct Events {
    /// Its status line and headers.
    pub head: Reply,
    reader: BufReader<TcpStream>,
}

impl Events {
    /// The first message that comes within `within`, if one does; comments are passed
    /// over.
    pub fn message_within(&mut self, within: Duration) -> Option<String> {
        let start = Instant::now();
        loop {
            let left = within.saturating_sub(start.elapsed());
            if left.is_zero() {
                return None;
            }
            self.reader.get_ref().set_read_timeout(Some(left)).unwrap();
            let mut line = String::new();
            match self.reader.read_line(&mut line) {
                Ok(0) => panic!("the stream ended"),
                Ok(_) if line.starts_with("data:") => return Some(line),
                Ok(_) => {}
                Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                    return None;
                }
                Err(e) => panic!("{e}"),
            }
        }
    }

    /// The next message: the text after `data: `, which an empty line follows. Comments
    /// are passed over; fails when none comes within 30 seconds.
    pub fn next_message(&mut self) -> String {
        let start = Instant::now();
        loop {
            assert!(start.elapsed() < PATIENCE, "no message within 30 s");
            let mut data = String::new();
            self.reader.read_line(&mut data).unwrap();
            assert!(!data.is_empty(), "the stream ended");
            let mut empty = String::new();
            self.reader.read_line(&mut empty).unwrap();
            assert_eq!(empty, "\n", "an empty line after {data:?}");
            if data == ":\n" {
                continue;
            }
            return data
                .strip_prefix("data: ")
                .and_then(|d| d.strip_suffix('\n'))
                .unwrap_or_else(|| panic!("not a message: {data:?}"))
                .to_string();
        }
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.end();
    }
}

/// [`Watching`] for a run that may start the real indexer. Dropped while the command
/// still runs, as when the test fails, it first sends the interrupt and waits up to 30
/// seconds for the command to end, so that the command stops the indexer it runs; only
/// then is the command killed. Killed at once, the command would leave the indexer
/// running with no budget. Dropped after [`Interrupting::interrupt`], or once the
/// command has ended, it does nothing and does not wait.
pub struct Interrupting(Option<Watching>);

impl Interrupting {
    pub fn new(watching: Watching) -> Interrupting {
        Interrupting(Some(watching))
    }

    /// As [`Watching::interrupt`]: the exit code and stderr once the command has ended.
    pub fn interrupt(mut self) -> (i32, String) {
        self.0.take().expect("the command is watched").interrupt()
    }

    /// As [`Watching::terminate`]: the exit code and stderr once the command has ended;
    /// `None` where the system cannot ask one program to end, and then, when this is
    /// dropped, the command is interrupted as for a failed test.
    pub fn terminate(mut self) -> Option<(i32, String)> {
        let watching = self.0.as_mut().expect("the command is watched");
        match watching.terminate_now() {
            Ok(()) => Some(watching.wait_for_end("the request to end")),
            Err(e) if e.kind() == ErrorKind::Unsupported => None,
            Err(e) => panic!("ask the command to end: {e}"),
        }
    }

    /// The exit code and stderr once the command has ended, after what `after` says (a
    /// stop the test sent itself); fails after 30 seconds.
    pub fn ended(mut self, after: &str) -> (i32, String) {
        self.0
            .as_mut()
            .expect("the command is watched")
            .wait_for_end(after)
    }
}

impl std::ops::Deref for Interrupting {
    type Target = Watching;

    fn deref(&self) -> &Watching {
        self.0.as_ref().expect("the command is watched")
    }
}

impl Drop for Interrupting {
    fn drop(&mut self) {
        if let Some(watching) = self.0.as_mut() {
            watching.interrupt_and_wait();
        }
        // The inner `Watching` is dropped next, and kills what is left.
    }
}

/// A response's status, headers and body; a chunked body is joined.
fn parse(bytes: &[u8]) -> Reply {
    let end = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no end of headers: {}", String::from_utf8_lossy(bytes)));
    let head = std::str::from_utf8(&bytes[..end]).unwrap();
    let mut lines = head.split("\r\n");
    let status_line = lines.next().unwrap();
    let status = status_line
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("no status: {status_line}"));
    let headers: Vec<(String, String)> = lines
        .map(|l| {
            let (n, v) = l.split_once(':').unwrap();
            (n.trim().to_string(), v.trim().to_string())
        })
        .collect();
    let mut reply = Reply {
        status,
        headers,
        body: Vec::new(),
    };
    let rest = &bytes[end + 4..];
    reply.body = if reply
        .header("Transfer-Encoding")
        .is_some_and(|t| t.eq_ignore_ascii_case("chunked"))
    {
        unchunk(rest)
    } else {
        rest.to_vec()
    };
    reply
}

/// The body of a chunked response.
fn unchunk(mut rest: &[u8]) -> Vec<u8> {
    let mut body = Vec::new();
    loop {
        let line_end = rest.windows(2).position(|w| w == b"\r\n").unwrap();
        let size = std::str::from_utf8(&rest[..line_end]).unwrap();
        let size = usize::from_str_radix(size.split(';').next().unwrap().trim(), 16).unwrap();
        if size == 0 {
            return body;
        }
        let start = line_end + 2;
        body.extend_from_slice(&rest[start..start + size]);
        rest = &rest[start + size + 2..];
    }
}
