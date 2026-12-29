//! What `defs` answers: a commit's definitions, those under a path when one was given.

use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::index_summary::IndexSummary;

/// The definitions of a commit, in the order the store gives them, and what indexing
/// its tree reported.
pub(crate) struct Defs {
    /// The commit asked: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// Every definition of the commit, or those of the files at or under the path given.
    pub(crate) definitions: Vec<DefAt>,
    /// The files indexed, parsed, cached and skipped.
    pub(crate) summary: IndexSummary,
}
