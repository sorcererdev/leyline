//! The stand-in program: each step, run in a written stand-in, and how a copy finds the
//! file that says what it does.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

use sorcerer_leyline_platform::paths::canonical;
use sorcerer_leyline_platform::process::ended_by_signal;
use sorcerer_leyline_platform::testing::{
    cannot_here, folder_named_not_utf8, is_running, link_to, mode_of, not_run,
};
use sorcerer_leyline_testkit::stand_in::PLACE_A_COPY;
use sorcerer_leyline_testkit::{StandIn, copy_stand_in, helper_program};
use tempfile::TempDir;

/// The variable that makes a copy of this test binary play the parent of a stand-in.
const PARENT_VAR: &str = "LEYLINE_STAND_IN_TEST_PARENT";

/// A folder for a test: `tools` for the stand-ins, `tree` to run them in.
struct Place {
    _root: TempDir,
    tools: PathBuf,
    tree: PathBuf,
}

impl Place {
    fn new() -> Place {
        let root = TempDir::new().unwrap();
        let real = canonical(root.path()).unwrap();
        let (tools, tree) = (real.join("tools"), real.join("tree"));
        fs::create_dir(&tools).unwrap();
        fs::create_dir(&tree).unwrap();
        Place {
            _root: root,
            tools,
            tree,
        }
    }

    fn stand_in(&self, name: &str) -> StandIn {
        StandIn::new(&self.tools, name)
    }

    /// Writes `text` at `rel` in the tree.
    fn put(&self, rel: &str, text: &str) {
        let at = self.tree.join(rel);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }

    fn output_file(&self) -> PathBuf {
        self.tools.join("out")
    }

    /// Runs `program` in the tree with `args`, its input empty.
    fn run(&self, program: &Path, args: &[&str]) -> Output {
        run_in(program, &self.tree, args)
    }

    /// Runs `program` in the tree with `--output` and the output file after `args`.
    fn run_with_output(&self, program: &Path, args: &[&str]) -> Output {
        let out = self.output_file();
        let mut all: Vec<&str> = args.to_vec();
        all.extend(["--output", out.to_str().unwrap()]);
        self.run(program, &all)
    }
}

fn run_in(program: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|e| panic!("run {}: {e}", program.display()))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The exit code, the output and the error output.
fn seen(out: &Output) -> (Option<i32>, String, String) {
    (out.status.code(), text(&out.stdout), text(&out.stderr))
}

/// Waits up to ten seconds for `file` to exist, then answers its text.
fn wait_for_file(file: &Path) -> String {
    let start = Instant::now();
    while !file.exists() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "no {}",
            file.display()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::read_to_string(file).unwrap()
}

#[test]
fn version_prints_its_line_when_any_argument_asks() {
    let p = Place::new();
    let program = p.stand_in("v").version("fake 1.0").exit(3).write();
    assert_eq!(
        seen(&p.run(&program, &["a", "--version"])),
        (Some(0), "fake 1.0\n".to_string(), String::new())
    );
    assert_eq!(p.run(&program, &["a"]).status.code(), Some(3));
}

#[test]
fn version_first_answers_only_when_the_first_argument_asks() {
    let p = Place::new();
    let program = p.stand_in("v").version_first("v1").exit(3).write();
    assert_eq!(
        seen(&p.run(&program, &["--version", "x"])),
        (Some(0), "v1\n".to_string(), String::new())
    );
    assert_eq!(p.run(&program, &["x", "--version"]).status.code(), Some(3));
}

#[test]
fn log_appends_the_line_run() {
    let p = Place::new();
    let log = p.tools.join("runs.log");
    let program = p.stand_in("l").log(&log).write();
    for _ in 0..2 {
        assert_eq!(
            seen(&p.run(&program, &[])),
            (Some(0), String::new(), String::new())
        );
    }
    assert_eq!(fs::read_to_string(&log).unwrap(), "run\nrun\n");
}

