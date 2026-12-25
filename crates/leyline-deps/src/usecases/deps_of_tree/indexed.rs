//! The runs of the indexer on a commit's tree: run again leaving out each file a failed
//! run named, until one gives an index or leaving a file out cannot help; and what the
//! index says, read against the tree's bytes.

use std::collections::BTreeMap;
use std::path::{Path, is_separator};

use sorcerer_leyline_history::domain::git::{BlobId, CommitId};
use sorcerer_leyline_history::domain::ignore::IgnoreSet;
use sorcerer_leyline_history::error::Error;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_store::domain::oid::Oid;

use super::deps::Ask;
use super::half::Failure;
use super::key::ByRequest;
use crate::domain::config::DepsConfig;
use crate::domain::entry::Entry;
use crate::domain::index::{Index, read_scip};
use crate::domain::positions::{Positions, positions};
use crate::domain::tree::{MAX_NOT_COVERED, NotCovered, Ran, RunKind, ToRun};
use crate::domain::unavailable::{Found, MAX_REASON, RunFailure, Unavailable};
use crate::ports::workplace::Workplace;

/// What the indexer says about the commit's tree, by position, with the files it was not
/// shown: runs as [`crate::deps_at`] says, until one gives an index or fails in a way
/// that leaving a file out cannot help, and the index read against the bytes of the
/// tree's files. The files `by_request` are never exported; those it records come first
/// among the files not covered.
#[allow(clippy::too_many_arguments)]
pub(super) fn indexed<R: Repository, W: Workplace>(
    repo: &R,
    commit: &CommitId,
    config: &DepsConfig,
    found: &Found,
    workplace: &W,
    tree: &Oid,
    by_request: &ByRequest,
    ask: &Ask,
) -> Result<Result<Entry, Failure>, Error> {
    let failed = |reason: String| Unavailable::Failed {
        indexer: config.indexer.clone(),
        reason: one_line(&reason),
    };
    let mut not_covered: Vec<NotCovered> = Vec::new();
    let bytes = loop {
        let ran = workplace.run(&ToRun {
            tree,
            kind: RunKind::Commit,
            commit,
            config,
            found,
            by_request: &by_request.paths,
            left_out: &not_covered,
            edits: &BTreeMap::new(),
            budget: ask.budget,
        });
        // The place of the runs could not be had: no run.
        let Ran {
            result,
            exported,
            removed,
            ..
        } = match ran {
            Ok(ran) => ran,
            Err(why) => return Ok(Err(why.into())),
        };
        let failure = match result {
            Ok(bytes) => match removed {
                Ok(()) => break bytes,
                Err(why) => return Ok(Err(why.into())),
            },
            Err(failure) => failure,
        };
        // Kept for the user to read, never read back: a file that cannot be written or
        // removed costs only that. A run that wrote nothing removes the last run's, so
        // that no other run's error output is named as this one's.
        workplace.keep_errors(tree, &failure.tail);
        let RunFailure {
            why,
            named,
            signalled,
            engine,
            ..
        } = failure;
        let remember = !signalled && !engine;
        let Some(named) = named.filter(|_| remember) else {
            return Ok(Err(Failure { why, remember }));
        };
        // The workplace gives the name from the export's root when it is under it.
        let path = named.path;
        // The files the data file writes are never among those exported: `check_write`
        // refuses a path the export globs could produce.
        let why = if !exported.contains(&path) {
            // An absolute name outside the export is given by its last part only: it may
            // be a path of this machine.
            Unavailable::CannotAnalyse {
                indexer: config.indexer.clone(),
                files: vec![outside_name(&path)],
                outside: true,
            }
        } else if not_covered.len() >= MAX_NOT_COVERED {
            let mut files: Vec<String> = not_covered.iter().map(|f| f.path.clone()).collect();
            files.push(path);
            Unavailable::CannotAnalyse {
                indexer: config.indexer.clone(),
                files,
                outside: false,
            }
        } else {
            if let Err(why) = removed {
                return Ok(Err(why.into()));
            }
            not_covered.push(NotCovered {
                path,
                why: named.why,
            });
            let path = &not_covered[not_covered.len() - 1].path;
            (ask.on_again)(path);
            continue;
        };
        return Ok(Err(Failure::remembered(why)));
    };
    let index = match read_scip(&bytes) {
        Ok(index) => index,
        Err(e) => return Ok(Err(Failure::remembered(failed(e.to_string())))),
    };
    let positions = positions_read(repo, commit, config, &index, &BTreeMap::new())?;
    Ok(Ok(Entry {
        not_covered: by_request
            .recorded
            .iter()
            .cloned()
            .chain(not_covered)
            .collect(),
        positions,
    }))
}

/// What `index` says by position, read against the bytes of the tree: the bytes `edits`
/// gives for a path it holds, else the commit's. Every regular file the index has a
/// document for is read, whatever the ignore set and the size limit: what the index says
/// depends on the tree alone.
pub(super) fn positions_read<R: Repository>(
    repo: &R,
    commit: &CommitId,
    config: &DepsConfig,
    index: &Index,
    edits: &BTreeMap<String, Vec<u8>>,
) -> Result<Positions, Error> {
    let listing = repo.files_at(commit, &IgnoreSet::empty())?;
    let blobs: BTreeMap<&str, &BlobId> = listing
        .files
        .iter()
        .map(|f| (f.path.as_str(), &f.blob))
        .collect();
    let mut sources: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for document in &index.documents {
        if let Some(edited) = edits.get(&document.path) {
            sources.insert(&document.path, edited.clone());
        } else if let Some(blob) = blobs.get(document.path.as_str()) {
            sources.insert(&document.path, repo.read_blob(blob)?);
        }
    }
    Ok(positions(
        index,
        &|path| sources.get(path).cloned(),
        config.columns,
        &config.modules,
    ))
}

/// How a name outside the export is shown: an absolute one by its last part only, as it
/// may be a path of this machine, without control characters. A name is read as a path of
/// the system the engine runs on: it is absolute when it starts with a separator or the
/// system takes it for absolute, and its parts are split at each separator
/// ([`is_separator`]: `/` alone on Unix, `/` and `\` on Windows).
pub(super) fn outside_name(path: &str) -> String {
    let absolute = path.starts_with(is_separator) || Path::new(path).is_absolute();
    let shown = if absolute {
        path.trim_end_matches(is_separator)
            .rsplit(is_separator)
            .next()
            .unwrap_or("")
    } else {
        path
    };
    shown
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_REASON)
        .collect()
}

/// `text` on one line.
pub(crate) fn one_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// An absolute path of this system, for a test of how a named path is read.
    fn export_dir() -> PathBuf {
        std::env::temp_dir().join("deps").join("export-ab")
    }

    /// A name outside the export is shown by its last part when it is absolute, spelled
    /// with this system's separator or with `/`; a relative one is shown as it is.
    #[test]
    fn an_absolute_name_outside_the_export_is_shown_by_its_last_part() {
        let named = export_dir().join("scratch").join("x.py");
        assert_eq!(outside_name(named.to_str().unwrap()), "x.py");
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(outside_name(&format!("{sep}etc{sep}passwd{sep}")), "passwd");
        assert_eq!(outside_name("/etc/passwd"), "passwd");
        assert_eq!(outside_name("/"), "");
        assert_eq!(outside_name("sub/x.py"), "sub/x.py");
    }
}
