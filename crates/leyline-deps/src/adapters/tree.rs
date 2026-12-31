//! The dependency half of one commit over the disk: the four calls of the command line,
//! each with the directory of the dependency file, which is the indexer's workplace
//! ([`ScratchWorkplace`]), and the use case run there.

use std::collections::BTreeMap;
use std::path::Path;

use sorcerer_leyline_history::{CommitId, Error, Options, Repo};
use sorcerer_leyline_lang::{Grammars, Language};
use sorcerer_leyline_store::DepsStore;

use super::scratch_workplace::ScratchWorkplace;
use crate::domain::tree::{Edited, NotCovered, TreeDeps, TreePlaces, TreePositions};
use crate::domain::unavailable::Unavailable;
use crate::usecases::deps_of_tree::{self, Ask};
// Named by the doc comments alone.
#[cfg(doc)]
use crate::domain::places::PLACES_VERSION;
#[cfg(doc)]
use crate::domain::tree::{Kept, MAX_NOT_COVERED, key_config_without};
#[cfg(doc)]
use sorcerer_leyline_history::language_files;

/// The dependency half of `commit` for `language`.
///
/// A language without `deps.toml` has none. Otherwise the indexer is looked for first,
/// since its version is part of the key. What the index says is taken from `deps` when
/// stored. Else, without `ask.run`, the half is [`Unavailable::NotStored`]. Else a failed
/// run remembered for the key is the half unavailable for it
/// ([`Unavailable::Remembered`]), without running, unless that run was over a budget
/// smaller than `ask.budget`.
///
/// The files **left out by request** are those of the tree that the data file's `export`
/// globs match and that `options.ignore` matches or [`Ask::leave_out`] names; one both
/// matched and named counts as ignored. When there are any, their paths are in the key,
/// the ignored ones and those asked for as two lists ([`key_config_without`]), so a half
/// made with them left out answers only for a call that leaves out the same.
///
/// When the indexer runs, the files of the tree that the data file's `export` globs
/// match, but those left out by request, are exported to `dir/export-<tree>`, at most
/// 500,000 files and 2 GiB, the files the data file's `write` lists are written there
/// beside them (not counted against the limits), the indexer runs there with the scratch
/// directory `dir/scratch-<tree>`, and both are removed whatever happened. When a run
/// fails naming, by the data file's failure pattern, a file it exported, that file is
/// left out of a new export and the indexer runs again, [`Ask::on_again`] called first,
/// up to [`MAX_NOT_COVERED`] files; a sixth, or a name that is not such a file, is
/// [`Unavailable::CannotAnalyse`]. The end of each failing run's error output is written
/// to `dir/errors-<tree>.txt`, replacing the last; a failing run that wrote none removes
/// it. A success stores what the index says with the files not covered: those
/// [`Ask::leave_out`] names that are left out, with their why, then those the indexer
/// named; [`MAX_NOT_COVERED`] counts only the latter.
/// A failure of the indexer (failed, over its budget, or a file it named that cannot be
/// left out) is remembered unless a signal ended it; the engine's own failures (an
/// export, the directory, a program that could not be started or waited on) are not.
/// A name outside the export that is absolute is given by its last part only. `dir` is
/// the directory of the dependency file.
///
/// One process at a time indexes a tree: from removing the directories to storing what
/// the index says or the failure, it holds an exclusive lock on the file
/// `dir/lock-<tree>`, which the system releases when the process ends, and which is left
/// in place. Once it has the lock it looks in `deps` again, so a tree another process
/// stored or failed on meanwhile is not indexed twice.
///
/// The files of the language that [`language_files`] gives under `options` are then
/// parsed with `grammars`, within the file budget, and the graph and the `meaning`
/// hashes derived; a file over the budget makes the half unavailable. So does an error
/// of `deps`, an entry that does not decode included ([`Unavailable::Store`]): the
/// dependency file is a cache, and a damaged one must not stop a syntactic answer: a
/// failure that cannot be remembered is [`Unavailable::Store`] too. Only what would also fail a syntactic
/// command is an `Err`: git cannot be read, or the language's grammar cannot be had
/// from `grammars`, which is asked only when there is a file to parse.
#[allow(clippy::too_many_arguments)]
pub fn deps_at<D: DepsStore, G: Grammars + ?Sized>(
    repo: &Repo,
    deps: &mut D,
    dir: &Path,
    grammars: &G,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
) -> Result<Result<TreeDeps, Unavailable>, Error> {
    let workplace = ScratchWorkplace::new(dir, repo);
    deps_of_tree::deps_at(
        repo, deps, &workplace, grammars, commit, language, options, ask,
    )
}