#[test]
fn copy_index_copies_the_index_the_tree_names() {
    let p = Place::new();
    for key in ["plain", "chosen", "edited"] {
        fs::write(p.tools.join(format!("{key}.scip")), format!("index {key}")).unwrap();
    }
    let program = p.stand_in("c").copy_index(&p.tools).exit(4).write();
    p.put(".fake-index.pyi", "  plain  \nignored\n");
    let out = p.run_with_output(&program, &[]);
    assert_eq!(out.status.code(), Some(4), "{}", text(&out.stderr));
    assert_eq!(fs::read_to_string(p.output_file()).unwrap(), "index plain");
    // The first line of the rules whose path the tree holds names the index; a line
    // without a key, or a last line without a newline, is not read.
    p.put(
        ".fake-index-when.pyi",
        "gone.py edited\nhere.py\nhere.py chosen\n",
    );
    p.put("here.py", "");
    p.run_with_output(&program, &[]);
    assert_eq!(fs::read_to_string(p.output_file()).unwrap(), "index chosen");
    p.put(".fake-index-when.pyi", "gone.py edited\nhere.py chosen");
    p.run_with_output(&program, &[]);
    assert_eq!(fs::read_to_string(p.output_file()).unwrap(), "index plain");
    // In an edited tree the edited file names it; elsewhere that file is not read.
    p.put(".fake-index-edited.pyi", "edited\n");
    p.run_with_output(&program, &[]);
    assert_eq!(fs::read_to_string(p.output_file()).unwrap(), "index plain");
    let edited = p.tree.join("export-edited-abc");
    fs::create_dir(&edited).unwrap();
    fs::write(edited.join(".fake-index.pyi"), "plain\n").unwrap();
    fs::write(edited.join(".fake-index-edited.pyi"), "edited\n").unwrap();
    let out_path = p.output_file();
    run_in(&program, &edited, &["--output", out_path.to_str().unwrap()]);
    assert_eq!(fs::read_to_string(&out_path).unwrap(), "index edited");
    // No index of that name, or no `--output`: it fails with 1.
    p.put(".fake-index-when.pyi", "");
    p.put(".fake-index.pyi", "missing\n");
    let out = p.run_with_output(&program, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("missing.scip"),
        "{}",
        text(&out.stderr)
    );
    p.put(".fake-index.pyi", "plain\n");
    assert_eq!(p.run(&program, &[]).status.code(), Some(1));
}

#[test]
fn copy_index_plain_reads_the_first_file_alone() {
    let p = Place::new();
    for key in ["plain", "chosen"] {
        fs::write(p.tools.join(format!("{key}.scip")), key).unwrap();
    }
    let program = p.stand_in("c").copy_index_plain(&p.tools).write();
    p.put(".fake-index.pyi", "plain\n");
    p.put(".fake-index-when.pyi", "here.py chosen\n");
    p.put("here.py", "");
    assert_eq!(p.run_with_output(&program, &[]).status.code(), Some(0));
    assert_eq!(fs::read_to_string(p.output_file()).unwrap(), "plain");
}

#[test]
fn copy_file_copies_a_file_to_the_output() {
    let p = Place::new();
    let file = p.tools.join("index.scip");
    fs::write(&file, b"\x00\x01index").unwrap();
    let program = p.stand_in("c").copy_file(&file).write();
    assert_eq!(p.run_with_output(&program, &[]).status.code(), Some(0));
    assert_eq!(fs::read(p.output_file()).unwrap(), b"\x00\x01index");
    let missing = p.stand_in("m").copy_file(&p.tools.join("none")).write();
    assert_eq!(p.run_with_output(&missing, &[]).status.code(), Some(1));
}

/// Every byte, an escape character, 300 two-byte characters and three megabytes of filler.
fn awkward_bytes() -> Vec<u8> {
    let mut bytes: Vec<u8> = (0..=255).collect();
    bytes.extend(b"\x1b[1m%41 =x { } %\r\n");
    bytes.extend("é".repeat(300).as_bytes());
    bytes.extend(std::iter::repeat_n(b'x', 3 << 20));
    bytes
}

#[test]
fn write_output_writes_exactly_the_bytes_whatever_they_are() {
    let p = Place::new();
    let bytes = awkward_bytes();
    let program = p.stand_in("w").write_output(&bytes).write();
    assert_eq!(p.run_with_output(&program, &[]).status.code(), Some(0));
    assert!(
        fs::read(p.output_file()).unwrap() == bytes,
        "the bytes differ"
    );
    assert_eq!(p.run(&program, &[]).status.code(), Some(1), "no --output");
}

#[test]
fn copy_argument_copies_between_arguments_by_position() {
    let p = Place::new();
    let (from, to) = (p.tools.join("from"), p.tools.join("to"));
    fs::write(&from, "copied").unwrap();
    let program = p.stand_in("a").copy_argument(2, 4).write();
    let args = ["x", from.to_str().unwrap(), "y", to.to_str().unwrap()];
    assert_eq!(p.run(&program, &args).status.code(), Some(0));
    assert_eq!(fs::read_to_string(&to).unwrap(), "copied");
    assert_eq!(p.run(&program, &args[..3]).status.code(), Some(1));
}

/// The two lines with which the indexer names a file of the tree it could not analyse.
fn naming(p: &Place, name: &str, why: &str) -> String {
    let at = format!("{}{}{name}", p.tree.display(), std::path::MAIN_SEPARATOR);
    format!("  currentFilepath: '{at}',\n  error: {why}\n")
}

#[test]
fn fail_if_listed_names_the_first_listed_path_the_tree_holds() {
    let p = Place::new();
    let list = Path::new(".fake-fails.pyi");
    let program = p
        .stand_in("f")
        .fail_if_listed(list, "Error: boom")
        .exit(5)
        .write();
    assert_eq!(p.run(&program, &[]).status.code(), Some(5), "no list");
    p.put("a.py", "");
    p.put("b.py", "");
    p.put(".fake-fails.pyi", "gone.py\n\n  a.py  \nb.py\n");
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(1), String::new(), naming(&p, "a.py", "Error: boom"))
    );
    // A last line without a newline is not read.
    p.put(".fake-fails.pyi", "gone.py\nb.py");
    assert_eq!(p.run(&program, &[]).status.code(), Some(5));
}

