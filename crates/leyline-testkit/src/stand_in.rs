//! Stand-ins for the programs the engine runs (an indexer, an installer, a helper), the same
//! on every system.
//!
//! A [`StandIn`] is a list of steps. [`StandIn::write`] puts a copy of the stand-in program
//! (`src/bin/leyline-stand-in.rs`, which the build script compiles) at `dir/name`, with the
//! system's extension for a program, and beside it the file that says what that copy does.
//! A copy that a test puts elsewhere with [`copy_stand_in`] still reads that file: each copy
//! ends with its path.
//! The copy runs its steps in order: a step lets the next one run or ends the program with
//! a code, and when every step has run it ends with 0. When it cannot do what its file says
//! (no file beside it, a step that cannot be done), it says so on its error output and ends
//! with a code that is neither 0 nor 1.
//!
//! Text arguments may hold `{cwd}` and `{cwd_parent}`, which the program replaces with the
//! folder it runs in and that folder's parent. Relative paths are read from that folder.
//! Paths are text.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// The stand-in program, as the build script compiled it.
const PROGRAM: &str = env!("LEYLINE_STAND_IN");
/// The first line of the file beside a copy; the program reads the same.
const HEADER: &str = "leyline-stand-in 1";
/// What follows a stand-in's name in the name of its file.
const STEPS_SUFFIX: &str = ".stand-in";
/// The first argument with which the stand-in program places a copy of itself instead of
/// running steps; the program reads the same. A test passes it only to check that a stand-in
/// started with it in a later place still runs its steps.
#[doc(hidden)]
pub const PLACE_A_COPY: &str = "\u{1}leyline-stand-in: place a copy";

/// A stand-in program being described, step by step; see the module's comment.
pub struct StandIn {
    dir: PathBuf,
    name: String,
    lines: Vec<String>,
}

impl StandIn {
    /// A stand-in to be written at `dir/name` (with the system's extension for a program)
    /// that does nothing yet.
    pub fn new(dir: &Path, name: &str) -> StandIn {
        assert!(
            !name.is_empty() && !name.contains(['/', '\\']),
            "a stand-in's name is a file name: {name:?}"
        );
        StandIn {
            dir: dir.to_path_buf(),
            name: name.to_string(),
            lines: Vec::new(),
        }
    }

    /// Writes the program and its file, and answers the program's path, to hand the engine.
    /// Both are written under new names and renamed into place, so that a copy running from
    /// that path is never written into (on Windows a running program cannot be replaced at
    /// all: write a stand-in that must change while it runs under a new name).
    pub fn write(&self) -> PathBuf {
        let program = self
            .dir
            .join(format!("{}{}", self.name, std::env::consts::EXE_SUFFIX));
        let steps = self.dir.join(format!("{}{STEPS_SUFFIX}", self.name));
        place(&steps, |part| std::fs::write(part, self.text()));
        place_program(&program, &steps);
        program
    }

    /// The text of the file beside the program.
    fn text(&self) -> String {
        let mut text = format!("{HEADER}\n");
        for line in &self.lines {
            text.push_str(line);
            text.push('\n');
        }
        text
    }

    /// Adds the step `name` with `args`.
    fn step(&mut self, name: &str, args: &[&[u8]]) -> &mut Self {
        self.lines.push(line(name, args));
        self
    }

    /// Adds the step `name` with `args` and the steps `body` adds, which it holds.
    fn block(&mut self, name: &str, args: &[&[u8]], body: impl FnOnce(&mut StandIn)) -> &mut Self {
        let mut inner = StandIn::new(&self.dir, &self.name);
        body(&mut inner);
        self.lines.push(format!("{} {{", line(name, args)));
        self.lines.extend(inner.lines);
        self.lines.push("}".to_string());
        self
    }

    /// When any argument is `--version`, prints the line `text` (with a newline) and ends
    /// with 0.
    pub fn version(&mut self, text: &str) -> &mut Self {
        self.step("version", &[text.as_bytes()])
    }

    /// When the first argument is `--version`, prints the line `text` (with a newline) and
    /// ends with 0.
    pub fn version_first(&mut self, text: &str) -> &mut Self {
        self.step("version_first", &[text.as_bytes()])
    }

    /// Appends the line `run` to `file`, made when missing.
    pub fn log(&mut self, file: &Path) -> &mut Self {
        self.step("log", &[path(file)])
    }

