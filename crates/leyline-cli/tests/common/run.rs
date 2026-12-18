//! Running the binary: with a given store, with the default one, as on a machine where no
//! indexer is installed.

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use assert_cmd::Command;
use sorcerer_leyline_testkit::TestRepo;

pub struct Out {
    pub stdout: String,
    pub stderr: String,
}

/// A path where no indexer is: what `LEYLINE_SCIP_PYTHON` names for every run unless a
/// test names another, so that no test runs an indexer installed on the machine.
pub const NO_INDEXER: &str = "/nonexistent/leyline-tests/scip-python";

/// The binary, with `LEYLINE_SCIP_PYTHON` set to [`NO_INDEXER`] and `LEYLINE_HOME` set
/// to `home`, so that no copy of an indexer installed on the machine is ever found.
fn leyline(home: &Path) -> Command {
    let mut cmd = Command::cargo_bin("leyline").unwrap();
    cmd.env("LEYLINE_SCIP_PYTHON", NO_INDEXER)
        .env("LEYLINE_HOME", home);
    cmd
}

/// `leyline -C <repo> --store <store> <args>`, expecting `code`.
pub fn run_in(store: &Path, r: &TestRepo, args: &[&str], code: i32) -> Out {
    run_in_env(store, r, args, code, &[])
}

/// [`run_in`] with these variables set in the child's environment, after
/// `LEYLINE_SCIP_PYTHON` set to [`NO_INDEXER`] and `LEYLINE_HOME` to an empty folder of
/// this run's own, which they may replace.
pub fn run_in_env(
    store: &Path,
    r: &TestRepo,
    args: &[&str],
    code: i32,
    env: &[(&str, OsString)],
) -> Out {
    let home = tempfile::tempdir().unwrap();
    let mut cmd = leyline(home.path());
    for (name, value) in env {
        cmd.env(name, value);
    }
    finish(cmd, store, r, args, code)
}

/// [`run_in`], failing when the binary has not ended within `limit`: for a run that is
/// expected to end at once, and might not.
pub fn run_in_within(store: &Path, r: &TestRepo, args: &[&str], code: i32, limit: Duration) -> Out {
    let home = tempfile::tempdir().unwrap();
    let mut cmd = leyline(home.path());
    cmd.timeout(limit);
    finish(cmd, store, r, args, code)
}

/// `leyline -C <repo> --store <store> <args>` as on a machine where no indexer is
/// installed, expecting `code`: `LEYLINE_SCIP_PYTHON` and `LEYLINE_NODE` unset,
/// `LEYLINE_HOME` an empty folder of this run's own, and `PATH` an empty folder; then
/// these variables, which may replace them.
pub fn run_not_installed(
    store: &Path,
    r: &TestRepo,
    args: &[&str],
    code: i32,
    env: &[(&str, OsString)],
) -> Out {
    let home = tempfile::tempdir().unwrap();
    let path = tempfile::tempdir().unwrap();
    let mut cmd = leyline(home.path());
    cmd.env_remove("LEYLINE_SCIP_PYTHON")
        .env_remove("LEYLINE_NODE")
        .env("PATH", path.path());
    for (name, value) in env {
        cmd.env(name, value);
    }
    finish(cmd, store, r, args, code)
}

/// Runs `cmd -C <repo> --store <store> <args>`, expecting `code`.
fn finish(mut cmd: Command, store: &Path, r: &TestRepo, args: &[&str], code: i32) -> Out {
    cmd.arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(store)
        .args(args);
    let out = cmd.assert().code(code).get_output().clone();
    Out {
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    }
}

/// [`run_in_env`] expecting no particular code: the output, and the code the binary
/// exited with.
pub fn run_in_env_any(
    store: &Path,
    r: &TestRepo,
    args: &[&str],
    env: &[(&str, OsString)],
) -> (Out, i32) {
    let home = tempfile::tempdir().unwrap();
    let mut cmd = leyline(home.path());
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd.arg("-C")
        .arg(r.path())
        .arg("--store")
        .arg(store)
        .args(args);
    let out = cmd.output().unwrap();
    let code = out.status.code().expect("the binary exits with a code");
    let out = Out {
        stdout: String::from_utf8(out.stdout).unwrap(),
        stderr: String::from_utf8(out.stderr).unwrap(),
    };
    (out, code)
}

/// `leyline -C <repo> <args>` with the store where it goes by default, in the
/// repository's git directory, and these variables after `LEYLINE_SCIP_PYTHON` set to
/// [`NO_INDEXER`] and `LEYLINE_HOME` to an empty folder of this run's own, expecting
/// success: stdout.
pub fn run_default_store(r: &TestRepo, args: &[&str], env: &[(&str, OsString)]) -> String {
    let home = tempfile::tempdir().unwrap();
    let mut cmd = leyline(home.path());
    for (name, value) in env {
        cmd.env(name, value);
    }
    cmd.arg("-C").arg(r.path()).args(args);
    String::from_utf8(cmd.assert().success().get_output().stdout.clone()).unwrap()
}

/// An empty folder for `LEYLINE_HOME`, for a test that runs the binary itself.
pub fn empty_home() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// [`run_in`] with a fresh store, expecting success.
pub fn run(r: &TestRepo, args: &[&str]) -> Out {
    let dir = tempfile::tempdir().unwrap();
    run_in(&dir.path().join("s.db"), r, args, 0)
}

/// The lines `out` wrote on stderr after those that say what is being done (`indexed
/// ...`, `running ...`), which are checked to come first.
pub fn after_progress(out: &Out) -> String {
    let progress = |line: &str| line.starts_with("indexed ") || line.starts_with("running ");
    let lines: Vec<&str> = out.stderr.lines().collect();
    let first = lines
        .iter()
        .position(|l| !progress(l))
        .unwrap_or(lines.len());
    assert!(
        lines[first..].iter().all(|l| !progress(l)),
        "progress after the failure: {}",
        out.stderr
    );
    lines[first..].iter().map(|l| format!("{l}\n")).collect()
}