#[test]
fn fail_while_names_the_second_path_while_both_are_there() {
    let p = Place::new();
    let program = p
        .stand_in("f")
        .fail_while(Path::new(".fake-while.pyi"))
        .exit(5)
        .write();
    p.put("a.py", "");
    p.put("b.py", "");
    p.put(
        ".fake-while.pyi",
        "a.py\ngone.py b.py\na.py gone.py\n a.py   b.py \n",
    );
    let why = sorcerer_leyline_testkit::PICKY_WHY;
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(1), String::new(), naming(&p, "b.py", why))
    );
    fs::remove_file(p.tree.join("a.py")).unwrap();
    assert_eq!(p.run(&program, &[]).status.code(), Some(5));
}

#[test]
fn fail_then_names_what_is_there_once_the_first_is_gone() {
    let p = Place::new();
    let program = p
        .stand_in("f")
        .fail_then(Path::new(".fake-then.pyi"))
        .exit(5)
        .write();
    p.put("a.py", "");
    p.put("b.py", "");
    p.put(
        ".fake-then.pyi",
        "a.py b.py\ngone.py\ngone.py other.py\ngone.py b.py\n",
    );
    let why = sorcerer_leyline_testkit::PICKY_WHY;
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(1), String::new(), naming(&p, "b.py", why))
    );
    p.put(".fake-then.pyi", "a.py b.py\ngone.py -\n");
    assert_eq!(
        seen(&p.run(&program, &[])),
        (
            Some(1),
            String::new(),
            "cannot read the project\n".to_string()
        )
    );
    p.put(".fake-then.pyi", "a.py b.py\n");
    assert_eq!(p.run(&program, &[]).status.code(), Some(5));
}

#[test]
fn if_exists_runs_its_steps_only_when_the_path_exists() {
    let p = Place::new();
    let program = p
        .stand_in("i")
        .if_exists(Path::new("here"), |s| {
            s.stdout("here\n").exit(6);
        })
        .stdout("after\n")
        .write();
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(0), "after\n".to_string(), String::new())
    );
    p.put("here", "");
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(6), "here\n".to_string(), String::new())
    );
}

#[test]
fn if_argument_runs_its_steps_only_when_an_argument_is_exactly_that() {
    let p = Place::new();
    let program = p
        .stand_in("a")
        .if_argument("--version", |s| {
            s.stdout("asked\n").exit(4);
        })
        .stdout("after\n")
        .write();
    for args in [&[][..], &["--versions"], &["-version", "x"]] {
        assert_eq!(
            seen(&p.run(&program, args)),
            (Some(0), "after\n".to_string(), String::new()),
            "{args:?}"
        );
    }
    for args in [&["--version"][..], &["x", "--version", "y"]] {
        assert_eq!(
            seen(&p.run(&program, args)),
            (Some(4), "asked\n".to_string(), String::new()),
            "{args:?}"
        );
    }
}

/// While the file is held, a read of it gives the whole text or is refused, never a part
/// of it: it is written before it is held. Once the stand-in has ended, the file holds
/// the text and can be opened again, also for writing.
#[test]
fn save_holding_writes_the_text_and_holds_the_file_for_the_time_given() {
    let p = Place::new();
    let file = p.tree.join("saved.txt");
    fs::write(&file, "an older and longer text\n").unwrap();
    let text = "saved\n";
    let program = p.stand_in("saver").save_holding(&file, text, 1500).write();
    let start = Instant::now();
    let mut child = Command::new(&program)
        .current_dir(&p.tree)
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if let Ok(read) = fs::read_to_string(&file)
            && !read.is_empty()
        {
            assert!(read == text || read.starts_with("an older"), "{read:?}");
        }
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "the stand-in did not end"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status.code(), Some(0));
    assert!(start.elapsed() >= Duration::from_millis(1500));
    assert_eq!(fs::read_to_string(&file).unwrap(), text);
    fs::write(&file, "again\n").unwrap();
}

#[test]
fn unless_exists_runs_its_steps_only_when_the_path_does_not_exist() {
    let p = Place::new();
    let program = p
        .stand_in("u")
        .unless_exists(Path::new("here"), |s| {
            s.stdout("missing\n");
        })
        .stdout("after\n")
        .write();
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(0), "missing\nafter\n".to_string(), String::new())
    );
    p.put("here", "");
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(0), "after\n".to_string(), String::new())
    );
}