/// What the index says of `commit`'s tree: stored, or from a run of the indexer when
/// `ask` allows it. The key, the run, the lock and what is stored are those of
/// [`deps_at`], which derives the graph from the same row; no file is read or parsed
/// here. What makes [`deps_at`] unavailable for the index makes this so.
pub fn positions_at<D: DepsStore>(
    repo: &Repo,
    deps: &mut D,
    dir: &Path,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
) -> Result<Result<TreePositions, Unavailable>, Error> {
    let workplace = ScratchWorkplace::new(dir, repo);
    deps_of_tree::positions_at(repo, deps, &workplace, commit, language, options, ask)
}

/// What the indexer says of `commit`'s tree with `edits` laid over, and the graph the
/// engine derives from it: each path of `edits` holds these bytes instead of the
/// commit's. `left_out` is left out from the start, with what the ignore set and
/// `ask.leave_out` leave out. The indexer runs once, in directories of its own,
/// `dir/export-edited-<tree>` and `dir/scratch-edited-<tree>`, both removed afterwards,
/// while the tree's lock is held: a run that fails, or that names a file it could not
/// analyse, is the [`Unavailable`] of that failure. Nothing is stored and no failure is
/// remembered; `ask.run`, `ask.on_run` and `ask.on_again` are not used. The byte ranges
/// are those of the edited bytes. A path of `edits` that the export does not hold is an
/// error.
///
/// The graph is derived as [`deps_at`] derives a commit's, by the same code, from the
/// same files of the language under `options`: those the commit's tree gives, each read
/// with the bytes of `edits` when it has them, else with the commit's. The edits change
/// the bytes of the files read, not which are. The files left out, by request and
/// `left_out`, are not covered, as a commit's are. No `meaning` hash is derived, and
/// the graph is neither stored nor remembered: [`deps_at`] of the commit is unchanged.
/// Without the walks of `meaning` and their part of the file budget, an edited tree
/// can be had where [`deps_at`] of the commit it would be is over the budget; the graph
/// itself is the same.
#[allow(clippy::too_many_arguments)]
pub fn edited_tree<G: Grammars + ?Sized>(
    repo: &Repo,
    dir: &Path,
    grammars: &G,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
    edits: &BTreeMap<String, Vec<u8>>,
    left_out: &[NotCovered],
) -> Result<Result<Edited, Unavailable>, Error> {
    let workplace = ScratchWorkplace::new(dir, repo);
    deps_of_tree::edited_tree(
        repo, &workplace, grammars, commit, language, options, ask, edits, left_out,
    )
}

/// The table of names of `commit` for `language`: every name of the files
/// [`deps_at`] reads, with its place and what it is.
///
/// The key is made as [`deps_at`] makes it, and beside it a hash of what else the table
/// is derived from: [`PLACES_VERSION`], each file read with its blob, the paths of the
/// language's files not read, the file budget, the language's data and its
/// normalization version. Unless `fresh`, a table stored under both that decodes is
/// returned as [`Kept::Read`], from the listing of the tree alone: no blob is read and
/// no file parsed. Otherwise what the index says is had as [`deps_at`] has it, the
/// indexer run or not by `ask`, and the table built from the files parsed, stored in
/// place of any other of the key, and returned as [`Kept::Derived`]. A table stored that
/// does not decode is derived again. The dependency file is a cache: an error reading
/// or writing the table is not a failure, and the table is derived and returned. What
/// makes [`deps_at`] unavailable makes the table so, and only what it gives as an `Err`
/// is one here.
#[allow(clippy::too_many_arguments)]
pub fn places_at<D: DepsStore, G: Grammars + ?Sized>(
    repo: &Repo,
    deps: &mut D,
    dir: &Path,
    grammars: &G,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
    fresh: bool,
) -> Result<Result<TreePlaces, Unavailable>, Error> {
    let workplace = ScratchWorkplace::new(dir, repo);
    deps_of_tree::places_at(
        repo, deps, &workplace, grammars, commit, language, options, ask, fresh,
    )
}
