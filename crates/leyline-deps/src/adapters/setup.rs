//! `leyline setup` in the library: installing a language's indexer into the user's
//! folder, and proving the copy before it takes its final name (design 6.2).
//!
//! Only a folder under its final name ([`copy_dir`]) is ever looked in. A copy is made
//! in a new folder beside it, named `.<final>.new-<unique>`, and renamed to the final
//! name only once it is proved, so a copy under the final name is whole or absent. The
//! last step runs under a lock beside the final name, so that two runs at once end with
//! one whole copy and neither removes a copy the other proved.

use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use sorcerer_leyline_lang::Language;

use sorcerer_leyline_platform::files::program_on;

use crate::adapters::runner::{
    Ended, TempDir, by_variable, ended, last_line, on_path, wait_within,
};
use crate::adapters::scratch_workplace::write_files as write_config;
use crate::{DepsConfig, FoundBy, SetupConfig, Unavailable, copy_dir, find_in, read_scip, run};

/// What `setup` did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupDone {
    /// A proved copy was already under its final name: nothing was fetched.
    AlreadyInstalled,
    /// A copy was installed and proved, and is under its final name.
    Installed,
}

/// Why `setup` stopped. Whatever it is, the new folder is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetupError {
    /// A helper or the installer was not found: not by its variable (unset or empty), not
    /// on `PATH`. Its name and the variable that can name it.
    Missing {
        program: String,
        program_env: String,
    },
    /// The variable of a helper or of the installer is set, and what it names cannot be
    /// run. Nothing else is tried: an explicit override never falls through.
    Unusable {
        program: String,
        program_env: String,
    },
    /// The installer ran and failed, or ran past its budget: one line.
    Installer { reason: String },
    /// The copy is not the pinned version, or did not index the sample: one line.
    NotProved { reason: String },
    /// A folder or file could not be made, written or renamed: one line.
    Local { reason: String },
}

/// How long the installer may run before it is stopped.
const INSTALL_BUDGET: Duration = Duration::from_secs(10 * 60);
/// How long the copy may take to index the sample.
const SAMPLE_BUDGET: Duration = Duration::from_secs(120);
/// How old a folder left beside the final name by a run that was killed must be before
/// a later run removes it.
const LEFTOVER_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// Whether a whole copy is under its final name: its program is there and runnable
/// ([`program_at`] finds it).
pub fn installed(
    home: &Path,
    language: &Language,
    config: &DepsConfig,
    recipe: &SetupConfig,
) -> bool {
    let dir = final_dir(home, language, config, recipe);
    program_at(&program_place(&dir, &recipe.program)).is_some()
}

/// The place of the recipe's `program` in the copy at `dir`: `dir` joined with each of
/// the program's components in turn, so that the path is spelled with the system's
/// separator throughout (the recipe writes `/` between them).
pub(crate) fn program_place(dir: &Path, program: &str) -> PathBuf {
    Path::new(program)
        .components()
        .fold(dir.to_path_buf(), |path, c| path.join(c))
}

/// The program the system runs at `place`, found in its folder by its name with
/// [`program_on`]: on Unix `place` itself when it can be run; on Windows the file of
/// that name with an extension of `PATHEXT` (the command file an installer may write), as
/// the folder spells it. None when nothing there can be run.
pub(crate) fn program_at(place: &Path) -> Option<PathBuf> {
    program_on(place.parent()?, place.file_name()?.to_str()?)
}

fn final_dir(
    home: &Path,
    language: &Language,
    config: &DepsConfig,
    recipe: &SetupConfig,
) -> PathBuf {
    copy_dir(home, language.name, &config.indexer, &recipe.version)
}

