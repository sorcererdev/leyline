//! The stand-in program: one small program that plays every stand-in a test needs, an
//! indexer, an installer or a helper, on every system.
//!
//! Beside each copy of the program sits a file that says what that copy does: the copy's
//! own file name without the system's extension for a program, plus `.stand-in`. The
//! testkit's `StandIn` writes both, and the form of the file is private to the two of them:
//!
//! ```text
//! leyline-stand-in 1
//! version =fake%201.0
//! if_exists =a.py {
//! stderr =found%0A
//! }
//! ```
//!
//! The first line names the form. Then one step a line: its name, then each argument after
//! a space as `=` and the argument's bytes, where every byte that is not printable ASCII,
//! and `%` itself, is written `%` and two hex digits. A step that holds steps ends its line
//! with ` {`; its steps follow, and a line `}` closes them.
//!
//! Each copy also ends with a [`Trailer`] naming the file it was written with, so that a
//! copy a test puts in another folder, under another name, still finds it.
//!
//! The steps run in order. A step either lets the next one run or ends the program with a
//! code; when every step has run, the program ends with 0. When the program cannot do what
//! its file says (no file, a form it does not know, a step that cannot be done), it says so
//! on its error output and ends with [`BROKEN`], which no step uses for its own ending.
//!
//! The build script compiles this file with bare `rustc`: the standard library only.

#[path = "../../../leyline-platform/src/stand_in_needs.rs"]
mod needs;

use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// The exit code when the program cannot do what its file says: never 0, never 1.
const BROKEN: i32 = 125;
/// The first line of every file that says what a stand-in does.
const HEADER: &str = "leyline-stand-in 1";
/// What follows a program's name in the name of the file beside it.
const STEPS_SUFFIX: &str = ".stand-in";
/// The time between two asks of `wait_for`.
const ASK_EVERY: Duration = Duration::from_millis(50);

/// The tree's file whose first line names the index `copy_index` gives.
const INDEX_FILE: &str = ".fake-index.pyi";
/// The tree's file of lines `PATH KEY`: the first whose `PATH` the tree holds names the index.
const WHEN_FILE: &str = ".fake-index-when.pyi";
/// The tree's file naming the index given in an edited tree.
const EDITED_FILE: &str = ".fake-index-edited.pyi";
/// How the engine's folder for an edited tree begins.
const EDITED_EXPORT: &str = "export-edited-";

/// One step of the file, with the steps it holds and their lines as written.
struct Line {
    name: String,
    args: Vec<Vec<u8>>,
    body: Vec<Line>,
    raw: Vec<String>,
}

/// What a step leaves: the next step runs, or the program ends with a code.
enum Flow {
    Next,
    End(i32),
}

/// A step's outcome; the error says why the program cannot do it.
type Done = Result<Flow, String>;

/// What every step may read: the program's arguments, its folder, its parent (made ready
/// only when a step watches it).
struct Ctx {
    args: Vec<OsString>,
    cwd: Option<PathBuf>,
    parent: Option<needs::Parent>,
}

/// The first argument that makes the program place a copy of itself instead of running
/// steps (see [`place_mode`]). No engine or test passes it by chance: it begins with a
/// control character.
const PLACE_A_COPY: &str = "\u{1}leyline-stand-in: place a copy";

fn main() {
    // First, before anything slow: what is cheap to note of the parent (its id, on Unix).
    let start = needs::Start::note();
    if let Some(code) = place_mode() {
        std::process::exit(code);
    }
    let code = match load() {
        Err(why) => broken(&why),
        Ok((file, steps)) => {
            let ctx = Ctx {
                args: std::env::args_os().skip(1).collect(),
                cwd: std::env::current_dir().ok(),
                parent: watches_parent(&steps).then(|| needs::Parent::watch(start)),
            };
            match run(&steps, &ctx) {
                Ok(Flow::Next) => 0,
                Ok(Flow::End(code)) => code,
                Err(why) => broken(&format!("{}: {why}", file.display())),
            }
        }
    };
    let _ = io::stdout().flush();
    std::process::exit(code);
}