    /// Copies `dir/<key>.scip` to the path after `--output`, `<key>` named by the tree as
    /// [`crate::fake_indexer`] says (`.fake-index.pyi`, `.fake-index-when.pyi`, and in an
    /// edited tree [`crate::EDITED_INDEX_FILE`]). When there is no such path or the copy
    /// fails, it says so on the error output and ends with 1.
    pub fn copy_index(&mut self, dir: &Path) -> &mut Self {
        self.step("copy_index", &[path(dir)])
    }

    /// As [`StandIn::copy_index`], `<key>` being the first line of `.fake-index.pyi` alone.
    pub fn copy_index_plain(&mut self, dir: &Path) -> &mut Self {
        self.step("copy_index_plain", &[path(dir)])
    }

    /// Copies `file` to the path after `--output`; ends with 1 when it cannot.
    pub fn copy_file(&mut self, file: &Path) -> &mut Self {
        self.step("copy_file", &[path(file)])
    }

    /// Writes exactly `bytes` at the path after `--output`; ends with 1 when it cannot.
    pub fn write_output(&mut self, bytes: &[u8]) -> &mut Self {
        self.step("write_output", &[bytes])
    }

    /// Copies the file named by the argument at position `from` to the path named by the
    /// one at `to`, the first argument being 1 (as `$1` in a script); ends with 1 when it
    /// cannot.
    pub fn copy_argument(&mut self, from: usize, to: usize) -> &mut Self {
        self.step(
            "copy_argument",
            &[from.to_string().as_bytes(), to.to_string().as_bytes()],
        )
    }

    /// When `list_file` is a file, fails naming its first line (trimmed) that names a path
    /// that exists, as the indexer names a file it could not analyse: on the error output
    /// `  currentFilepath: '<folder>/<path>',` and `  error: <why>`, then the end with 1.
    /// Only lines that end with a newline are read.
    pub fn fail_if_listed(&mut self, list_file: &Path, why: &str) -> &mut Self {
        self.step("fail_if_listed", &[path(list_file), why.as_bytes()])
    }

    /// When `file` is a file, for its first line `PRESENT NAMED` where both paths exist,
    /// fails naming `NAMED` as [`StandIn::fail_if_listed`] does, with [`crate::PICKY_WHY`].
    pub fn fail_while(&mut self, file: &Path) -> &mut Self {
        self.step("fail_while", &[path(file), crate::PICKY_WHY.as_bytes()])
    }

    /// When `file` is a file, for its first line `GONE NAMED` where `GONE` does not exist:
    /// with `-` for `NAMED`, writes the line `cannot read the project` on the error output
    /// and ends with 1; when `NAMED` exists, fails naming it as [`StandIn::fail_if_listed`]
    /// does, with [`crate::PICKY_WHY`]. A line where neither holds is passed over.
    pub fn fail_then(&mut self, file: &Path) -> &mut Self {
        self.step("fail_then", &[path(file), crate::PICKY_WHY.as_bytes()])
    }

    /// Runs the steps `steps` adds when `at` exists (a link followed).
    pub fn if_exists(&mut self, at: &Path, steps: impl FnOnce(&mut StandIn)) -> &mut Self {
        self.block("if_exists", &[path(at)], steps)
    }

    /// Runs the steps `steps` adds when any argument is exactly `arg`.
    pub fn if_argument(&mut self, arg: &str, steps: impl FnOnce(&mut StandIn)) -> &mut Self {
        self.block("if_argument", &[arg.as_bytes()], steps)
    }

    /// Runs the steps `steps` adds when `at` does not exist.
    pub fn unless_exists(&mut self, at: &Path, steps: impl FnOnce(&mut StandIn)) -> &mut Self {
        self.block("unless_exists", &[path(at)], steps)
    }

    /// Writes exactly `text` on the error output.
    pub fn stderr(&mut self, text: &str) -> &mut Self {
        self.step("stderr", &[text.as_bytes()])
    }

    /// Writes exactly `text` on the output.
    pub fn stdout(&mut self, text: &str) -> &mut Self {
        self.step("stdout", &[text.as_bytes()])
    }

    /// Writes the bytes of `file` on the error output.
    pub fn stderr_file(&mut self, file: &Path) -> &mut Self {
        self.step("stderr_file", &[path(file)])
    }

    /// Writes `text` `times` times on the error output.
    pub fn stderr_repeat(&mut self, text: &str, times: usize) -> &mut Self {
        self.step(
            "stderr_repeat",
            &[text.as_bytes(), times.to_string().as_bytes()],
        )
    }

