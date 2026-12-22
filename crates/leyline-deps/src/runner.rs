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
use std::path::{Path, PathBuf, is_separator};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub(crate) use sorcerer_leyline_platform::files::is_executable;
use sorcerer_leyline_platform::files::{link_helper, program_on};
use sorcerer_leyline_platform::process::{self, base_environment, ended_by_signal};

use crate::setup::{program_at, program_place};
use crate::{
    DepsConfig, FailurePattern, Helper, MAX_NOT_COVERED, config_of, copy_dir, home, setup_of,
};

/// Why there is no dependency half for a commit.
#[derive(Debug, Clone, PartialEq)]
pub enum Unavailable {
    /// The language has no `deps.toml`.
    NoIndexer,
    /// `--no-deps` was given.
    Skipped,
    /// Asked not to run the indexer, and nothing is cached.
    NotStored,
    /// The variable of the program or of a helper is set, and what it names cannot be
    /// run. Nothing else is tried: an explicit override never falls through.
    Unusable {
        program: String,
        program_env: String,
    },
    /// The program or a helper was not found: not by its variable (unset), not installed
    /// by `setup`, not on `PATH`. `helper`: it is a helper, not the indexer. `recipe`:
    /// `setup` could install it.
    NotFound {
        program: String,
        program_env: String,
        helper: bool,
        recipe: bool,
    },
    /// The indexer ran and failed; `reason` is one line.
    Failed { indexer: String, reason: String },
    /// The indexer ran longer than its budget and was killed.
    OverBudget { indexer: String, seconds: u64 },
    /// The indexer named a file it could not analyse, and that file could not be left
    /// out (indexer-failures design, 6.1). `outside` false: it named a sixth file, and
    /// `files` are all six in the order named. `outside` true: what it named is not a
    /// file of the export, and `files` is that one name, from the export's root when it
    /// was under it, without control characters.
    CannotAnalyse {
        indexer: String,
        files: Vec<String>,
        outside: bool,
    },
    /// The indexer failed when it last ran on this tree, and was not run again (design
    /// 6.6). `detail` is what that failure said after the indexer's name; `over_budget`,
    /// the budget in seconds of a run that took longer; `files`, those of a run that named
    /// files it could not analyse which could not be left out
    /// ([`Unavailable::CannotAnalyse`]), else empty.
    Remembered {
        indexer: String,
        detail: String,
        over_budget: Option<u64>,
        files: Vec<String>,
    },
    /// Analysing a file of the tree took longer than the file budget: the file, when it
    /// is known which one.
    OverFileBudget { path: Option<String>, seconds: f64 },
    /// The dependency file could not be opened, read or written; `reason` is the
    /// store's error, which names the file without its directory.
    Store { reason: String },
    /// Something the engine itself does around the indexer failed: the tree could not
    /// be exported, or the dependency directory could not be used (its lock, removing
    /// what a run leaves). `reason` is the whole sentence, and names a file by its name
    /// in the dependency directory, never by an absolute path.
    Local { reason: String },
}