#[test]
fn stderr_and_stdout_write_exactly_the_text_with_the_folder_filled_in() {
    let p = Place::new();
    let odd = format!("\x1b[1m%41 =x {{ }} %\r\n\t{}", "é".repeat(300));
    let program = p
        .stand_in("s")
        .stdout(&odd)
        .stderr(&odd)
        .stderr("at {cwd} in {cwd_parent}\n")
        .write();
    let out = p.run(&program, &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text(&out.stdout), odd);
    let parent = p.tree.parent().unwrap().display();
    let at = format!("at {} in {parent}\n", p.tree.display());
    assert_eq!(text(&out.stderr), format!("{odd}{at}"));
}

#[test]
fn stderr_file_writes_the_bytes_of_a_file() {
    let p = Place::new();
    let file = p.tools.join("said");
    fs::write(&file, b"first\n\x1b[1mlast\n").unwrap();
    let program = p.stand_in("s").stderr_file(&file).write();
    let out = p.run(&program, &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stderr, b"first\n\x1b[1mlast\n");
}

#[test]
fn stderr_repeat_writes_the_text_so_many_times() {
    let p = Place::new();
    let program = p
        .stand_in("s")
        .stderr_repeat("x", 3 << 20)
        .stderr("\nend\n")
        .write();
    let out = p.run(&program, &[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stderr.len(), (3 << 20) + 5);
    assert!(out.stderr.ends_with(b"xx\nend\n"));
}

#[test]
fn both_repeat_writes_the_two_streams_in_turn() {
    let p = Place::new();
    let program = p.stand_in("b").both_repeat("o", "e\n", 3).write();
    let out = p.run(&program, &[]);
    assert_eq!(
        seen(&out),
        (Some(0), "ooo".to_string(), "e\ne\ne\n".to_string())
    );
    // Both to one file: in turn.
    let file = p.tools.join("both");
    let f = fs::File::create(&file).unwrap();
    let status = Command::new(&program)
        .stdout(f.try_clone().unwrap())
        .stderr(f)
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(fs::read_to_string(&file).unwrap(), "oe\noe\noe\n");
}

#[test]
fn exit_ends_with_its_code_and_runs_nothing_after() {
    let p = Place::new();
    let program = p.stand_in("e").exit(7).stdout("never").write();
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(7), String::new(), String::new())
    );
}

#[test]
fn sleep_ms_waits_so_long() {
    let p = Place::new();
    let program = p.stand_in("s").sleep_ms(300).write();
    let start = Instant::now();
    assert_eq!(p.run(&program, &[]).status.code(), Some(0));
    assert!(start.elapsed() >= Duration::from_millis(300));
}

#[test]
fn end_as_by_a_signal_ends_the_program_as_a_signal_would() {
    let p = Place::new();
    let program = p
        .stand_in("k")
        .stdout("before\n")
        .end_as_by_a_signal()
        .exit(0)
        .write();
    let out = p.run(&program, &[]);
    assert_eq!(text(&out.stdout), "before\n");
    if out.status.code().is_none() {
        assert!(ended_by_signal(out.status), "{}", out.status);
    } else {
        assert_eq!(out.status.code(), Some(1));
        cannot_here(
            "end_as_by_a_signal_ends_the_program_as_a_signal_would",
            "the system has no signals; the stand-in ends with 1",
        );
    }
}

#[test]
fn write_pid_writes_the_programs_id_whole() {
    let p = Place::new();
    let pid = p.tools.join("pid");
    let program = p.stand_in("p").write_pid(&pid).write();
    let child = Command::new(&program).current_dir(&p.tree).spawn().unwrap();
    let id = child.id();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(fs::read_to_string(&pid).unwrap(), format!("{id}\n"));
    assert!(!p.tools.join("pid.part").exists());
}

#[test]
fn wait_for_goes_on_once_the_file_exists() {
    let p = Place::new();
    let (pid, go) = (p.tools.join("pid"), p.tools.join("go"));
    let program = p
        .stand_in("w")
        .write_pid(&pid)
        .wait_for(&go, 600, true)
        .exit(5)
        .write();
    let mut child = Command::new(&program).current_dir(&p.tree).spawn().unwrap();
    wait_for_file(&pid);
    std::thread::sleep(Duration::from_millis(200));
    assert!(child.try_wait().unwrap().is_none(), "it did not wait");
    fs::write(&go, "").unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(5));
}

#[test]
fn wait_for_ends_with_1_within_a_second_of_its_folder_being_removed() {
    let p = Place::new();
    let holder = p.tools.join("holder");
    fs::create_dir(&holder).unwrap();
    let program = p
        .stand_in("w")
        .write_pid(&holder.join("pid"))
        .wait_for(&holder.join("go"), 600, false)
        .exit(5)
        .write();
    let mut child = Command::new(&program).current_dir(&p.tree).spawn().unwrap();
    wait_for_file(&holder.join("pid"));
    fs::remove_dir_all(&holder).unwrap();
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "it is still waiting"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(status.code(), Some(1));
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
}