/// Installs `language`'s indexer under `home` and proves it (design 6.2). `say` gets
/// each line for the user, before the step it describes; what was done, the result,
/// is the caller's to say, and nothing is said when a proved copy is already there.
///
/// The helpers and the installer are found through `env`, then on `path`; the
/// installer itself runs with this process's environment, in the new folder, with
/// standard input closed, and is stopped after ten minutes. Proving a copy is finding
/// it as the engine would, with nothing but that copy to find, its version equal to the
/// recipe's, then indexing a tree made as the engine makes an exported one, the
/// recipe's sample and the files `deps.toml` writes, which must give an index the
/// engine's reader takes with a document for the sample.
pub fn setup(
    language: &'static Language,
    config: &DepsConfig,
    recipe: &SetupConfig,
    home: &Path,
    env: &dyn Fn(&str) -> Option<OsString>,
    path: Option<&OsStr>,
    say: &dyn Fn(&str),
) -> Result<SetupDone, SetupError> {
    let home = std::path::absolute(home)
        .map_err(|e| local(format!("cannot use the folder {}: {e}", home.display())))?;
    let final_dir = final_dir(&home, language, config, recipe);
    let (Some(parent), Some(final_name)) = (final_dir.parent(), final_dir.file_name()) else {
        return Err(local(format!(
            "cannot use the folder {}",
            final_dir.display()
        )));
    };
    let prover = Prover {
        config,
        recipe,
        env,
        path,
    };

    // 1. The helpers, then the installer.
    for helper in &config.helpers {
        find_program(&helper.program, &helper.program_env, env, path)?;
    }
    let installer = find_program(&recipe.installer, &recipe.installer_env, env, path)?;

    // 2. A proved copy under the final name.
    let what = format!("{} {}", config.indexer, recipe.version);
    if exists(&final_dir) && prover.prove(&final_dir).is_ok() {
        return Ok(SetupDone::AlreadyInstalled);
    }

    // 3. What is about to be done.
    say(&format!("installing {what} into {}", final_dir.display()));
    let mut command = recipe.installer.clone();
    for arg in &recipe.args {
        command.push(' ');
        command.push_str(arg);
    }
    say(&format!(
        "running {command} ({}) in a new folder beside it: {} fetches what its files list, \
         from where its own configuration says",
        installer.display(),
        recipe.installer
    ));

    // 4. A new folder beside the final one, the recipe's files, the installer.
    remove_leftovers(parent, final_name);
    std::fs::create_dir_all(parent)
        .map_err(|e| local(format!("cannot make {}: {e}", parent.display())))?;
    let new = make_unique(parent, final_name, "new")?;
    let outcome = (|| {
        write_files(language, recipe, &new)?;
        run_installer(&installer, recipe, &new)?;
        // 5. Proving the copy.
        say(&format!("checking {what} on a one-file tree"));
        prover.prove(&new)?;
        // 6. The final name.
        prover.put_in_place(&new, &final_dir, parent, final_name)
    })();
    // Gone already when it was renamed; else it is this run's own, never another's.
    let _ = remove_all(&new);
    outcome?;
    Ok(SetupDone::Installed)
}

fn local(reason: String) -> SetupError {
    SetupError::Local { reason }
}

fn not_proved(reason: String) -> SetupError {
    SetupError::NotProved { reason }
}

/// Whether anything, a link included, is at `path`.
fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

/// A program found by its variable when it is set and not empty, else on `path`.
/// Named by its variable and not runnable: `Unusable`, and `path` is not looked at.
/// Not named and not on `path`: `Missing`.
fn find_program(
    program: &str,
    program_env: &str,
    env: &dyn Fn(&str) -> Option<OsString>,
    path: Option<&OsStr>,
) -> Result<PathBuf, SetupError> {
    match by_variable(program, program_env, env) {
        Some(given) => given.map_err(|_| SetupError::Unusable {
            program: program.to_string(),
            program_env: program_env.to_string(),
        }),
        None => on_path(program, path).ok_or_else(|| SetupError::Missing {
            program: program.to_string(),
            program_env: program_env.to_string(),
        }),
    }
}

/// `.<final>.<kind>-<pid>-<nanos>-<n>`: a name beside the final one that no other run
/// uses and that nothing takes for a copy.
fn sibling_name(final_name: &OsStr, kind: &str) -> OsString {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut name = sibling_prefix(final_name, kind);
    name.push(format!("{}-{nanos}-{n}", std::process::id()));
    name
}

fn sibling_prefix(final_name: &OsStr, kind: &str) -> OsString {
    let mut name = OsString::from(".");
    name.push(final_name);
    name.push(format!(".{kind}-"));
    name
}

/// A new directory beside the final one, made by this call and by no other.
fn make_unique(parent: &Path, final_name: &OsStr, kind: &str) -> Result<PathBuf, SetupError> {
    loop {
        let dir = parent.join(sibling_name(final_name, kind));
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(local(format!("cannot make {}: {e}", dir.display()))),
        }
    }
}