impl Unavailable {
    /// `none` when the language has no indexer, `skipped` when asked not to run one,
    /// else `unavailable`.
    pub fn status(&self) -> &'static str {
        match self {
            Unavailable::NoIndexer => "none",
            Unavailable::Skipped => "skipped",
            _ => "unavailable",
        }
    }

    /// One line saying why.
    pub fn reason(&self) -> String {
        match self {
            Unavailable::NoIndexer => "no indexer for this language".to_string(),
            Unavailable::Skipped => "--no-deps was given".to_string(),
            Unavailable::NotStored => "not stored for this commit".to_string(),
            Unavailable::Unusable { program_env, .. } => {
                format!("{program_env} names a file that cannot be run")
            }
            Unavailable::NotFound {
                program,
                recipe: true,
                ..
            } => format!("{program} is not installed"),
            Unavailable::NotFound { program, .. } => format!("{program} was not found"),
            Unavailable::Failed { indexer, reason } => format!("{indexer} failed: {reason}"),
            Unavailable::OverBudget { indexer, seconds } => {
                format!("{indexer} took longer than {seconds} s (--indexer-budget)")
            }
            Unavailable::CannotAnalyse {
                indexer,
                files,
                outside: false,
            } => format!(
                "{indexer} could not analyse more than {MAX_NOT_COVERED} files ({})",
                files.join(", ")
            ),
            Unavailable::CannotAnalyse { indexer, files, .. } => format!(
                "{indexer} could not analyse {}, which is not a file of the export",
                files.join(", ")
            ),
            Unavailable::Remembered {
                indexer,
                over_budget: Some(seconds),
                ..
            } => format!(
                "{indexer} took longer than {seconds} s when it last ran on this tree \
                 (--indexer-budget)"
            ),
            Unavailable::Remembered {
                indexer, detail, ..
            } => format!("{indexer} failed when it last ran on this tree: {detail}"),
            Unavailable::OverFileBudget {
                path: Some(path),
                seconds,
            } => format!(
                "{path} took longer than {seconds} s to analyse; add it to .leyline/ignore, \
                 or raise --file-budget"
            ),
            Unavailable::OverFileBudget {
                path: None,
                seconds,
            } => format!(
                "the definitions took longer than {seconds} s to analyse; raise --file-budget"
            ),
            Unavailable::Store { reason } => {
                format!("the dependency file cannot be used: {reason}")
            }
            Unavailable::Local { reason } => reason.clone(),
        }
    }
}

/// A file the indexer's error output named as one it could not analyse, by the
/// language's [`FailurePattern`](crate::FailurePattern): its path as the output gives
/// it, and one line of why, which may be empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub path: String,
    pub why: String,
}

/// A run of the indexer that gave no index.
#[derive(Debug, Clone, PartialEq)]
pub struct RunFailure {
    /// Why there is no index.
    pub why: Unavailable,
    /// The file the error output named, for a run that ended with a failure status and
    /// a language that gives a pattern.
    pub named: Option<Named>,
    /// The last [`ERROR_TAIL`] bytes of the program's error output; empty when there was
    /// none.
    pub tail: Vec<u8>,
    /// Whether the program was ended by a signal, other than the runner's own kill when
    /// the budget has passed: the runner's kill after [`stop_runs`] counts.
    pub signalled: bool,
    /// Whether the failure is the engine's own around the run: the program could not be
    /// started or waited on, or the runner could not make what the run needs. Such a
    /// failure says nothing about the tree.
    pub engine: bool,
}

impl RunFailure {
    /// `why`, the engine's own failure.
    fn engine(why: Unavailable) -> RunFailure {
        RunFailure {
            engine: true,
            ..RunFailure::from(why)
        }
    }
}

impl From<Unavailable> for RunFailure {
    fn from(why: Unavailable) -> RunFailure {
        RunFailure {
            why,
            named: None,
            tail: Vec::new(),
            signalled: false,
            engine: false,
        }
    }
}

/// The indexer as found: its path, the version it gives, each helper's name and
/// absolute path, and which way the program was found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub program: PathBuf,
    pub version: String,
    pub helpers: Vec<(String, PathBuf)>,
    pub by: FoundBy,
}

/// Which way the indexer was found (design 6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoundBy {
    /// The path its variable gives.
    Variable,
    /// The copy `leyline setup` installed in the user's folder.
    Setup,
    /// The first of its name on `PATH`.
    Path,
}