#[test]
fn wait_for_gives_up_with_1_after_its_asks() {
    let p = Place::new();
    let program = p
        .stand_in("w")
        .wait_for(&p.tools.join("go"), 4, false)
        .exit(5)
        .write();
    let start = Instant::now();
    assert_eq!(p.run(&program, &[]).status.code(), Some(1));
    assert!(start.elapsed() >= Duration::from_millis(200));
}

/// When this copy of the test binary was started to play the parent of a stand-in, starts
/// the stand-in, waits until it has noted its parent (its pid file, beside it, is written
/// after), answers `true` and so ends without waiting for it.
fn played_parent() -> bool {
    let Some(program) = std::env::var_os(PARENT_VAR) else {
        return false;
    };
    let program = PathBuf::from(program);
    #[expect(
        clippy::zombie_processes,
        reason = "the parent ends without waiting: that is what the tests are about"
    )]
    let _orphan = Command::new(&program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    wait_for_file(&program.parent().unwrap().join("pid"));
    true
}

/// Starts `program` from a copy of this test binary that runs `test` to play its parent
/// and ends; then `once_gone`; then checks that the stand-in, whose pid file is `pid` and
/// whose `go` file is never made, ends within five seconds.
fn ends_without_its_parent(test: &str, program: &Path, once_gone: impl FnOnce(), go: &Path) {
    let pid = program.parent().unwrap().join("pid");
    let parent = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test])
        .env(PARENT_VAR, program)
        .output()
        .unwrap();
    assert!(parent.status.success(), "{}", text(&parent.stdout));
    let id: u32 = wait_for_file(&pid).trim().parse().unwrap();
    once_gone();
    let start = Instant::now();
    while is_running(id) {
        if start.elapsed() > Duration::from_secs(5) {
            fs::write(go, "").unwrap();
            panic!("the stand-in {id} outlived its parent");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn wait_for_ends_when_the_process_that_started_it_is_gone() {
    if played_parent() {
        return;
    }
    let p = Place::new();
    let go = p.tools.join("go");
    let program = p
        .stand_in("orphan")
        .write_pid(&p.tools.join("pid"))
        .wait_for(&go, 600, true)
        .write();
    ends_without_its_parent(
        "wait_for_ends_when_the_process_that_started_it_is_gone",
        &program,
        || {},
        &go,
    );
}

#[test]
fn wait_for_ends_when_the_parent_was_gone_before_it_began_to_wait() {
    if played_parent() {
        return;
    }
    let p = Place::new();
    let (later, go) = (p.tools.join("later"), p.tools.join("go"));
    // It waits first without watching the parent, which ends meanwhile; then it watches.
    let program = p
        .stand_in("orphan")
        .write_pid(&p.tools.join("pid"))
        .wait_for(&later, 600, false)
        .wait_for(&go, 600, true)
        .write();
    ends_without_its_parent(
        "wait_for_ends_when_the_parent_was_gone_before_it_began_to_wait",
        &program,
        || fs::write(&later, "").unwrap(),
        &go,
    );
}

#[test]
fn a_malformed_steps_file_or_an_unknown_step_ends_with_125_naming_the_file() {
    let p = Place::new();
    let program = p.stand_in("bad").exit(0).write();
    let file = p.tools.join("bad.stand-in");
    for text in [
        "leyline-stand-in 1\nif_exists =a {\nexit =0\n",
        "leyline-stand-in 1\nstdout =%G1\n",
        "leyline-stand-in 2\nexit =0\n",
        "leyline-stand-in 1\nfly =away\n",
    ] {
        fs::write(&file, text).unwrap();
        let (code, out, err) = seen(&p.run(&program, &[]));
        assert_eq!(code, Some(125), "{text:?}: {err}");
        assert_eq!(out, "", "{text:?}");
        assert!(err.contains(&file.display().to_string()), "{text:?}: {err}");
    }
}

#[test]
fn record_arguments_appends_each_argument_on_a_line() {
    let p = Place::new();
    let file = p.tools.join("args");
    let program = p.stand_in("r").record_arguments(&file).write();
    p.run(&program, &["a b", "", "--output", "é"]);
    p.run(&program, &["again"]);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "a b\n\n--output\né\nagain\n"
    );
}

#[test]
fn record_cwd_appends_the_folder_it_runs_in() {
    let p = Place::new();
    let file = p.tools.join("cwd");
    let program = p.stand_in("r").record_cwd(&file).write();
    p.run(&program, &[]);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        format!("{}\n", p.tree.display())
    );
}