/// Started as `program PLACE_A_COPY <to> <steps>`, the program puts at `to` a copy of
/// itself whose trailer names `steps`, and answers the code to end with: 0, or 2 with a
/// message when it cannot. Any other start answers `None` and runs its steps.
///
/// The testkit makes every runnable copy this way, never in its own process: a process
/// with many threads that holds a new program open for writing hands that open file to any
/// child another thread starts meanwhile, and Linux refuses to start a program that any
/// process holds open for writing. This program has one thread and starts nothing while it
/// writes, so once it has ended no one holds the copy open.
fn place_mode() -> Option<i32> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let [word, to, steps] = args.as_slice() else {
        return (args.first().is_some_and(|w| w == PLACE_A_COPY)).then(|| {
            broken_with(
                2,
                "a copy is placed with two paths: where, and its steps file",
            )
        });
    };
    if word != PLACE_A_COPY {
        return None;
    }
    let to = Path::new(to);
    Some(match place_copy(to, Path::new(steps)) {
        Ok(()) => 0,
        Err(e) => broken_with(2, &format!("cannot place a copy at {}: {e}", to.display())),
    })
}

/// Whether a `wait_for` among `steps`, or among the steps they hold, watches the parent.
/// The steps of another stand-in that `write_stand_in` writes are that one's, not these.
fn watches_parent(steps: &[Line]) -> bool {
    steps.iter().any(|line| match line.name.as_str() {
        "wait_for" => line.args.get(2).is_some_and(|watch| watch == b"1"),
        "write_stand_in" => false,
        _ => watches_parent(&line.body),
    })
}

/// Says why on the error output and answers [`BROKEN`].
fn broken(why: &str) -> i32 {
    broken_with(BROKEN, why)
}

/// Says why on the error output and answers `code`.
fn broken_with(code: i32, why: &str) -> i32 {
    let _ = io::stderr().write_all(format!("leyline-stand-in: {why}\n").as_bytes());
    code
}

/// The file beside this program and its steps.
fn load() -> Result<(PathBuf, Vec<Line>), String> {
    let file = steps_file()?;
    let text = fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    let steps = parse(&text).map_err(|why| format!("{}: {why}", file.display()))?;
    Ok((file, steps))
}

/// The file that says what this program does: beside the path it was started by; else
/// beside the real file that path leads to (on some systems the path of a link that started
/// a program is all it is told); else the file this copy was written with, which its
/// [`Trailer`] names (a test may copy a stand-in elsewhere).
fn steps_file() -> Result<PathBuf, String> {
    let started = std::env::current_exe().map_err(|e| format!("cannot find itself: {e}"))?;
    let mut looked = Vec::new();
    let mut found = |candidate: PathBuf| {
        let there = candidate.is_file();
        if !looked.contains(&candidate) {
            looked.push(candidate.clone());
        }
        there.then_some(candidate)
    };
    if let Some(file) = found(steps_beside(&started)) {
        return Ok(file);
    }
    if let Ok(real) = needs::real_path(&started)
        && let Some(file) = found(steps_beside(&real))
    {
        return Ok(file);
    }
    if let Ok(Some(trailer)) = trailer_of(&started)
        && !trailer.steps.as_os_str().is_empty()
        && let Some(file) = found(trailer.steps)
    {
        return Ok(file);
    }
    let looked: Vec<String> = looked.iter().map(|p| p.display().to_string()).collect();
    Err(format!(
        "no file says what this stand-in does: looked for {}",
        looked.join(" and ")
    ))
}

/// What every copy carries after the program's own bytes: the absolute path of the file
/// it was written with, that path's length in [`DIGITS`] digits, and [`MARK`].
struct Trailer {
    /// Empty when that path is not text and the trailer names no file.
    steps: PathBuf,
    /// How many bytes of the copy are the program's own.
    program_len: u64,
}

/// The mark that ends a copy's [`Trailer`].
const MARK: &[u8] = b"LEYLINE-STAND-IN-FILE";
/// How many digits give the length of the path in a [`Trailer`].
const DIGITS: usize = 8;

/// The trailer of the program at `program`, or `None` when it has none.
fn trailer_of(program: &Path) -> io::Result<Option<Trailer>> {
    let mut file = fs::File::open(program)?;
    let len = file.metadata()?.len();
    let mut end = [0u8; DIGITS + MARK.len()];
    let Some(before_end) = len.checked_sub(end.len() as u64) else {
        return Ok(None);
    };
    file.seek(SeekFrom::Start(before_end))?;
    file.read_exact(&mut end)?;
    let Some(digits) = end.strip_suffix(MARK) else {
        return Ok(None);
    };
    let Some(path_len) = std::str::from_utf8(digits)
        .ok()
        .and_then(|d| d.parse::<u64>().ok())
    else {
        return Ok(None);
    };
    let Some(program_len) = before_end.checked_sub(path_len) else {
        return Ok(None);
    };
    file.seek(SeekFrom::Start(program_len))?;
    let mut path = Vec::new();
    file.take(path_len).read_to_end(&mut path)?;
    Ok(path_of(&path)
        .ok()
        .map(|steps| Trailer { steps, program_len }))
}

