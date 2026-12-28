//! A revision as a person typed it, with the commit it named.

use sorcerer_leyline_history::domain::git::CommitId;

/// A revision as typed, and the commit it named when it was resolved: the working
/// folder's id for `WORKTREE`. A failure or a line names it as typed.
#[derive(Clone)]
pub(crate) struct Revision {
    pub(crate) typed: String,
    pub(crate) commit: CommitId,
}