/// Removes what runs that were killed left beside the final name more than a day ago.
/// Nothing is ever looked in; what cannot be removed is left.
fn remove_leftovers(parent: &Path, final_name: &OsStr) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    let prefixes = [
        sibling_prefix(final_name, "new"),
        sibling_prefix(final_name, "old"),
    ];
    for entry in entries.flatten() {
        let name = entry.file_name();
        if !prefixes
            .iter()
            .any(|p| name.as_encoded_bytes().starts_with(p.as_encoded_bytes()))
        {
            continue;
        }
        let old = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > LEFTOVER_AGE);
        if old {
            let _ = remove_all(&entry.path());
        }
    }
}

/// Removes `path`, a directory with everything in it or anything else, following no
/// link.
fn remove_all(path: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(path)?.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    }
}

/// `relative` under `dir`, when it is one or more plain components.
fn under(dir: &Path, relative: &str) -> Option<PathBuf> {
    let path = Path::new(relative);
    let plain =
        !relative.is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)));
    plain.then(|| dir.join(path))
}

/// Writes `text` at `relative` under `dir`, making the directories above it.
fn write_under(dir: &Path, relative: &str, text: &str) -> Result<(), SetupError> {
    let path = under(dir, relative).ok_or_else(|| {
        local(format!(
            "{relative:?} is not a relative path of plain components"
        ))
    })?;
    if let Some(above) = path.parent() {
        std::fs::create_dir_all(above)
            .map_err(|e| local(format!("cannot make {}: {e}", above.display())))?;
    }
    std::fs::write(&path, text).map_err(|e| local(format!("cannot write {}: {e}", path.display())))
}

/// The recipe's files, as the binary carries them, into the new folder.
fn write_files(language: &Language, recipe: &SetupConfig, dir: &Path) -> Result<(), SetupError> {
    for name in &recipe.files {
        let text = language
            .setup_file(name)
            .ok_or_else(|| local(format!("the recipe's file {name} is not carried")))?;
        write_under(dir, name, text)?;
    }
    Ok(())
}

/// Runs the installer in `dir` with this process's environment and standard input
/// closed; its output goes to files outside `dir`, read only for the last line.
fn run_installer(installer: &Path, recipe: &SetupConfig, dir: &Path) -> Result<(), SetupError> {
    let logs = TempDir::new().map_err(|e| local(format!("cannot make a directory: {e}")))?;
    let (out, err) = (logs.0.join("out"), logs.0.join("err"));
    let create = |path: &Path| {
        File::create(path).map_err(|e| local(format!("cannot write {}: {e}", path.display())))
    };
    let mut command = Command::new(installer);
    command
        .args(&recipe.args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(create(&out)?)
        .stderr(create(&err)?);
    let failed = |reason: String| SetupError::Installer { reason };
    match wait_within(command, INSTALL_BUDGET) {
        Err(e) => Err(failed(format!("cannot run {}: {e}", installer.display()))),
        Ok(Ended::OverBudget) => Err(failed(format!(
            "{} took longer than {} s and was stopped",
            recipe.installer,
            INSTALL_BUDGET.as_secs()
        ))),
        Ok(Ended::Stopped) => Err(failed(format!("{} was stopped", recipe.installer))),
        Ok(Ended::Exited(status)) if !status.success() => Err(failed(
            last_line(&err, None)
                .or_else(|| last_line(&out, None))
                .unwrap_or_else(|| ended(status)),
        )),
        Ok(Ended::Exited(_)) => Ok(()),
    }
}

/// What proving a copy needs.
struct Prover<'a> {
    config: &'a DepsConfig,
    recipe: &'a SetupConfig,
    env: &'a dyn Fn(&str) -> Option<OsString>,
    path: Option<&'a OsStr>,
}

