//! Finding a language's indexer and running it on an exported tree, isolated
//! (design 8.2).
//!
//! The child gets an empty environment plus `PATH`, set to a directory that holds only
//! the helpers the data file names, each put there by [`link_helper`] (a link on Unix, a
//! command file naming it on Windows), so it can run nothing else by name: not an
//! interpreter elsewhere on the machine, and not a program the tree holds; and plus
//! what the system needs for a program to start at all ([`base_environment`]). It runs
//! in the tree, with arguments from the data file, and writes its index to a path
//! outside the tree.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub(crate) use sorcerer_leyline_platform::files::is_executable;
use sorcerer_leyline_platform::files::{link_helper, program_on};
use sorcerer_leyline_platform::process::{self, base_environment, ended_by_signal};

use crate::adapters::setup::{program_at, program_place};
use crate::domain::unavailable::{
    Found, FoundBy, RunFailure, Unavailable, reason_line, without_control,
};
use crate::{DepsConfig, FailurePattern, Helper, config_of, copy_dir, home, setup_of};

/// How long the version command may take.
const VERSION_BUDGET: Duration = Duration::from_secs(60);
/// How much of the end of a program's error output is read: for its last line, and
/// kept with a failed run.
const ERROR_TAIL: u64 = 64 * 1024;
/// How often a running child is checked, and a tree's lock asked for again.
pub(crate) const POLL: Duration = Duration::from_millis(10);

/// Whether the runs are to stop: set by [`stop_runs`], for the rest of the process.
static STOPPED: AtomicBool = AtomicBool::new(false);

/// What a program the runner waits for says when [`stop_runs`] ended it.
const STOPPED_REASON: &str = "it was stopped";

/// Stops the runs of this process, for good: the command is ending. A program the runner
/// waits for, the indexer above all, is killed with all it started and waited, within
/// [`POLL`], and one asked for later is not started. Such a run is not remembered as a
/// failure, as a run ended by a signal is not, and its directories are removed as after
/// any run; after [`end_runs`] they are not, as the run's thread waits for the exit
/// before it removes them. A wait for a tree's lock ends.
pub fn stop_runs() {
    STOPPED.store(true, Ordering::SeqCst);
}

/// Whether [`stop_runs`] has been called.
pub(crate) fn runs_stopped() -> bool {
    STOPPED.load(Ordering::SeqCst)
}

/// Whether the process is about to exit: set by [`end_runs`].
static ENDING: AtomicBool = AtomicBool::new(false);

/// How many calls of [`wait_within`] are under way: each counts from before it may start
/// its program until that program has ended and been waited for.
static WAITING: AtomicUsize = AtomicUsize::new(0);

/// Stops the runs of this process as [`stop_runs`] does, because the process is about to
/// exit, and waits until no program the runner started is left, for `patience` at most.
/// Whether none is left. A thread whose run this stops goes no further than the stop: it
/// waits for the exit, so that nothing of the command's work is done after the signal.
/// For a signal handler, which exits once this returns.
pub fn end_runs(patience: Duration) -> bool {
    ENDING.store(true, Ordering::SeqCst);
    stop_runs();
    let deadline = Instant::now() + patience;
    loop {
        if WAITING.load(Ordering::SeqCst) == 0 {
            return true;
        }
        let now = Instant::now();
        if now >= deadline {
            return false;
        }
        std::thread::sleep(POLL.min(deadline - now));
    }
}

/// One call of [`wait_within`] under way, counted in [`WAITING`] while it lives.
struct Waiting;

