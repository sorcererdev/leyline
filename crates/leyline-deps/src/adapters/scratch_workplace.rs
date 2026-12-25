//! The indexer's workplace in the directory of the dependency file: a lock file for each
//! tree, the export and the scratch directory of a run beside it, and the file that keeps
//! a tree's last failed run's error output.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf, is_separator};

use sorcerer_leyline_history::{Error, ExportLimits, Repo};
use sorcerer_leyline_store::Oid;

use crate::adapters::runner::{POLL, run, runs_stopped, stopped};
use crate::domain::config::WriteFile;
use crate::domain::tree::{EDITED, EXPORT, LOCK, Ran, RunKind, SCRATCH, ToRun, errors_file_name};
use crate::domain::unavailable::{RunFailure, Unavailable};
use crate::ports::workplace::Workplace;
use crate::usecases::deps_of_tree::one_line;

/// The most one export writes: past either, the half is unavailable (design 8.2).
const EXPORT_LIMITS: ExportLimits = ExportLimits {
    files: 500_000,
    bytes: 2 * 1024 * 1024 * 1024,
};

/// The workplace of one call in `dir`, the directory of the dependency file, the trees
/// exported from `repo`. The place of the runs is had at the first run and kept for the
/// next ones of the call, which are on the same tree and of the same kind.
pub(crate) struct ScratchWorkplace<'a> {
    dir: &'a Path,
    repo: &'a Repo,
    /// Where the runs of the call are, once the first has had it.
    place: RefCell<Option<Place>>,
}

/// The place of the runs on one tree of one kind: their directories and the spellings of
/// the export.
struct Place {
    tree: Oid,
    kind: RunKind,
    dirs: RunDirs,
    spellings: Vec<String>,
}

impl<'a> ScratchWorkplace<'a> {
    /// The workplace in `dir` for trees of `repo`.
    pub(crate) fn new(dir: &'a Path, repo: &'a Repo) -> ScratchWorkplace<'a> {
        ScratchWorkplace {
            dir,
            repo,
            place: RefCell::new(None),
        }
    }
}

impl Workplace for ScratchWorkplace<'_> {
    type Lock = std::fs::File;

    fn lock(&self, tree: &Oid) -> Result<std::fs::File, Unavailable> {
        lock_tree(self.dir, tree)
    }

    fn run(&self, to_run: &ToRun<'_>) -> Result<Ran, Unavailable> {
        let mut place = self.place.borrow_mut();
        let Place {
            dirs, spellings, ..
        } = match &mut *place {
            Some(had) if had.tree == *to_run.tree && had.kind == to_run.kind => had,
            slot => {
                let word = match to_run.kind {
                    RunKind::Commit => "",
                    RunKind::Edited => EDITED,
                };
                let (dirs, spellings) = RunDirs::at(self.dir, to_run.tree, word)?;
                slot.insert(Place {
                    tree: to_run.tree.clone(),
                    kind: to_run.kind,
                    dirs,
                    spellings,
                })
            }
        };
        let mut ran = run_once(self.repo, dirs, to_run);
        // A file the run named is given from the export's root when it is under it.
        if let Err(failure) = &mut ran.result
            && let Some(named) = &mut failure.named
        {
            let path = match within(&named.path, spellings) {
                Cow::Borrowed(same) if std::ptr::eq(same, named.path.as_str()) => None,
                path => Some(path.into_owned()),
            };
            if let Some(path) = path {
                named.path = path;
            }
        }
        Ok(ran)
    }

    fn keep_errors(&self, tree: &Oid, tail: &[u8]) {
        let errors = self.dir.join(errors_file_name(tree));
        let _ = if tail.is_empty() {
            remove(&errors)
        } else {
            std::fs::write(&errors, tail)
        };
    }
}

/// Takes the exclusive lock on the file `dir/lock-<tree>`, made if it is not there; the
/// system releases it when the file is closed or the process ends. While another holds
/// it, it is asked for again every [`POLL`]; after [`crate::stop_runs`] the wait ends,
/// and the lock is not taken.
fn lock_tree(dir: &Path, tree: &Oid) -> Result<std::fs::File, Unavailable> {
    let lock_name = format!("{LOCK}{}", tree.to_hex());
    let lock_path = dir.join(&lock_name);
    let unusable = |e: io::Error| directory_unusable(format!("cannot lock {lock_name}: {e}"));
    let file = std::fs::create_dir_all(dir)
        .and_then(|()| {
            OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&lock_path)
        })
        .map_err(unusable)?;
    loop {
        if runs_stopped() {
            return Err(Unavailable::Local {
                reason: "the indexer's runs were stopped".to_string(),
            });
        }
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(POLL),
            Err(std::fs::TryLockError::Error(e)) => return Err(unusable(e)),
        }
    }
}

