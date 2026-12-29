//! A revision as a person typed it, made the commit it names.

use sorcerer_leyline_history::domain::git::CommitId;

use crate::error::Error;

/// A revision as typed, made the commit it names, for a use case that resolves it again
/// after something a user can observe: `index --deps` asks each revision's half after
/// the history is indexed, and `changes --since` resolves its revision again to find the
/// commits of the lineage there.
pub(crate) trait TypedRevisions {
    /// The commit `typed` names as git resolves it: `HEAD`, a branch, a tag or an id, or a
    /// prefix of one. `HEAD` is git's HEAD as it is now, not the commit an attached folder
    /// was read on. [`Error::History`] when it names none.
    fn commit_of(&self, typed: &str) -> Result<CommitId, Error>;
}