#[test]
fn record_environment_appends_each_variable_it_was_given() {
    let p = Place::new();
    let file = p.tools.join("env");
    let program = p.stand_in("r").record_environment(&file).write();
    let base = sorcerer_leyline_platform::process::base_environment(&|n| std::env::var_os(n));
    let status = Command::new(&program)
        .env_clear()
        .envs(base.iter().cloned())
        .env("ALPHA", "1")
        .env("BETA", "two words")
        .status()
        .unwrap();
    assert!(status.success());
    let mut expected: Vec<String> = base
        .iter()
        .map(|(n, v)| format!("{}={}", n.to_str().unwrap(), v.to_str().unwrap()))
        .chain(["ALPHA=1".to_string(), "BETA=two words".to_string()])
        .collect();
    expected.sort();
    let recorded = fs::read_to_string(&file).unwrap();
    assert!(recorded.ends_with('\n'), "{recorded}");
    let mut lines: Vec<String> = recorded.lines().map(str::to_string).collect();
    lines.sort();
    assert_eq!(lines, expected);
}

#[test]
fn record_listing_appends_every_name_in_byte_order() {
    let p = Place::new();
    // Names that differ by more than case: a file system may not tell `B` from `b`.
    for name in ["b", "a", ".hidden", "Z"] {
        p.put(name, "");
    }
    fs::create_dir(p.tree.join("dir")).unwrap();
    let file = p.tools.join("listing");
    let program = p
        .stand_in("r")
        .record_listing(Path::new("."), &file)
        .write();
    p.run(&program, &[]);
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        ".hidden\nZ\na\nb\ndir\n"
    );
}

#[test]
fn record_exists_appends_yes_or_no() {
    let p = Place::new();
    p.put("here", "");
    let file = p.tools.join("exists");
    let program = p
        .stand_in("r")
        .record_exists(Path::new("here"), &file)
        .record_exists(Path::new("gone"), &file)
        .write();
    p.run(&program, &[]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "yes\nno\n");
}

#[test]
fn copy_tree_copies_the_folder_it_runs_in_links_as_links() {
    let p = Place::new();
    p.put("a.py", "a");
    p.put("pkg/deep/b.py", "b");
    let linked = link_to(&p.tree.join("a.py"), &p.tree.join("link.py"));
    let to = p.tools.join("seen");
    let program = p.stand_in("c").copy_tree(&to).write();
    assert_eq!(p.run(&program, &[]).status.code(), Some(0));
    assert_eq!(fs::read_to_string(to.join("a.py")).unwrap(), "a");
    assert_eq!(fs::read_to_string(to.join("pkg/deep/b.py")).unwrap(), "b");
    if let Err(e) = linked {
        not_run(
            "copy_tree_copies_the_folder_it_runs_in_links_as_links",
            &format!("cannot make a link: {e}"),
        );
        return;
    }
    let copied = to.join("link.py");
    assert!(
        fs::symlink_metadata(&copied)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_link(&copied).unwrap(), p.tree.join("a.py"));
}

#[test]
fn touch_makes_a_file_or_marks_it_changed_now() {
    let p = Place::new();
    p.put("old", "kept");
    let long_ago = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
    fs::File::options()
        .append(true)
        .open(p.tree.join("old"))
        .unwrap()
        .set_modified(long_ago)
        .unwrap();
    let program = p
        .stand_in("t")
        .touch(Path::new("new"))
        .touch(Path::new("old"))
        .write();
    p.run(&program, &[]);
    assert_eq!(fs::read_to_string(p.tree.join("new")).unwrap(), "");
    assert_eq!(fs::read_to_string(p.tree.join("old")).unwrap(), "kept");
    let changed = fs::metadata(p.tree.join("old"))
        .unwrap()
        .modified()
        .unwrap();
    assert!(changed > long_ago + Duration::from_secs(1_000_000));
}

#[test]
fn run_other_runs_a_program_with_the_same_arguments_and_ends_as_it_ends() {
    let p = Place::new();
    let file = p.tools.join("args");
    let other = p
        .stand_in("other")
        .record_arguments(&file)
        .record_cwd(&file)
        .stdout("from the other\n")
        .exit(4)
        .write();
    let program = p
        .stand_in("first")
        .run_other(&other)
        .stdout("never")
        .write();
    assert_eq!(
        seen(&p.run(&program, &["a", "b"])),
        (Some(4), "from the other\n".to_string(), String::new())
    );
    let tree = p.tree.display();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        format!("a\nb\n{tree}\n")
    );
}

#[test]
fn write_stand_in_writes_another_stand_in_with_its_nested_steps() {
    let p = Place::new();
    let odd = format!("\x1b%{{ }}\n=\u{0}{}", "é".repeat(300));
    let mut inner = StandIn::new(&p.tools, "unused");
    inner
        .version("installed 1.0")
        .unless_exists(Path::new("gone"), |s| {
            s.if_exists(Path::new("here"), |s| {
                s.stderr(&odd).exit(9);
            })
            .stdout("no here\n");
        })
        .exit(8);
    let at = p.tools.join("prefix/node_modules/.bin/indexer");
    let installer = p
        .stand_in("installer")
        .write_stand_in(&at, &inner)
        .stdout("installed\n")
        .write();
    assert_eq!(
        seen(&p.run(&installer, &[])),
        (Some(0), "installed\n".to_string(), String::new())
    );
    let program = PathBuf::from(format!("{}{}", at.display(), std::env::consts::EXE_SUFFIX));
    assert_eq!(
        seen(&p.run(&program, &["--version"])),
        (Some(0), "installed 1.0\n".to_string(), String::new())
    );
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(8), "no here\n".to_string(), String::new())
    );
    p.put("here", "");
    assert_eq!(
        seen(&p.run(&program, &[])),
        (Some(9), String::new(), odd.clone())
    );
    p.put("gone", "");
    assert_eq!(p.run(&program, &[]).status.code(), Some(8));
}