/// The export and the scratch directory of one tree, side by side, and their names.
struct RunDirs {
    export: PathBuf,
    export_name: String,
    scratch: PathBuf,
    scratch_name: String,
}

impl RunDirs {
    /// The directories of a run on `tree` under `dir`: `export-<tree>` and
    /// `scratch-<tree>` with `kind` after the first word, with `dir`'s links resolved, as
    /// the indexer sees its working directory, so that the export can be taken off the
    /// front of a path it names; and the spellings of the export a path may be named
    /// under.
    fn at(dir: &Path, tree: &Oid, kind: &str) -> Result<(RunDirs, Vec<String>), Unavailable> {
        let real = sorcerer_leyline_platform::paths::canonical(dir)
            .map_err(|e| directory_unusable(format!("cannot resolve it: {e}")))?;
        let hex = tree.to_hex();
        let (export_name, scratch_name) = (
            format!("{EXPORT}{kind}{hex}"),
            format!("{SCRATCH}{kind}{hex}"),
        );
        let dirs = RunDirs {
            export: real.join(&export_name),
            scratch: real.join(&scratch_name),
            export_name,
            scratch_name,
        };
        let spellings = [dirs.export.clone(), dir.join(&dirs.export_name)]
            .iter()
            .filter_map(|p| std::path::absolute(p).ok()?.to_str().map(str::to_string))
            .collect();
        Ok((dirs, spellings))
    }

    /// Removes both, whatever is in them; the first that cannot be removed is said.
    fn remove(&self) -> Result<(), Unavailable> {
        let mut removed = Ok(());
        for (d, name) in [
            (&self.export, &self.export_name),
            (&self.scratch, &self.scratch_name),
        ] {
            if let Err(e) = remove(d) {
                removed = removed.and(Err(directory_unusable(format!(
                    "cannot remove {name}: {e}"
                ))));
            }
        }
        removed
    }
}

/// One run of the indexer as `to_run` says, on the tree exported without the files
/// `by_request` and `left_out`: both directories removed first, the export made, each
/// path of `edits` in it rewritten with its new bytes, the files the data file writes
/// added, the indexer run there, and both removed again.
fn run_once(repo: &Repo, dirs: &RunDirs, to_run: &ToRun<'_>) -> Ran {
    let ToRun {
        commit,
        config,
        found,
        by_request,
        left_out,
        edits,
        budget,
        ..
    } = *to_run;
    if let Err(why) = dirs.remove() {
        return Ran {
            result: Err(why.into()),
            exported: BTreeSet::new(),
            unexported: None,
            removed: Ok(()),
        };
    }
    // After `stop_runs` no tree is exported: the export may take long.
    if runs_stopped() {
        return Ran {
            result: Err(stopped(config)),
            exported: BTreeSet::new(),
            unexported: None,
            removed: Ok(()),
        };
    }
    let not_exported = |why: String| {
        RunFailure::from(Unavailable::Local {
            reason: one_line(&format!("the tree could not be exported: {why}")),
        })
    };
    let globs = config.export_set();
    let exported = RefCell::new(BTreeSet::new());
    let include = |path: &str| {
        let shown = globs.is_match(path)
            && !by_request.contains(path)
            && !left_out.iter().any(|f| f.path == path);
        if shown {
            exported.borrow_mut().insert(path.to_string());
        }
        shown
    };
    let mut unexported = None;
    let ran = match repo.export_tree(commit, &dirs.export, &include, EXPORT_LIMITS) {
        Err(e) => {
            // `export_tree` names paths from `dir`, which holds the export.
            Err(not_exported(match e {
                Error::Export(why) | Error::Git(why) | Error::HeldByAnother(why) => why,
                other => other.to_string(),
            }))
        }
        Ok(_) => match edit_export(&dirs.export, &exported.borrow(), edits) {
            Err(Edit::Missing(path)) => {
                unexported = Some(path.clone());
                Err(not_exported(format!("{path} is not in the export")))
            }
            Err(Edit::Write(why)) => Err(not_exported(why)),
            Ok(()) => match write_files(&dirs.export, &config.write) {
                Err(why) => Err(not_exported(why)),
                Ok(()) => run(config, found, &dirs.export, &dirs.scratch, budget),
            },
        },
    };
    Ran {
        result: ran,
        exported: exported.into_inner(),
        unexported,
        removed: dirs.remove(),
    }
}

/// Why the edits could not be laid over the export.
enum Edit {
    /// The path is not among the files exported.
    Missing(String),
    /// The file could not be rewritten.
    Write(String),
}