/// The trailer that names `steps` as a copy's file. A path that is not text (a folder an
/// installer runs in may have such a name) is not named: the trailer then names no file,
/// and the copy finds its file only beside itself, where `write_stand_in` puts it.
fn trailer(steps: &Path) -> io::Result<Vec<u8>> {
    let steps = std::path::absolute(steps)?;
    let text = steps.to_str().unwrap_or_default();
    Ok([
        text.as_bytes(),
        format!("{:0DIGITS$}", text.len()).as_bytes(),
        MARK,
    ]
    .concat())
}

/// The path of the file beside `program` that says what it does.
fn steps_beside(program: &Path) -> PathBuf {
    let name = program.file_name().unwrap_or_default();
    let mut steps = OsString::from(stem(name));
    steps.push(STEPS_SUFFIX);
    program.with_file_name(steps)
}

/// A program's file name without the system's extension for a program, in any case.
fn stem(name: &OsStr) -> &OsStr {
    let suffix = std::env::consts::EXE_SUFFIX;
    if let Some(text) = name.to_str()
        && !suffix.is_empty()
        && let Some(at) = text.len().checked_sub(suffix.len())
        && let Some((head, tail)) = text.split_at_checked(at)
        && tail.eq_ignore_ascii_case(suffix)
    {
        return OsStr::new(head);
    }
    name
}

/// The steps of a file's text.
fn parse(text: &str) -> Result<Vec<Line>, String> {
    let lines: Vec<&str> = text
        .strip_suffix('\n')
        .unwrap_or(text)
        .split('\n')
        .collect();
    if lines.first() != Some(&HEADER) {
        return Err(format!("the first line is not `{HEADER}`"));
    }
    let (steps, end) = parse_block(&lines, 1)?;
    if end < lines.len() {
        return Err(format!("line {}: a `}}` that closes nothing", end + 1));
    }
    Ok(steps)
}

/// The steps from line `at` to the `}` that closes them or the end; and where that is.
fn parse_block(lines: &[&str], mut at: usize) -> Result<(Vec<Line>, usize), String> {
    let mut steps = Vec::new();
    while let Some(text) = lines.get(at) {
        if *text == "}" {
            return Ok((steps, at));
        }
        let mut words = text.split(' ');
        let name = words.next().unwrap_or_default().to_string();
        let (mut args, mut opens) = (Vec::new(), false);
        for word in words {
            match word.strip_prefix('=') {
                Some(arg) => args.push(unescape(arg).map_err(|e| format!("line {}: {e}", at + 1))?),
                None if word == "{" => opens = true,
                None => return Err(format!("line {}: cannot read `{word}`", at + 1)),
            }
        }
        at += 1;
        let (mut body, mut raw) = (Vec::new(), Vec::new());
        if opens {
            let (inner, end) = parse_block(lines, at)?;
            if end >= lines.len() {
                return Err(format!("line {at}: the steps of `{name}` are never closed"));
            }
            raw = lines[at..end].iter().map(|l| (*l).to_string()).collect();
            body = inner;
            at = end + 1;
        }
        steps.push(Line {
            name,
            args,
            body,
            raw,
        });
    }
    Ok((steps, at))
}

/// The bytes an argument of the file stands for.
fn unescape(word: &str) -> Result<Vec<u8>, String> {
    let bytes = word.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            let hex = word
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
                .ok_or_else(|| format!("a `%` not followed by two hex digits in `{word}`"))?;
            out.push(hex);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    Ok(out)
}

/// Runs the steps in order until one ends the program.
fn run(steps: &[Line], ctx: &Ctx) -> Done {
    for line in steps {
        if let Flow::End(code) = step(line, ctx).map_err(|why| format!("{}: {why}", line.name))? {
            return Ok(Flow::End(code));
        }
    }
    Ok(Flow::Next)
}