impl Prover<'_> {
    /// Proves the copy in `dir`: found as the engine finds it, with only that copy to
    /// find; its version the recipe's; and, run as the engine runs it on a tree made as
    /// the engine makes one (the sample and the files `deps.toml` writes), it gives an
    /// index the engine can read that has a document for the sample.
    fn prove(&self, dir: &Path) -> Result<(), SetupError> {
        let (config, recipe) = (self.config, self.recipe);
        // Checked when the recipe was read.
        debug_assert!(under(dir, &recipe.program).is_some(), "{}", recipe.program);
        let place = program_place(dir, &recipe.program);
        // The indexer can only be the copy: its variable is hidden, and an executable
        // file given as the setup copy is taken before `PATH` is looked at.
        let Some(program) = program_at(&place) else {
            return Err(not_proved(format!(
                "{} is not there, or cannot be run",
                place.display()
            )));
        };
        let env = |name: &str| {
            if name == config.program_env {
                None
            } else {
                (self.env)(name)
            }
        };
        let found = find_in(config, Some(&program), &env, self.path).map_err(|u| match u {
            Unavailable::Unusable {
                program,
                program_env,
            } => SetupError::Unusable {
                program,
                program_env,
            },
            Unavailable::NotFound {
                program,
                program_env,
                ..
            } => SetupError::Missing {
                program,
                program_env,
            },
            other => not_proved(other.reason()),
        })?;
        if found.by != FoundBy::Setup || found.program != program {
            return Err(not_proved(format!(
                "{} was found instead of the copy",
                found.program.display()
            )));
        }
        if found.version != recipe.version {
            return Err(not_proved(format!(
                "{} says its version is {}, not {}",
                config.indexer, found.version, recipe.version
            )));
        }
        // The trial tree, as the engine makes an exported tree: the sample, then the
        // files the language's `deps.toml` writes beside it, its configuration, which
        // ends the indexer's search for one at the tree's root.
        let work = TempDir::new().map_err(|e| local(format!("cannot make a directory: {e}")))?;
        let tree = work.0.join("tree");
        write_under(&tree, &recipe.sample.path, &recipe.sample.text)?;
        write_config(&tree, &config.write)
            .map_err(|why| local(format!("the trial tree could not be made: {why}")))?;
        let bytes = match run(
            config,
            &found,
            &tree,
            &work.0.join("scratch"),
            SAMPLE_BUDGET,
        )
        .map_err(|f| f.why)
        {
            Ok(bytes) => bytes,
            Err(Unavailable::Local { reason }) => return Err(local(reason)),
            Err(other) => {
                return Err(not_proved(format!(
                    "on a one-file tree, {}",
                    other.reason()
                )));
            }
        };
        // Read as the engine reads the index of a real run; it must hold the sample.
        let index = read_scip(&bytes)
            .map_err(|e| not_proved(format!("on a one-file tree, {}: {e}", config.indexer)))?;
        if !index.documents.iter().any(|d| d.path == recipe.sample.path) {
            return Err(not_proved(format!(
                "on a one-file tree, the index {} wrote holds no document for {}",
                config.indexer, recipe.sample.path
            )));
        }
        Ok(())
    }

    /// Renames the proved copy `new` to `final_dir`, under a lock beside it. A proved
    /// copy already there is kept, and `new` is left for the caller to remove; anything
    /// else there is moved aside first, then removed, so that the final name never
    /// holds a half copy.
    fn put_in_place(
        &self,
        new: &Path,
        final_dir: &Path,
        parent: &Path,
        final_name: &OsStr,
    ) -> Result<(), SetupError> {
        let mut lock_name = OsString::from(".");
        lock_name.push(final_name);
        lock_name.push(".lock");
        let lock_path = parent.join(lock_name);
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&lock_path)
            .map_err(|e| local(format!("cannot open {}: {e}", lock_path.display())))?;
        lock.lock()
            .map_err(|e| local(format!("cannot lock {}: {e}", lock_path.display())))?;
        let rename = |from: &Path, to: &Path| {
            std::fs::rename(from, to).map_err(|e| {
                local(format!(
                    "cannot rename {} to {}: {e}",
                    from.display(),
                    to.display()
                ))
            })
        };
        if !exists(final_dir) {
            return rename(new, final_dir);
        }
        if self.prove(final_dir).is_ok() {
            // Another run put a proved copy there while this one installed.
            return Ok(());
        }
        let aside = parent.join(sibling_name(final_name, "old"));
        rename(final_dir, &aside)?;
        if let Err(e) = rename(new, final_dir) {
            let _ = std::fs::rename(&aside, final_dir);
            return Err(e);
        }
        let _ = remove_all(&aside);
        Ok(())
    }
}