/// Rewrites each path of `edits` in `export` with its new bytes. Every path is checked to
/// be among `exported` before any is written.
fn edit_export(
    export: &Path,
    exported: &BTreeSet<String>,
    edits: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Edit> {
    if let Some(path) = edits.keys().find(|p| !exported.contains(*p)) {
        return Err(Edit::Missing(path.clone()));
    }
    for (path, bytes) in edits {
        let at = export.join(path);
        let wrote = remove(&at).and_then(|()| std::fs::write(&at, bytes));
        wrote.map_err(|e| Edit::Write(format!("cannot write {path}: {e}")))?;
    }
    Ok(())
}

/// `name` from the root of the export when it starts with one of `spellings` of the
/// export's directory and a separator, with each separator written `/`, as a name in the
/// export is; `.` when it is that directory; else `name` itself. A name is read as a path
/// of the system the engine runs on: a separator is what [`is_separator`] says (`/` alone
/// on Unix, `/` and `\` on Windows).
fn within<'n>(name: &'n str, spellings: &[String]) -> Cow<'n, str> {
    for spelling in spellings {
        if let Some(rest) = name.strip_prefix(spelling.as_str()) {
            if rest.is_empty() {
                return Cow::Borrowed(".");
            }
            if let Some(rest) = rest.strip_prefix(is_separator) {
                return with_slashes(rest);
            }
        }
    }
    Cow::Borrowed(name)
}

/// `name` with each separator that is not `/` written `/`; `name` itself when it has none,
/// which is always so on Unix.
fn with_slashes(name: &str) -> Cow<'_, str> {
    if name.contains(|c| c != '/' && is_separator(c)) {
        Cow::Owned(
            name.chars()
                .map(|c| if is_separator(c) { '/' } else { c })
                .collect(),
        )
    } else {
        Cow::Borrowed(name)
    }
}

/// Writes the files the data file lists into the export, each with exactly its text: the
/// indexer's configuration, which ends its search for one at the export's root (design
/// 8.2). A file is only ever created: a directory on its way that is not one, a link
/// included, or a file already there is an error naming the file's path in the export.
/// `setup` writes them into its trial tree with this same function.
pub(crate) fn write_files(export: &Path, files: &[WriteFile]) -> Result<(), String> {
    for file in files {
        let failed = |e: io::Error| format!("cannot write {}: {e}", file.path);
        let mut at = export.to_path_buf();
        let parts: Vec<&str> = file.path.split('/').collect();
        let (name, dirs) = parts.split_last().expect("checked when the file was read");
        for dir in dirs {
            at.push(dir);
            match std::fs::symlink_metadata(&at) {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => {
                    return Err(format!(
                        "cannot write {}: {dir} is not a directory",
                        file.path
                    ));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    std::fs::create_dir(&at).map_err(failed)?;
                }
                Err(e) => return Err(failed(e)),
            }
        }
        at.push(name);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&at)
            .and_then(|mut out| out.write_all(file.text.as_bytes()))
            .map_err(failed)?;
    }
    Ok(())
}

/// Removes `path`, a directory with everything in it or anything else, following no
/// link; nothing there is not an error.
fn remove(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// The dependency directory could not be used: its lock, or removing what a run leaves.
fn directory_unusable(why: String) -> Unavailable {
    Unavailable::Local {
        reason: one_line(&format!("the dependency directory cannot be used: {why}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An absolute path of this system, for a test of how a named path is read.
    fn export_dir() -> PathBuf {
        std::env::temp_dir().join("deps").join("export-ab")
    }

    /// A name spelled with this system's separator, under the export, is that file of the
    /// export, written with `/`; one under no spelling is itself.
    #[test]
    fn a_name_under_the_export_spelled_with_the_systems_separator_is_its_file() {
        let export = export_dir();
        let spellings = [export.to_str().unwrap().to_string()];
        let named = export.join("sub").join("c.py");
        assert_eq!(within(named.to_str().unwrap(), &spellings), "sub/c.py");
        let sep = std::path::MAIN_SEPARATOR;
        let named = format!("{}{sep}sub{sep}c.py", export.display());
        assert_eq!(within(&named, &spellings), "sub/c.py");
        assert_eq!(within(export.to_str().unwrap(), &spellings), ".");
        // `/` is a separator on every system.
        let named = format!("{}/a.py", export.display());
        assert_eq!(within(&named, &spellings), "a.py");
        // Not under it: a name that only begins with its spelling, or another path.
        let named = format!("{}x{sep}a.py", export.display());
        assert_eq!(within(&named, &spellings), named);
        assert_eq!(within("a.py", &spellings), "a.py");
    }
}