/// Does one step.
fn step(line: &Line, ctx: &Ctx) -> Done {
    let a = |i: usize| -> Result<&[u8], String> {
        line.args
            .get(i)
            .map(Vec::as_slice)
            .ok_or_else(|| format!("argument {} is missing", i + 1))
    };
    let text = |i: usize| a(i).map(|t| ctx.fill(t));
    let path = |i: usize| a(i).and_then(|t| ctx.path(t));
    let count = |i: usize| a(i).and_then(number);
    match line.name.as_str() {
        "version" => version(ctx, &text(0)?, false),
        "version_first" => version(ctx, &text(0)?, true),
        "log" => append(&path(0)?, b"run\n"),
        "copy_index" => copy_index(ctx, &path(0)?, false),
        "copy_index_plain" => copy_index(ctx, &path(0)?, true),
        "copy_file" => copy_to_output(ctx, &path(0)?),
        "write_output" => write_output(ctx, a(0)?),
        "copy_argument" => copy_argument(ctx, count(0)?, count(1)?),
        "fail_if_listed" => fail_if_listed(ctx, &path(0)?, &text(1)?),
        "fail_while" => fail_while(ctx, &path(0)?, &text(1)?),
        "fail_then" => fail_then(ctx, &path(0)?, &text(1)?),
        "if_exists" => when(path(0)?.exists(), &line.body, ctx),
        "unless_exists" => when(!path(0)?.exists(), &line.body, ctx),
        "if_argument" => {
            let wanted = a(0)?;
            let given = ctx.args.iter().any(|arg| arg.as_encoded_bytes() == wanted);
            when(given, &line.body, ctx)
        }
        "stderr" => to_stderr(&text(0)?),
        "stdout" => to_stdout(&text(0)?),
        "stderr_file" => stderr_file(&path(0)?),
        "stderr_repeat" => to_stderr(&text(0)?.repeat(count(1)?)),
        "both_repeat" => both_repeat(&text(0)?, &text(1)?, count(2)?),
        "exit" => Ok(Flow::End(code(a(0)?)?)),
        "sleep_ms" => sleep_ms(count(0)?),
        "end_as_by_a_signal" => end_as_by_a_signal(),
        "write_pid" => write_pid(&path(0)?),
        "wait_for" => wait_for(ctx, &path(0)?, count(1)?, a(2)? == b"1"),
        "record_arguments" => record_arguments(ctx, &path(0)?),
        "record_cwd" => record_cwd(ctx, &path(0)?),
        "record_environment" => record_environment(&path(0)?),
        "record_listing" => record_listing(&path(0)?, &path(1)?),
        "record_exists" => record_exists(&path(0)?, &path(1)?),
        "copy_tree" => copy_tree(&path(0)?),
        "touch" => touch(&path(0)?),
        "save_holding" => save_holding(&path(0)?, &text(1)?, count(2)?),
        "run_other" => run_other(ctx, &path(0)?),
        "write_stand_in" => write_stand_in(&path(0)?, &line.raw),
        "read_line_or" => read_line_or(&text(0)?, code(a(1)?)?),
        "drop_own_right_to_run" => drop_own_right_to_run(),
        other => Err(format!("no such step `{other}`")),
    }
}

impl Ctx {
    /// The working folder as bytes, or nothing when it cannot be read.
    fn cwd_bytes(&self) -> &[u8] {
        self.cwd
            .as_deref()
            .map_or(b"", |p| p.as_os_str().as_encoded_bytes())
    }

    /// `text` with `{cwd}` and `{cwd_parent}` replaced by the working folder and its parent.
    fn fill(&self, text: &[u8]) -> Vec<u8> {
        let cwd = self.cwd_bytes();
        let parent = self
            .cwd
            .as_deref()
            .and_then(Path::parent)
            .map_or(cwd, |p| p.as_os_str().as_encoded_bytes());
        let mut out = Vec::with_capacity(text.len());
        let mut rest = text;
        while let Some(&b) = rest.first() {
            if let Some(after) = rest.strip_prefix(b"{cwd}") {
                out.extend_from_slice(cwd);
                rest = after;
            } else if let Some(after) = rest.strip_prefix(b"{cwd_parent}") {
                out.extend_from_slice(parent);
                rest = after;
            } else {
                out.push(b);
                rest = &rest[1..];
            }
        }
        out
    }

    /// A path argument, filled as [`Ctx::fill`] does.
    fn path(&self, text: &[u8]) -> Result<PathBuf, String> {
        path_of(&self.fill(text))
    }

    /// The path after the last `--output`, as the engine passes where the index goes.
    fn output(&self) -> Option<&OsString> {
        let mut found = None;
        for pair in self.args.windows(2) {
            if pair[0] == "--output" {
                found = Some(&pair[1]);
            }
        }
        found
    }