/// An installer runs in the folder it installs into, whose name may not be text: what it
/// writes there runs all the same, finding its file beside itself.
#[test]
fn write_stand_in_writes_in_a_folder_whose_name_is_not_text() {
    let p = Place::new();
    // The platform makes the folder where the system keeps such a name, and answers
    // `None` only where it keeps none.
    let Some(folder) = folder_named_not_utf8(&p.tools) else {
        cannot_here(
            "write_stand_in_writes_in_a_folder_whose_name_is_not_text",
            "the file system keeps no folder name that is not UTF-8",
        );
        return;
    };
    assert!(folder.is_dir(), "{}", folder.display());
    assert_eq!(folder.file_name().and_then(|n| n.to_str()), None);
    let mut inner = StandIn::new(&p.tools, "unused");
    inner.version("installed 1.0");
    let installer = p
        .stand_in("installer")
        .write_stand_in(Path::new("node_modules/.bin/indexer"), &inner)
        .stdout("installed\n")
        .write();
    assert_eq!(
        seen(&run_in(&installer, &folder, &[])),
        (Some(0), "installed\n".to_string(), String::new())
    );
    let mut program = folder.join("node_modules").join(".bin").join("indexer");
    program
        .as_mut_os_string()
        .push(std::env::consts::EXE_SUFFIX);
    assert_eq!(
        seen(&p.run(&program, &["--version"])),
        (Some(0), "installed 1.0\n".to_string(), String::new())
    );
}

#[test]
fn read_line_or_ends_with_its_code_when_no_line_can_be_read() {
    let p = Place::new();
    let program = p
        .stand_in("r")
        .read_line_or("standard input is closed", 3)
        .exit(0)
        .write();
    assert_eq!(
        seen(&p.run(&program, &[])),
        (
            Some(3),
            String::new(),
            "standard input is closed\n".to_string()
        )
    );
    let mut child = Command::new(&program)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    use std::io::Write;
    child.stdin.take().unwrap().write_all(b"a line\n").unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(0));
}

#[test]
fn drop_own_right_to_run_takes_the_right_from_its_own_copy_alone() {
    let p = Place::new();
    let program = p
        .stand_in("d")
        .drop_own_right_to_run()
        .stdout("dropped\n")
        .write();
    let other = p.stand_in("other").write();
    let out = p.run(&program, &[]);
    assert_eq!(
        seen(&out),
        (Some(0), "dropped\n".to_string(), String::new())
    );
    let test = "drop_own_right_to_run_takes_the_right_from_its_own_copy_alone";
    match (mode_of(&program).unwrap(), mode_of(&other).unwrap()) {
        (Some(dropped), Some(kept)) => {
            assert_eq!(dropped & 0o111, 0, "{dropped:o}");
            assert_ne!(kept & 0o100, 0, "{kept:o}");
            assert!(Command::new(&program).status().is_err(), "it still runs");
        }
        _ => cannot_here(
            test,
            "files have no mode; a program's right to run is its name",
        ),
    }
}

#[test]
fn a_helper_program_does_nothing_and_ends_with_0() {
    let p = Place::new();
    let helper = helper_program(&p.tools);
    assert_eq!(
        seen(&p.run(&helper, &["x"])),
        (Some(0), String::new(), String::new())
    );
}

#[test]
fn a_stand_in_started_through_a_link_in_another_folder_finds_its_file() {
    let p = Place::new();
    let program = p.stand_in("real-name").stdout("it ran\n").write();
    let bin = p.tools.join("bin");
    fs::create_dir(&bin).unwrap();
    let link = bin.join(format!("node{}", std::env::consts::EXE_SUFFIX));
    if let Err(e) = link_to(&program, &link) {
        not_run(
            "a_stand_in_started_through_a_link_in_another_folder_finds_its_file",
            &format!("cannot make a link: {e}"),
        );
        return;
    }
    let ran = (Some(0), "it ran\n".to_string(), String::new());
    assert_eq!(seen(&p.run(&link, &[])), ran);
    // By its bare name, from a search path of links, as the engine starts its helpers.
    let out = Command::new("node")
        .env("PATH", &bin)
        .current_dir(&p.tree)
        .output()
        .unwrap();
    assert_eq!(seen(&out), ran);
}