    /// Writes `out` on the output, then `err` on the error output, `times` times.
    pub fn both_repeat(&mut self, out: &str, err: &str, times: usize) -> &mut Self {
        self.step(
            "both_repeat",
            &[out.as_bytes(), err.as_bytes(), times.to_string().as_bytes()],
        )
    }

    /// Ends the program with `code`.
    pub fn exit(&mut self, code: i32) -> &mut Self {
        self.step("exit", &[code.to_string().as_bytes()])
    }

    /// Waits `ms` milliseconds.
    pub fn sleep_ms(&mut self, ms: u64) -> &mut Self {
        self.step("sleep_ms", &[ms.to_string().as_bytes()])
    }

    /// Ends the program as a signal ends one: on Unix it kills itself with `SIGKILL`. A
    /// system without signals ends it with 1.
    pub fn end_as_by_a_signal(&mut self) -> &mut Self {
        self.step("end_as_by_a_signal", &[])
    }

    /// Writes the program's process id and a newline to `file.part`, then renames that to
    /// `file`, so that a reader never sees it half written.
    pub fn write_pid(&mut self, file: &Path) -> &mut Self {
        self.step("write_pid", &[path(file)])
    }

    /// Waits until `file` exists, asking every 50 ms. Gives up and ends with 1 when the
    /// folder of `file` is gone, when `watch_parent` and the process that started the
    /// program is gone, or after `asks` asks.
    pub fn wait_for(&mut self, file: &Path, asks: usize, watch_parent: bool) -> &mut Self {
        let watch: &[u8] = if watch_parent { b"1" } else { b"0" };
        self.step(
            "wait_for",
            &[path(file), asks.to_string().as_bytes(), watch],
        )
    }

    /// Appends each argument and a newline to `file`.
    pub fn record_arguments(&mut self, file: &Path) -> &mut Self {
        self.step("record_arguments", &[path(file)])
    }

    /// Appends the folder the program runs in (every link resolved, as `pwd -P` gives it)
    /// and a newline to `file`.
    pub fn record_cwd(&mut self, file: &Path) -> &mut Self {
        self.step("record_cwd", &[path(file)])
    }

    /// Appends each variable of the program's environment as `NAME=value` and a newline
    /// to `file`, in the order the program was given them.
    pub fn record_environment(&mut self, file: &Path) -> &mut Self {
        self.step("record_environment", &[path(file)])
    }

    /// Appends the names in `dir` (those that begin with a dot too, as `ls -A` lists them),
    /// in the order of their bytes, each with a newline, to `file`.
    pub fn record_listing(&mut self, dir: &Path, file: &Path) -> &mut Self {
        self.step("record_listing", &[path(dir), path(file)])
    }

    /// Appends `yes` or `no` and a newline to `file`: whether `at` exists (a link followed).
    pub fn record_exists(&mut self, at: &Path, file: &Path) -> &mut Self {
        self.step("record_exists", &[path(at), path(file)])
    }

    /// Copies what the folder the program runs in holds into `to`, made when missing, as
    /// `cp -R . to` does: links are copied as links.
    pub fn copy_tree(&mut self, to: &Path) -> &mut Self {
        self.step("copy_tree", &[path(to)])
    }

    /// Makes `file` when missing and sets its time of change to now.
    pub fn touch(&mut self, file: &Path) -> &mut Self {
        self.step("touch", &[path(file)])
    }

    /// Saves `file` as an editor does: opens it for writing, made when missing and emptied,
    /// writes `text`, and holds it open `ms` milliseconds more before it closes it. On
    /// Windows the file is opened sharing nothing, so that no other program can open it
    /// while it is held; Unix has no such hold, and others may read it meanwhile.
    pub fn save_holding(&mut self, file: &Path, text: &str, ms: u64) -> &mut Self {
        self.step(
            "save_holding",
            &[path(file), text.as_bytes(), ms.to_string().as_bytes()],
        )
    }

    /// Runs `program` with the same arguments, streams, folder and environment, and ends
    /// as it ends (as by a signal when a signal ended it).
    pub fn run_other(&mut self, program: &Path) -> &mut Self {
        self.step("run_other", &[path(program)])
    }