    /// The working folder followed by the system's separator and `name`, as a script's
    /// `$PWD/name` reads.
    fn under_cwd(&self, name: &[u8]) -> Vec<u8> {
        [self.cwd_bytes(), MAIN_SEPARATOR_STR.as_bytes(), name].concat()
    }
}

/// Bytes as a path; a path a stand-in is given is text.
fn path_of(bytes: &[u8]) -> Result<PathBuf, String> {
    std::str::from_utf8(bytes)
        .map(PathBuf::from)
        .map_err(|_| format!("`{}` is not text", String::from_utf8_lossy(bytes)))
}

/// A count or a time: a whole number that is not negative.
fn number(bytes: &[u8]) -> Result<usize, String> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| format!("`{}` is not a number", String::from_utf8_lossy(bytes)))
}

/// An exit code.
fn code(bytes: &[u8]) -> Result<i32, String> {
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| format!("`{}` is not an exit code", String::from_utf8_lossy(bytes)))
}

/// The error of a step that cannot be done, naming what it was doing.
fn failed(what: impl std::fmt::Display) -> impl Fn(io::Error) -> String {
    move |e| format!("{what}: {e}")
}

fn to_stdout(bytes: &[u8]) -> Done {
    let mut out = io::stdout().lock();
    out.write_all(bytes)
        .and_then(|()| out.flush())
        .map_err(failed("cannot write the output"))?;
    Ok(Flow::Next)
}

fn to_stderr(bytes: &[u8]) -> Done {
    io::stderr()
        .write_all(bytes)
        .map_err(failed("cannot write the error output"))?;
    Ok(Flow::Next)
}

/// Appends `bytes` to `file`, made when missing.
fn append(file: &Path, bytes: &[u8]) -> Done {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|mut f| f.write_all(bytes))
        .map_err(failed(file.display()))?;
    Ok(Flow::Next)
}

/// Asked its version, prints the line `text` and ends with 0: when any argument is
/// `--version`, or with `first_only` when the first one is.
fn version(ctx: &Ctx, text: &[u8], first_only: bool) -> Done {
    let asked = if first_only {
        ctx.args.first().is_some_and(|a| a == "--version")
    } else {
        ctx.args.iter().any(|a| a == "--version")
    };
    if !asked {
        return Ok(Flow::Next);
    }
    to_stdout(&[text, b"\n"].concat())?;
    Ok(Flow::End(0))
}

/// Copies `dir/<key>.scip` to the output, `<key>` named by the tree as the testkit's
/// `fake_indexer` says; with `plain`, by the first line of [`INDEX_FILE`] alone.
fn copy_index(ctx: &Ctx, dir: &Path, plain: bool) -> Done {
    let mut key = first_line(Path::new(INDEX_FILE));
    if !plain {
        if Path::new(WHEN_FILE).is_file() {
            for line in whole_lines(&read_or_empty(Path::new(WHEN_FILE))) {
                let (path, other) = two_fields(line);
                if !other.is_empty() && exists(path) {
                    key = other.to_vec();
                    break;
                }
            }
        }
        if in_edited_tree(ctx) && Path::new(EDITED_FILE).is_file() {
            key = first_line(Path::new(EDITED_FILE));
        }
    }
    let name = [key.as_slice(), b".scip"].concat();
    copy_to_output(ctx, &dir.join(&*String::from_utf8_lossy(&name)))
}

/// Whether the working folder is one the engine names for an edited tree.
fn in_edited_tree(ctx: &Ctx) -> bool {
    ctx.cwd.as_deref().is_some_and(|cwd| {
        cwd.components().any(|c| {
            c.as_os_str()
                .to_str()
                .is_some_and(|name| name.starts_with(EDITED_EXPORT))
        })
    })
}

/// The first line of a file, trimmed as a script's `read -r` trims it. A file that cannot
/// be read gives nothing, and says so on the error output, as the shell does.
fn first_line(file: &Path) -> Vec<u8> {
    match fs::read(file) {
        Ok(bytes) => {
            let line = bytes.split(|&b| b == b'\n').next().unwrap_or_default();
            trim(line).to_vec()
        }
        Err(e) => {
            let _ = to_stderr(format!("leyline-stand-in: {}: {e}\n", file.display()).as_bytes());
            Vec::new()
        }
    }
}