#[test]
fn a_stand_in_found_on_the_search_path_by_its_bare_name_finds_its_file() {
    let p = Place::new();
    p.stand_in("bare-name").stdout("it ran\n").write();
    let out = Command::new("bare-name")
        .env("PATH", &p.tools)
        .current_dir(&p.tree)
        .output()
        .unwrap();
    assert_eq!(seen(&out), (Some(0), "it ran\n".to_string(), String::new()));
}

#[test]
fn a_copy_of_a_stand_in_in_another_folder_does_what_the_one_copied_does() {
    let p = Place::new();
    let program = p.stand_in("first").version("fake 1.0").write();
    let bin = p.tools.join("bin");
    fs::create_dir(&bin).unwrap();
    let copy = bin.join(format!("scip-python{}", std::env::consts::EXE_SUFFIX));
    copy_stand_in(&program, &copy);
    assert_eq!(
        seen(&p.run(&copy, &["--version"])),
        (Some(0), "fake 1.0\n".to_string(), String::new())
    );
    // Written again, the stand-in's copies follow it.
    p.stand_in("first").version("fake 2.0").write();
    assert_eq!(text(&p.run(&copy, &["--version"]).stdout), "fake 2.0\n");
}

#[test]
fn a_stand_in_without_its_file_says_where_it_looked_and_ends_with_neither_0_nor_1() {
    let p = Place::new();
    let program = p.stand_in("lost").exit(0).write();
    let file = p.tools.join("lost.stand-in");
    fs::remove_file(&file).unwrap();
    let (code, out, err) = seen(&p.run(&program, &[]));
    assert!(!matches!(code, Some(0 | 1)), "{code:?}");
    assert_eq!(out, "");
    assert!(err.contains(&file.display().to_string()), "{err}");
}

#[test]
fn writing_a_stand_in_again_replaces_what_it_does() {
    let p = Place::new();
    let program = p.stand_in("again").exit(2).write();
    assert_eq!(p.run(&program, &[]).status.code(), Some(2));
    assert_eq!(p.stand_in("again").exit(3).write(), program);
    assert_eq!(p.run(&program, &[]).status.code(), Some(3));
    let left: Vec<_> = fs::read_dir(&p.tools)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 2, "{left:?}");
}

#[test]
fn a_stand_in_given_the_word_that_places_a_copy_later_still_runs_its_steps() {
    let p = Place::new();
    let file = p.tools.join("args");
    let program = p.stand_in("r").record_arguments(&file).exit(4).write();
    let out = p.run(&program, &["x", PLACE_A_COPY, "y", "z"]);
    assert_eq!(seen(&out), (Some(4), String::new(), String::new()));
    let recorded = fs::read_to_string(&file).unwrap();
    assert_eq!(recorded, format!("x\n{PLACE_A_COPY}\ny\nz\n"));
}

#[test]
fn a_copy_that_cannot_be_placed_fails_with_the_programs_message() {
    let p = Place::new();
    let program = p.stand_in("first").write();
    let nowhere = p.tools.join("missing").join("copy");
    let failed = std::panic::catch_unwind(|| copy_stand_in(&program, &nowhere)).unwrap_err();
    let said = failed.downcast_ref::<String>().unwrap();
    assert!(
        said.contains("leyline-stand-in: cannot place a copy at"),
        "{said}"
    );
    assert!(!nowhere.exists());
}

/// Linux refuses to start a program that any process holds open for writing. A test
/// process has many threads: while one writes a stand-in, another may be starting a program,
/// and that child holds a copy of every open file until it replaces itself. Here more
/// threads than the machine has cores write stand-ins and run them at once, round after
/// round, while others start programs without pause; every run must answer what its steps
/// say. It passes or fails by what each run answers, not by how long anything takes.
#[test]
fn stand_ins_written_while_other_threads_start_programs_all_run() {
    use std::sync::atomic::{AtomicBool, Ordering};
    const ROUNDS: usize = 12;
    let p = Place::new();
    let busy = helper_program(&p.tools);
    let cores = std::thread::available_parallelism().map_or(4, usize::from);
    let writers = cores + 2;
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for _ in 0..writers {
            scope.spawn(|| {
                while !done.load(Ordering::Relaxed) {
                    let status = Command::new(&busy).stdin(Stdio::null()).status();
                    assert!(status.unwrap().success());
                }
            });
        }
        let runs: Vec<_> = (0..writers)
            .map(|w| {
                let p = &p;
                scope.spawn(move || {
                    for round in 0..ROUNDS {
                        let said = format!("writer {w} round {round}\n");
                        let program = p
                            .stand_in(&format!("w{w}-{round}"))
                            .stdout(&said)
                            .exit(3)
                            .write();
                        let out = p.run(&program, &[]);
                        assert_eq!(seen(&out), (Some(3), said, String::new()));
                    }
                })
            })
            .collect();
        let mut failed = None;
        for run in runs {
            if let Err(e) = run.join() {
                failed.get_or_insert(e);
            }
        }
        done.store(true, Ordering::Relaxed);
        if let Some(e) = failed {
            std::panic::resume_unwind(e);
        }
    });
}