/// How long the version command may take.
const VERSION_BUDGET: Duration = Duration::from_secs(60);
/// The longest reason taken from a program's error output, in characters.
pub(crate) const MAX_REASON: usize = 200;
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
    let traced = crate::trace::described(&command);
    let result = wait_within(command, VERSION_BUDGET);
    crate::trace::report(traced, &result, &[("stdout", &out), ("stderr", &err)]);
    match result {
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
    // TEMPORARY: with the trace on, standard output goes to a file in the scratch folder,
    // which is emptied after the run, so that the trace can show it.
    let traced = crate::trace::described(&command);
    let standard_output = scratch.join("stdout");
    if traced.is_some() {
        command.stdout(File::create(&standard_output).map_err(io)?);
    }
    let ended_as = wait_within(command, budget);
    crate::trace::report(
        traced,
        &ended_as,
        &[("stdout", &standard_output), ("stderr", &errors)],
    );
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

/// `text` without its control characters.
fn without_control(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

/// A line of a program's output as a reason gives it: without its control characters,
/// each path that starts at the root given by its last part ([`without_root_paths`]),
/// trimmed and cut to [`MAX_REASON`] characters.
pub(crate) fn reason_line(line: &str) -> String {
    without_root_paths(&without_control(line))
        .trim()
        .chars()
        .take(MAX_REASON)
        .collect()
}

/// `text` with each path that starts at the root replaced by its last part, so that no
/// reason holds a path of the machine (indexer-failures design, 6.8). Such a path is a run
/// of characters other than white space that starts at the root ([`after_root`]), possibly
/// after one opening quote or bracket, and holds a separator after its root: all up to its
/// last separator is taken out, so `(/opt/x/a.ts:1:2)` gives `(a.ts:1:2)` and
/// `'/a/b/x.py'` gives `'x.py'` (and on Windows `'C:\a\x.py'` gives `'x.py'`).
fn without_root_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while !rest.is_empty() {
        let word = rest
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(rest.len());
        out.push_str(&rest[..word]);
        rest = &rest[word..];
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let (word, after) = rest.split_at(end);
        rest = after;
        let open = word
            .chars()
            .next()
            .filter(|c| matches!(c, '\'' | '"' | '`' | '(' | '[' | '{' | '<'))
            .map_or(0, char::len_utf8);
        let (opening, path) = word.split_at(open);
        match after_root(path).and_then(|rest| Some(&rest[rest.rfind(is_separator)? + 1..])) {
            Some(last_part) => {
                out.push_str(opening);
                out.push_str(last_part);
            }
            None => out.push_str(word),
        }
    }
    out
}

/// What follows the root of `path` when it starts at the root, read as a path of the
/// system the engine runs on: after its first character when that is a separator
/// ([`is_separator`]: `/` alone on Unix, `/` and `\` on Windows); after its first separator
/// when the system takes it for absolute otherwise (on Windows, a drive's `C:\`); else
/// none. On Unix only the first case can hold.
fn after_root(path: &str) -> Option<&str> {
    if let Some(rest) = path.strip_prefix(is_separator) {
        return Some(rest);
    }
    if Path::new(path).is_absolute() {
        return path.find(is_separator).map(|at| &path[at + 1..]);
    }
    None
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A path of this system that starts at the root, spelled with its own separator, is
    /// given by its last part; a relative one, or one with no part after its root, is
    /// left.
    #[test]
    fn a_path_from_the_root_spelled_with_the_systems_separator_is_given_by_its_last_part() {
        let root = std::env::temp_dir().join("opt").join("x");
        let path = root.join("a.ts").display().to_string();
        assert_eq!(
            without_root_paths(&format!("at ({path}:1:2)")),
            "at (a.ts:1:2)"
        );
        assert_eq!(without_root_paths(&format!("'{path}' gone")), "'a.ts' gone");
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(
            without_root_paths(&format!("see {sep}usr{sep}lib{sep}y.so now")),
            "see y.so now"
        );
        assert_eq!(
            without_root_paths(&format!("one {sep}root")),
            format!("one {sep}root")
        );
        let relative = format!("a{sep}b{sep}c is relative");
        assert_eq!(without_root_paths(&relative), relative);
    }
}