/// A file's bytes, or nothing when it cannot be read.
fn read_or_empty(file: &Path) -> Vec<u8> {
    fs::read(file).unwrap_or_default()
}

/// The lines of `bytes` that end with a newline, without it: a script's `while read` loop
/// never sees a last line that has none.
fn whole_lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut lines: Vec<&[u8]> = bytes.split(|&b| b == b'\n').collect();
    // What follows the last newline: empty, or a line that has none.
    lines.pop();
    lines.into_iter()
}

/// Whether a byte is one a script's `read` splits on.
fn blank(b: &u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n')
}

/// `line` without blanks at either end.
fn trim(line: &[u8]) -> &[u8] {
    let start = line.iter().position(|b| !blank(b)).unwrap_or(line.len());
    let end = line
        .iter()
        .rposition(|b| !blank(b))
        .map_or(start, |i| i + 1);
    &line[start..end]
}

/// The first word of a line and the rest, as `read -r first rest` splits it.
fn two_fields(line: &[u8]) -> (&[u8], &[u8]) {
    let line = trim(line);
    match line.iter().position(blank) {
        Some(at) => (&line[..at], trim(&line[at..])),
        None => (line, b""),
    }
}

/// Whether the path the bytes name exists, a link followed, as `[ -e ]` asks.
fn exists(bytes: &[u8]) -> bool {
    path_of(bytes).is_ok_and(|p| p.exists())
}

/// Copies `from` to the output path. When there is none, or the copy fails, it says so on
/// the error output and ends with 1, as a script's `cp` would.
fn copy_to_output(ctx: &Ctx, from: &Path) -> Done {
    let Some(out) = ctx.output() else {
        to_stderr(b"leyline-stand-in: no path follows --output\n")?;
        return Ok(Flow::End(1));
    };
    match fs::copy(from, out) {
        Ok(_) => Ok(Flow::Next),
        Err(e) => {
            let why = format!("leyline-stand-in: cannot copy {}: {e}\n", from.display());
            to_stderr(why.as_bytes())?;
            Ok(Flow::End(1))
        }
    }
}

/// Writes `bytes` at the output path; ends with 1 when it cannot.
fn write_output(ctx: &Ctx, bytes: &[u8]) -> Done {
    let written = ctx.output().map(|out| fs::write(out, bytes));
    if let Some(Ok(())) = written {
        return Ok(Flow::Next);
    }
    to_stderr(b"leyline-stand-in: cannot write the output\n")?;
    Ok(Flow::End(1))
}

/// Copies the file named by the argument at `from` to the path named by the one at `to`,
/// the first argument being 1; ends with 1 when it cannot.
fn copy_argument(ctx: &Ctx, from: usize, to: usize) -> Done {
    let at = |n: usize| n.checked_sub(1).and_then(|i| ctx.args.get(i));
    if let (Some(from), Some(to)) = (at(from), at(to))
        && fs::copy(from, to).is_ok()
    {
        return Ok(Flow::Next);
    }
    to_stderr(b"leyline-stand-in: cannot copy between the arguments\n")?;
    Ok(Flow::End(1))
}

/// Fails as the indexer names a file it could not analyse: the two lines on the error
/// output, then the end with 1.
fn name_failure(ctx: &Ctx, name: &[u8], why: &[u8]) -> Done {
    let lines = [
        b"  currentFilepath: '".as_slice(),
        &ctx.under_cwd(name),
        b"',\n  error: ",
        why,
        b"\n",
    ]
    .concat();
    to_stderr(&lines)?;
    Ok(Flow::End(1))
}

/// Fails naming the first path of `list` (one a line) that the tree holds.
fn fail_if_listed(ctx: &Ctx, list: &Path, why: &[u8]) -> Done {
    if list.is_file() {
        for line in whole_lines(&read_or_empty(list)) {
            let name = trim(line);
            if !name.is_empty() && exists(name) {
                return name_failure(ctx, name, why);
            }
        }
    }
    Ok(Flow::Next)
}

/// Fails naming `NAMED` for the first line `PRESENT NAMED` of `file` where both are there.
fn fail_while(ctx: &Ctx, file: &Path, why: &[u8]) -> Done {
    if file.is_file() {
        for line in whole_lines(&read_or_empty(file)) {
            let (present, named) = two_fields(line);
            if !named.is_empty() && exists(present) && exists(named) {
                return name_failure(ctx, named, why);
            }
        }
    }
    Ok(Flow::Next)
}

