//! What a caller asks, and the half and the positions of a commit.

use std::collections::BTreeMap;
use std::time::Duration;

use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::options::Options;
use sorcerer_leyline_history::error::Error;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::domain::registry::Language;
use sorcerer_leyline_lang::domain::renames::Renames;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::deps_store::DepsStore;

use super::derive::{Meanings, derive};
use super::half::half;
use super::key::keyed;
use crate::domain::config::DepsConfig;
use crate::domain::tree::{IndexerId, TreeDeps, TreePositions};
use crate::domain::unavailable::{Found, Unavailable};
use crate::ports::workplace::Workplace;

/// What a caller asks of [`deps_at`].
pub struct Ask<'a> {
    /// Whether the indexer may run when nothing is stored for the tree.
    pub run: bool,
    /// How long one run may take.
    pub budget: Duration,
    /// Renames under which `meaning` is computed a second time.
    pub renames: Option<&'a Renames>,
    /// Finds the language's indexer: [`find`](crate::find) on the command line.
    pub find: &'a dyn Fn(&DepsConfig) -> Result<Found, Unavailable>,
    /// Called once just before the indexer first starts: after the tree's lock is held
    /// and nothing was found stored or remembered, before the tree is exported. Never
    /// when what the index says is stored, nor without [`Ask::run`].
    pub on_run: &'a dyn Fn(),
    /// Called with a file's path just before each further run, which leaves that file
    /// out because the run before named it.
    pub on_again: &'a dyn Fn(&str),
    /// Paths a caller asks to have left out, each with the why to record. A path that is
    /// not a file the export would hold leaves nothing out.
    pub leave_out: &'a [(String, String)],
}

/// The dependency half of `commit` for `language`, as [`crate::deps_at`] says, the
/// indexer run in `workplace` and the files parsed with `grammars`.
#[allow(clippy::too_many_arguments)]
pub fn deps_at<R: Repository, D: DepsStore, W: Workplace, G: Grammars + ?Sized>(
    repo: &R,
    deps: &mut D,
    workplace: &W,
    grammars: &G,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
) -> Result<Result<TreeDeps, Unavailable>, Error> {
    let keyed = match keyed(repo, commit, language, options, ask)? {
        Ok(keyed) => keyed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let entry = match half(repo, deps, workplace, commit, &keyed, ask)? {
        Ok(entry) => entry,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let indexer = IndexerId {
        name: keyed.key.indexer,
        version: keyed.key.version,
        mode: keyed.key.mode,
    };
    derive(
        repo,
        grammars,
        commit,
        language,
        keyed.config,
        options,
        &BTreeMap::new(),
        Meanings::Hashed(ask.renames),
        &entry,
        indexer,
    )
}

/// What the index says of `commit`'s tree, as [`crate::positions_at`] says, the indexer
/// run in `workplace`.
pub fn positions_at<R: Repository, D: DepsStore, W: Workplace>(
    repo: &R,
    deps: &mut D,
    workplace: &W,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
) -> Result<Result<TreePositions, Unavailable>, Error> {
    let keyed = match keyed(repo, commit, language, options, ask)? {
        Ok(keyed) => keyed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let entry = match half(repo, deps, workplace, commit, &keyed, ask)? {
        Ok(entry) => entry,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    Ok(Ok(TreePositions {
        indexer: IndexerId {
            name: keyed.key.indexer,
            version: keyed.key.version,
            mode: keyed.key.mode,
        },
        positions: entry.positions,
        not_covered: entry.not_covered,
    }))
}