    /// Makes the folders of `at`, and writes there the stand-in `other` as
    /// [`StandIn::write`] would write it at `at` (with the system's extension for a
    /// program): what an installer does.
    pub fn write_stand_in(&mut self, at: &Path, other: &StandIn) -> &mut Self {
        self.lines
            .push(format!("{} {{", line("write_stand_in", &[path(at)])));
        self.lines.extend(other.lines.iter().cloned());
        self.lines.push("}".to_string());
        self
    }

    /// Reads a line from the input; when none can be read to its newline, writes the line
    /// `text` (with a newline) on the error output and ends with `code`.
    pub fn read_line_or(&mut self, text: &str, code: i32) -> &mut Self {
        self.step(
            "read_line_or",
            &[text.as_bytes(), code.to_string().as_bytes()],
        )
    }

    /// Takes away the program's own right to be run: its copy's, no other file's. On Unix
    /// it clears the copy's execute bits; a system whose files have no mode does nothing.
    pub fn drop_own_right_to_run(&mut self) -> &mut Self {
        self.step("drop_own_right_to_run", &[])
    }
}

/// Writes a stand-in at `dir/helper` that does nothing and ends with 0, and answers its
/// path: a helper program for the engine to find, which the stand-in indexers never run.
pub fn helper_program(dir: &Path) -> PathBuf {
    StandIn::new(dir, "helper").write()
}

/// A path as an argument of a step: a stand-in's paths are text.
fn path(path: &Path) -> &[u8] {
    path.to_str()
        .unwrap_or_else(|| panic!("a stand-in's path is text: {}", path.display()))
        .as_bytes()
}

/// One line of the file: the step's name, then each argument after a space as `=` and its
/// bytes, every byte that is not printable ASCII, and `%`, written as `%` and two hex digits.
fn line(name: &str, args: &[&[u8]]) -> String {
    let mut text = name.to_string();
    for arg in args {
        text.push_str(" =");
        for &b in *arg {
            if b.is_ascii_graphic() && b != b'%' {
                text.push(char::from(b));
            } else {
                text.push_str(&format!("%{b:02X}"));
            }
        }
    }
    text
}

/// Puts at `to` a copy of the stand-in at `from`, which does what that one does (it reads
/// the file beside `from`, also when that file is written again), and answers `to`. A test
/// that needs a stand-in under another name or in another folder copies it with this, never
/// with `std::fs::copy`: see [`place_program`].
pub fn copy_stand_in(from: &Path, to: &Path) -> PathBuf {
    let name = from
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_else(|| panic!("a stand-in's name is text: {}", from.display()));
    let suffix = std::env::consts::EXE_SUFFIX;
    let stem = match name.len().checked_sub(suffix.len()) {
        Some(at) if !suffix.is_empty() && name[at..].eq_ignore_ascii_case(suffix) => &name[..at],
        _ => name,
    };
    place_program(to, &from.with_file_name(format!("{stem}{STEPS_SUFFIX}")));
    to.to_path_buf()
}

/// Has the built stand-in program put at `at` a copy of itself whose file is `steps`.
///
/// The test process never opens a program file for writing. It has many threads: a child
/// that another thread starts while a file is open for writing holds that file open until
/// it replaces itself, and Linux refuses to start a program that any process holds open for
/// writing ("Text file busy"). The program does the copy in a process of its own, with one
/// thread that starts nothing, and has ended before the copy is run. It is started from
/// the path the build gave it, which no one writes, and it writes only `at` (through a new
/// file renamed into place), so nothing that runs is written into.
fn place_program(at: &Path, steps: &Path) {
    let steps = std::path::absolute(steps).expect("an absolute path for a stand-in's file");
    let placed = std::process::Command::new(PROGRAM)
        .arg(PLACE_A_COPY)
        .arg(at)
        .arg(&steps)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("start the stand-in program {PROGRAM}: {e}"));
    assert!(
        placed.status.success(),
        "put a stand-in at {}: {}",
        at.display(),
        String::from_utf8_lossy(&placed.stderr).trim_end()
    );
}

/// Writes `path` through `write` into a new file beside it, then renames that over `path`.
fn place(path: &Path, write: impl FnOnce(&Path) -> std::io::Result<()>) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let mut part = path.as_os_str().to_owned();
    part.push(format!(
        ".{}-{}.part",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let part = PathBuf::from(part);
    write(&part).unwrap_or_else(|e| panic!("write {}: {e}", part.display()));
    std::fs::rename(&part, path)
        .unwrap_or_else(|e| panic!("put a stand-in at {}: {e}", path.display()));
}