/// For the first line `GONE NAMED` of `file` where `GONE` is not there: with `-` for
/// `NAMED` it fails naming nothing; when `NAMED` is there, it fails naming it.
fn fail_then(ctx: &Ctx, file: &Path, why: &[u8]) -> Done {
    if file.is_file() {
        for line in whole_lines(&read_or_empty(file)) {
            let (gone, named) = two_fields(line);
            if named.is_empty() || exists(gone) {
                continue;
            }
            if named == b"-" {
                to_stderr(b"cannot read the project\n")?;
                return Ok(Flow::End(1));
            }
            if exists(named) {
                return name_failure(ctx, named, why);
            }
        }
    }
    Ok(Flow::Next)
}

/// Runs `steps` when `yes`.
fn when(yes: bool, steps: &[Line], ctx: &Ctx) -> Done {
    if yes { run(steps, ctx) } else { Ok(Flow::Next) }
}

fn stderr_file(file: &Path) -> Done {
    to_stderr(&fs::read(file).map_err(failed(file.display()))?)
}

/// `out` on the output and `err` on the error output, in turn, `times` times.
fn both_repeat(out: &[u8], err: &[u8], times: usize) -> Done {
    for _ in 0..times {
        to_stdout(out)?;
        to_stderr(err)?;
    }
    Ok(Flow::Next)
}

fn sleep_ms(ms: usize) -> Done {
    std::thread::sleep(Duration::from_millis(u64::try_from(ms).unwrap_or(u64::MAX)));
    Ok(Flow::Next)
}

fn end_as_by_a_signal() -> Done {
    let _ = io::stdout().flush();
    needs::end_as_by_a_signal()
}

/// Writes this process's id and a newline to `file.part`, then renames it `file`.
fn write_pid(file: &Path) -> Done {
    let mut part = file.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    fs::write(&part, format!("{}\n", std::process::id())).map_err(failed(part.display()))?;
    fs::rename(&part, file).map_err(failed(file.display()))?;
    Ok(Flow::Next)
}

/// Waits until `file` exists, asking every 50 ms. Gives up and ends with 1 when the folder
/// of `file` is gone, when `watch_parent` and the process that started this one is gone,
/// or after `asks` asks.
fn wait_for(ctx: &Ctx, file: &Path, asks: usize, watch_parent: bool) -> Done {
    let folder = match file.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let mut asked = 0;
    while !file.exists() {
        if !folder.is_dir()
            || (watch_parent && !ctx.parent.as_ref().is_none_or(needs::Parent::still_running))
            || asked >= asks
        {
            return Ok(Flow::End(1));
        }
        std::thread::sleep(ASK_EVERY);
        asked += 1;
    }
    Ok(Flow::Next)
}

/// Appends each argument and a newline to `file`.
fn record_arguments(ctx: &Ctx, file: &Path) -> Done {
    let mut text = Vec::new();
    for arg in &ctx.args {
        text.extend_from_slice(arg.as_encoded_bytes());
        text.push(b'\n');
    }
    append(file, &text)
}

/// Appends the working folder, every link resolved, and a newline to `file`.
fn record_cwd(ctx: &Ctx, file: &Path) -> Done {
    append(file, &[ctx.cwd_bytes(), b"\n"].concat())
}

/// Appends each variable of the environment as `NAME=value` and a newline to `file`.
fn record_environment(file: &Path) -> Done {
    let mut text = Vec::new();
    for (name, value) in std::env::vars_os() {
        text.extend_from_slice(name.as_encoded_bytes());
        text.push(b'=');
        text.extend_from_slice(value.as_encoded_bytes());
        text.push(b'\n');
    }
    append(file, &text)
}

/// Appends the names in `dir`, those that begin with a dot included, in the order of their
/// bytes, each with a newline, to `file`.
fn record_listing(dir: &Path, file: &Path) -> Done {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).map_err(failed(dir.display()))? {
        names.push(entry.map_err(failed(dir.display()))?.file_name());
    }
    names.sort_by(|a, b| a.as_encoded_bytes().cmp(b.as_encoded_bytes()));
    let mut text = Vec::new();
    for name in names {
        text.extend_from_slice(name.as_encoded_bytes());
        text.push(b'\n');
    }
    append(file, &text)
}

/// Appends `yes` or `no` and a newline to `file`: whether `path` exists, a link followed.
fn record_exists(path: &Path, file: &Path) -> Done {
    append(file, if path.exists() { b"yes\n" } else { b"no\n" })
}