impl Waiting {
    fn new() -> Waiting {
        WAITING.fetch_add(1, Ordering::SeqCst);
        Waiting
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        WAITING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What a run gives that [`stop_runs`] ended, or kept from starting: a failure that is
/// not remembered, as one a signal ended.
pub(crate) fn stopped(config: &DepsConfig) -> RunFailure {
    RunFailure {
        signalled: true,
        ..RunFailure::from(Unavailable::Failed {
            indexer: config.indexer.clone(),
            reason: STOPPED_REASON.to_string(),
        })
    }
}

/// Lets runs go on again after [`stop_runs`]: for a test of stopping, in a test binary of
/// its own.
#[cfg(feature = "testing")]
pub(crate) fn resume_runs() {
    STOPPED.store(false, Ordering::SeqCst);
}

/// [`find_in`] with this process's variables and `PATH`, and the setup copy of
/// [`setup_program`].
pub fn find(config: &DepsConfig) -> Result<Found, Unavailable> {
    let env = |name: &str| std::env::var_os(name);
    let path = std::env::var_os("PATH");
    let setup = setup_program(config, &env);
    find_in(config, setup.as_deref(), &env, path.as_deref())
}

/// Where the program of the copy `setup` installed for this config is, or would be: the
/// program of the recipe of the registered language whose `deps.toml` gave `config`,
/// inside its copy's folder ([`copy_dir`]) under the user's folder ([`home`], through
/// `env`). None when no registered language gave this config, the language has no
/// recipe, or no user's folder can be told.
///
/// It is the program the system runs at the recipe's place when there is one (on Windows
/// that file's name has the extension that makes it a program); else the place itself,
/// spelled with the system's separator throughout. Whether the program can be run is
/// for the caller to ask.
pub fn setup_program(
    config: &DepsConfig,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Option<PathBuf> {
    let language = sorcerer_leyline_lang::all()
        .iter()
        .find(|l| config_of(l).is_some_and(|c| c == config))?;
    let recipe = setup_of(language)?;
    let dir = copy_dir(&home(env)?, language.name, &config.indexer, &recipe.version);
    let place = program_place(&dir, &recipe.program);
    Some(program_at(&place).unwrap_or(place))
}

/// Finds the program and its helpers and asks the program its version.
///
/// The program is, in this order: the path its variable gives (through `env`) when set
/// and not empty; `setup_program`, the program of the copy `setup` installed, when it
/// is given and is an executable file; the first executable file of its name in an
/// absolute directory of `path`. A variable set to what is not an executable file is
/// [`Unavailable::Unusable`], and nothing else is tried. Not found any way, it is
/// [`Unavailable::NotFound`], with `recipe` when a `setup_program` was given. A helper
/// is found by its variable, then on `path`, likewise.
///
/// The version is the trimmed first line the version command prints. The command runs
/// in a new empty directory with an empty environment plus `PATH` set to the helpers'
/// directories and the [`base_environment`]; failing, or printing nothing, is `Failed`.
pub fn find_in(
    config: &DepsConfig,
    setup_program: Option<&Path>,
    env: &dyn Fn(&str) -> Option<OsString>,
    path: Option<&OsStr>,
) -> Result<Found, Unavailable> {
    let not_found = |program: &str, program_env: &str, helper: bool| Unavailable::NotFound {
        program: program.to_string(),
        program_env: program_env.to_string(),
        helper,
        recipe: !helper && setup_program.is_some(),
    };
    let (program, by) = match by_variable(&config.program, &config.program_env, env) {
        Some(given) => (given?, FoundBy::Variable),
        None => match setup_program.filter(|p| is_executable(p)) {
            Some(copy) => (copy.to_path_buf(), FoundBy::Setup),
            None => (
                on_path(&config.program, path)
                    .ok_or_else(|| not_found(&config.program, &config.program_env, false))?,
                FoundBy::Path,
            ),
        },
    };
    let helpers = config
        .helpers
        .iter()
        .map(|h| Ok((h.program.clone(), find_helper(h, env, path)?)))
        .collect::<Result<Vec<_>, Unavailable>>()?;
    let version = version(config, &program, &helpers)?;
    Ok(Found {
        program,
        version,
        helpers,
        by,
    })
}

/// A helper, found as [`find_in`] finds it: by its variable (through `env`) when set and
/// not empty, where what is not an executable file is [`Unavailable::Unusable`]; else
/// the first executable file of its name in an absolute directory of `path`, or
/// [`Unavailable::NotFound`] with `helper`.
pub fn find_helper(
    helper: &Helper,
    env: &dyn Fn(&str) -> Option<OsString>,
    path: Option<&OsStr>,
) -> Result<PathBuf, Unavailable> {
    match by_variable(&helper.program, &helper.program_env, env) {
        Some(given) => given,
        None => on_path(&helper.program, path).ok_or_else(|| Unavailable::NotFound {
            program: helper.program.clone(),
            program_env: helper.program_env.clone(),
            helper: true,
            recipe: false,
        }),
    }
}

/// The path the variable gives, made absolute, when it is set and not empty: an error
/// when it is not an executable file. None when the variable is unset or empty.
pub(crate) fn by_variable(
    program: &str,
    program_env: &str,
    env: &dyn Fn(&str) -> Option<OsString>,
) -> Option<Result<PathBuf, Unavailable>> {
    let value = env(program_env).filter(|v| !v.is_empty())?;
    let unusable = || Unavailable::Unusable {
        program: program.to_string(),
        program_env: program_env.to_string(),
    };
    Some(match std::path::absolute(PathBuf::from(value)) {
        Ok(given) if is_executable(&given) => Ok(given),
        _ => Err(unusable()),
    })
}

/// The first executable file named `program` in an absolute directory of `path`.
pub(crate) fn on_path(program: &str, path: Option<&OsStr>) -> Option<PathBuf> {
    // An empty or relative entry would be looked up from wherever this process runs.
    std::env::split_paths(path?)
        .filter(|dir| dir.is_absolute())
        .find_map(|dir| program_on(&dir, program))
}

fn version(
    config: &DepsConfig,
    program: &Path,
    helpers: &[(String, PathBuf)],
) -> Result<String, Unavailable> {
    let failed = |reason: String| Unavailable::Failed {
        indexer: config.indexer.clone(),
        reason,
    };
    let dir = TempDir::new().map_err(|e| failed(format!("cannot make a directory: {e}")))?;
    let (cwd, out, err) = (dir.0.join("cwd"), dir.0.join("out"), dir.0.join("err"));
    std::fs::create_dir(&cwd).map_err(|e| failed(e.to_string()))?;
    let mut dirs: Vec<&Path> = Vec::new();
    for (_, helper) in helpers {
        let parent = helper.parent().unwrap_or(Path::new("/"));
        if !dirs.contains(&parent) {
            dirs.push(parent);
        }
    }
    // PATH is never empty: an empty entry is the working directory.
    let search = if dirs.is_empty() {
        std::env::join_paths([&cwd])
    } else {
        std::env::join_paths(dirs)
    }
    .map_err(|e| failed(e.to_string()))?;
    let mut command = Command::new(program);
    command
        .args(&config.version_args)
        .env_clear()
        .env("PATH", search)
        .envs(base_environment(&|name| std::env::var_os(name)))
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(File::create(&out).map_err(|e| failed(e.to_string()))?)
        .stderr(File::create(&err).map_err(|e| failed(e.to_string()))?);
    match wait_within(command, VERSION_BUDGET) {
        Err(e) => Err(failed(e.to_string())),
        Ok(Ended::OverBudget) => Err(failed(format!(
            "asked its version, it took longer than {} s",
            VERSION_BUDGET.as_secs()
        ))),
        Ok(Ended::Stopped) => Err(failed(STOPPED_REASON.to_string())),
        Ok(Ended::Exited(status)) if !status.success() => Err(failed(
            last_line(&err, config.failure.as_ref()).unwrap_or_else(|| ended(status)),
        )),
        Ok(Ended::Exited(_)) => {
            let mut text = Vec::new();
            File::open(&out)
                .and_then(|f| f.take(ERROR_TAIL).read_to_end(&mut text))
                .map_err(|e| failed(e.to_string()))?;
            let text = String::from_utf8_lossy(&text);
            match text.lines().next().map(str::trim) {
                Some(first) if !first.is_empty() => Ok(first.to_string()),
                _ => Err(failed("it printed no version".to_string())),
            }
        }
    }
}

/// Runs the indexer in `tree_dir`, isolated, and returns the bytes of the index it
/// wrote. `scratch` is a directory the runner may fill and must empty: it must be
/// empty or absent, and it is emptied whatever happens.
///
/// A spawn error, a non-zero exit, or a missing or empty index is `Failed`, with the
/// last line of the program's error output that holds a letter or a digit and that the
/// language's `skip` expression does not match, its paths from the root given by their
/// last part ([`reason_line`]), when it has one. After `budget` the program is killed and the result is `OverBudget`. A scratch
/// directory that is not empty, or cannot be emptied, is `Local`, naming it by its own
/// name. The program is started as the system starts it: a command file through the
/// system's command interpreter, which refuses an argument it cannot be given safely (one
/// that holds a line break), and that refusal is a spawn error. A failure carries the end
/// of the error output, whether a signal ended the program, and, when it ended with a
/// failure status, the file the language's pattern finds in that end ([`RunFailure`]).
// A failure is rare and follows a whole run of the indexer: its size does not matter.
#[allow(clippy::result_large_err)]
pub fn run(
    config: &DepsConfig,
    found: &Found,
    tree_dir: &Path,
    scratch: &Path,
    budget: Duration,
) -> Result<Vec<u8>, RunFailure> {
    let failed = |reason: String| Unavailable::Failed {
        indexer: config.indexer.clone(),
        reason,
    };
    let io = |e: io::Error| RunFailure::engine(failed(e.to_string()));
    std::fs::create_dir_all(scratch).map_err(io)?;
    let is_empty = std::fs::read_dir(scratch).map_err(io)?.next().is_none();
    let name = scratch.file_name().map_or_else(
        || scratch.display().to_string(),
        |n| n.display().to_string(),
    );
    if !is_empty {
        return Err(Unavailable::Local {
            reason: format!(
                "the dependency directory cannot be used: the scratch directory {name} is \
                 not empty"
            ),
        }
        .into());
    }
    let result = run_in(config, found, tree_dir, scratch, budget);
    let emptied = empty(scratch);
    match (result, emptied) {
        (Ok(_), Err(e)) => Err(Unavailable::Local {
            reason: format!(
                "the dependency directory cannot be used: cannot empty the scratch directory \
                 {name}: {e}"
            ),
        }
        .into()),
        (result, _) => result,
    }
}

#[allow(clippy::result_large_err)]
fn run_in(
    config: &DepsConfig,
    found: &Found,
    tree_dir: &Path,
    scratch: &Path,
    budget: Duration,
) -> Result<Vec<u8>, RunFailure> {
    let failed = |reason: String| Unavailable::Failed {
        indexer: config.indexer.clone(),
        reason,
    };
    let io = |e: io::Error| RunFailure::engine(failed(e.to_string()));
    let scratch = std::path::absolute(scratch).map_err(io)?;
    let tree = std::path::absolute(tree_dir).map_err(io)?;
    let bin = scratch.join("bin");
    std::fs::create_dir(&bin).map_err(io)?;
    for (name, target) in &found.helpers {
        link_helper(target, &bin.join(name)).map_err(io)?;
    }
    let empty_list = scratch.join("empty-list.json");
    std::fs::write(&empty_list, "[]").map_err(io)?;
    let output = scratch.join("index.scip");
    let errors = scratch.join("errors");
    let values = [
        ("{output}", output.as_path()),
        ("{empty_list}", &empty_list),
    ];
    let search =
        std::env::join_paths([&bin]).map_err(|e| RunFailure::engine(failed(e.to_string())))?;
    let mut command = Command::new(&found.program);
    command
        .args(config.run_args.iter().map(|a| substitute(a, &values)))
        .env_clear()
        .env("PATH", search)
        .envs(base_environment(&|name| std::env::var_os(name)))
        .current_dir(&tree)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(File::create(&errors).map_err(io)?);
    let ended_as = wait_within(command, budget);
    let tail = error_tail(&errors);
    let reason =
        |fallback: String| last_line_of(&tail, config.failure.as_ref()).unwrap_or(fallback);
    let (why, named, signalled) = match ended_as {
        Err(e) => {
            return Err(RunFailure {
                tail,
                ..RunFailure::engine(failed(e.to_string()))
            });
        }
        Ok(Ended::OverBudget) => (
            Unavailable::OverBudget {
                indexer: config.indexer.clone(),
                seconds: budget.as_secs(),
            },
            None,
            false,
        ),
        // Killed by the runner, as a signal would end it: not a failure to remember.
        Ok(Ended::Stopped) => (failed(STOPPED_REASON.to_string()), None, true),
        Ok(Ended::Exited(status)) if !status.success() => {
            let text = String::from_utf8_lossy(&tail);
            let named = config.failure.as_ref().and_then(|p| p.find(&text));
            (
                failed(reason(ended(status))),
                named,
                ended_by_signal(status),
            )
        }
        Ok(Ended::Exited(_)) => match std::fs::read(&output) {
            Ok(bytes) if !bytes.is_empty() => return Ok(bytes),
            _ => (failed(reason("it wrote no index".to_string())), None, false),
        },
    };
    Err(RunFailure {
        why,
        named,
        tail,
        signalled,
        engine: false,
    })
}

/// `arg` with each placeholder of `values` replaced by its path.
fn substitute(arg: &str, values: &[(&str, &Path)]) -> OsString {
    let mut out = OsString::new();
    let mut rest = arg;
    'next: while let Some(c) = rest.chars().next() {
        for (placeholder, path) in values {
            if let Some(after) = rest.strip_prefix(placeholder) {
                out.push(path.as_os_str());
                rest = after;
                continue 'next;
            }
        }
        out.push(&rest[..c.len_utf8()]);
        rest = &rest[c.len_utf8()..];
    }
    out
}

pub(crate) enum Ended {
    Exited(ExitStatus),
    OverBudget,
    /// Killed after [`stop_runs`].
    Stopped,
}

/// Starts `command` in a group of its own ([`process::start`]) and waits for it,
/// stopping it once `budget` has passed, or once [`stop_runs`] has been called; after
/// [`stop_runs`] it is not started at all. A stop ends the child and every process it
/// started, and waits for the child. The child does not get an interrupt typed at the
/// terminal: the command's handler of the signal calls [`end_runs`], which ends it.
///
/// After [`end_runs`], once the child is gone, the calling thread waits for the process to
/// exit and never returns.
pub(crate) fn wait_within(command: Command, budget: Duration) -> io::Result<Ended> {
    // Counted before the stop is asked: either `end_runs` sees this call and waits for
    // it, or this call sees the stop and starts nothing.
    let waiting = Waiting::new();
    let ended = if runs_stopped() {
        Ok(Ended::Stopped)
    } else {
        start_and_wait(command, budget)
    };
    drop(waiting);
    if ENDING.load(Ordering::SeqCst) {
        // The signal's handler exits the process once every run is counted out.
        loop {
            std::thread::park();
        }
    }
    ended
}

/// [`wait_within`]'s start of `command`, and its wait.
fn start_and_wait(command: Command, budget: Duration) -> io::Result<Ended> {
    let mut child = process::start(command)?;
    let deadline = Instant::now().checked_add(budget);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Ok(Ended::Exited(status)),
            Ok(None) => {}
            Err(e) => {
                child.stop_group();
                return Err(e);
            }
        }
        if runs_stopped() {
            child.stop_group();
            return Ok(Ended::Stopped);
        }
        let now = Instant::now();
        match deadline {
            Some(deadline) if now >= deadline => {
                child.stop_group();
                return Ok(Ended::OverBudget);
            }
            Some(deadline) => std::thread::sleep(POLL.min(deadline - now)),
            None => std::thread::sleep(POLL),
        }
    }
}