/// Copies the working folder's contents into `to`, made when missing; links are copied as
/// links.
fn copy_tree(to: &Path) -> Done {
    copy_dir(Path::new("."), to).map_err(failed(to.display()))?;
    Ok(Flow::Next)
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let at = to.join(entry.file_name());
        if kind.is_symlink() {
            needs::copy_link(&entry.path(), &at)?;
        } else if kind.is_dir() {
            copy_dir(&entry.path(), &at)?;
        } else {
            fs::copy(entry.path(), &at)?;
        }
    }
    Ok(())
}

/// Makes `file` when missing, and sets its time of change to now.
fn touch(file: &Path) -> Done {
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(file)
        .and_then(|f| f.set_modified(std::time::SystemTime::now()))
        .map_err(failed(file.display()))?;
    Ok(Flow::Next)
}

/// Opens `file` as a program that saves it does ([`needs::open_for_saving`]), writes
/// `text`, holds it open `ms` milliseconds more, then closes it.
fn save_holding(file: &Path, text: &[u8], ms: usize) -> Done {
    let mut held = needs::open_for_saving(file).map_err(failed(file.display()))?;
    held.write_all(text).map_err(failed(file.display()))?;
    held.flush().map_err(failed(file.display()))?;
    std::thread::sleep(Duration::from_millis(u64::try_from(ms).unwrap_or(u64::MAX)));
    drop(held);
    Ok(Flow::Next)
}

/// Runs `program` with the same arguments, streams and folder, and ends as it ends.
fn run_other(ctx: &Ctx, program: &Path) -> Done {
    let status = Command::new(program)
        .args(&ctx.args)
        .status()
        .map_err(failed(program.display()))?;
    match status.code() {
        Some(code) => Ok(Flow::End(code)),
        None => end_as_by_a_signal(),
    }
}

/// Writes at `at` another stand-in, whose steps are `lines`: a copy of this program, named
/// with the system's extension for a program, and its file beside it. Makes the folders.
fn write_stand_in(at: &Path, lines: &[String]) -> Done {
    let made = (|| -> io::Result<()> {
        if let Some(folder) = at.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut text = format!("{HEADER}\n");
        for line in lines {
            text.push_str(line);
            text.push('\n');
        }
        let mut steps = at.as_os_str().to_owned();
        steps.push(STEPS_SUFFIX);
        let steps = PathBuf::from(steps);
        fs::write(&steps, text)?;
        let mut program = at.as_os_str().to_owned();
        program.push(std::env::consts::EXE_SUFFIX);
        place_copy(Path::new(&program), &steps)
    })();
    made.map_err(failed(at.display()))?;
    Ok(Flow::Next)
}

/// Puts at `to` a copy of this program whose trailer names `steps`: written under a new
/// name and renamed over `to`, so that a program that runs from `to` is never written into.
fn place_copy(to: &Path, steps: &Path) -> io::Result<()> {
    let own = needs::real_path(&std::env::current_exe()?)?;
    let mut part = to.as_os_str().to_owned();
    part.push(format!(".{}.part", std::process::id()));
    let part = PathBuf::from(part);
    // A copy keeps the program's rights, the right to run included.
    fs::copy(&own, &part)?;
    let mut copy = OpenOptions::new().write(true).open(&part)?;
    if let Some(old) = trailer_of(&own)? {
        copy.set_len(old.program_len)?;
    }
    copy.seek(SeekFrom::End(0))?;
    copy.write_all(&trailer(steps)?)?;
    drop(copy);
    fs::rename(&part, to)
}

/// Reads a line from the input; when none can be read to its newline, writes the line
/// `text` on the error output and ends with `code`.
fn read_line_or(text: &[u8], code: i32) -> Done {
    let mut input = io::stdin().lock();
    let mut byte = [0u8];
    loop {
        match input.read(&mut byte) {
            Ok(1) if byte[0] == b'\n' => return Ok(Flow::Next),
            Ok(1) => {}
            Ok(_) | Err(_) => break,
        }
    }
    to_stderr(&[text, b"\n"].concat())?;
    Ok(Flow::End(code))
}

/// Takes away this program's own right to be run (its copy's, not any other's).
fn drop_own_right_to_run() -> Done {
    let own = std::env::current_exe()
        .and_then(|p| needs::real_path(&p))
        .map_err(failed("cannot find itself"))?;
    needs::drop_right_to_run(&own).map_err(failed(own.display()))?;
    Ok(Flow::Next)
}