/// How a program that failed ended, when it said nothing.
pub(crate) fn ended(status: ExitStatus) -> String {
    format!("it ended with {status}")
}

/// [`last_line_of`] the end of the file.
pub(crate) fn last_line(path: &Path, failure: Option<&FailurePattern>) -> Option<String> {
    last_line_of(&error_tail(path), failure)
}

/// The last [`ERROR_TAIL`] bytes of the file; empty when it is absent or cannot be read.
fn error_tail(path: &Path) -> Vec<u8> {
    let read = || -> io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        let len = file.metadata()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(ERROR_TAIL)))?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    read().unwrap_or_default()
}

/// The last line of `bytes` that holds a letter or a digit and that the `skip` of
/// `failure` does not match, as a reason line is made ([`reason_line`]).
fn last_line_of(bytes: &[u8], failure: Option<&FailurePattern>) -> Option<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .rev()
        .find(|line| {
            line.chars().any(char::is_alphanumeric)
                && !failure.is_some_and(|f| f.skips(&without_control(line)))
        })
        .map(reason_line)
}

/// Removes everything in `dir`, following no link.
fn empty(dir: &Path) -> io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if std::fs::symlink_metadata(&path)?.is_dir() {
            std::fs::remove_dir_all(&path)?;
        } else {
            std::fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// A new directory under the system's temporary directory, removed with everything in
/// it when dropped.
pub(crate) struct TempDir(pub(crate) PathBuf);

impl TempDir {
    pub(crate) fn new() -> io::Result<TempDir> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = std::env::temp_dir();
        loop {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("leyline-{}-{n}", std::process::id()));
            match std::fs::create_dir(&dir) {
                Ok(()) => return Ok(TempDir(std::path::absolute(dir)?)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
