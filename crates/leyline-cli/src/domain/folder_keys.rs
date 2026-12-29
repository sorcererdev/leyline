//! What an answer about the working folder adds to its keys, the word that names the
//! folder, the rules that refuse the word where the folder is not read, and the rule that
//! the folder is answered only from the commit it stands on.

use serde::Serialize;
use sorcerer_leyline_history::domain::git::CommitId;

use crate::error::Error;

/// The revision that names the working folder.
pub(crate) const WORKTREE: &str = "WORKTREE";

/// Fails, as every place that does not read the folder does, when `rev` is the word
/// that names it.
pub(crate) fn refuse_worktree(rev: &str) -> Result<(), Error> {
    if rev == WORKTREE {
        return Err(Error::WorktreeRefused);
    }
    Ok(())
}

/// Fails when the dependency half is asked of the word that names the folder.
pub(crate) fn refuse_deps_at_worktree(rev: &str) -> Result<(), Error> {
    if rev == WORKTREE {
        return Err(Error::DepsAtWorktree);
    }
    Ok(())
}

/// Fails when a folder was read and `from`, the commit an answer goes from, is not the
/// commit it stands on (`base`, none when no folder was read): what the folder's edits
/// reach is answered only from that commit.
pub(crate) fn refuse_a_folder_not_on(
    base: Option<&CommitId>,
    from: &CommitId,
) -> Result<(), Error> {
    if base.is_some_and(|base| base != from) {
        return Err(Error::FolderNotOn);
    }
    Ok(())
}

/// What an answer about the working folder adds to its keys, after those it has.
#[derive(Serialize, Clone)]
pub(crate) struct FolderKeys {
    /// HEAD's full id: the commit the folder stands on.
    pub(crate) base: String,
    /// The paths whose syntax error was answered with HEAD's reading of the file.
    pub(crate) held: Vec<String>,
    /// The paths not read: a syntax error, and HEAD has no file there.
    pub(crate) broken: Vec<String>,
}

impl FolderKeys {
    /// Whether every file of the folder was read.
    pub(crate) fn whole(&self) -> bool {
        self.held.is_empty() && self.broken.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_store::domain::oid::Oid;

    use super::*;

    /// A commit whose id is `digit` forty times.
    fn commit(digit: char) -> CommitId {
        CommitId(Oid::from_hex(&digit.to_string().repeat(40)).unwrap())
    }

    #[test]
    fn a_folder_is_refused_unless_the_answer_goes_from_the_commit_it_stands_on() {
        let (head, other) = (commit('1'), commit('2'));
        assert!(refuse_a_folder_not_on(Some(&head), &head).is_ok());
        assert!(matches!(
            refuse_a_folder_not_on(Some(&head), &other),
            Err(Error::FolderNotOn)
        ));
        assert!(refuse_a_folder_not_on(None, &other).is_ok());
    }

    #[test]
    fn the_word_that_names_the_folder_is_refused_and_any_other_revision_passes() {
        assert!(matches!(
            refuse_worktree("WORKTREE"),
            Err(Error::WorktreeRefused)
        ));
        for rev in ["HEAD", "worktree", "v1", "WORKTREE~1"] {
            assert!(refuse_worktree(rev).is_ok(), "{rev}");
        }
    }

    #[test]
    fn the_half_asked_of_the_folder_is_refused_and_of_any_other_revision_passes() {
        assert!(matches!(
            refuse_deps_at_worktree("WORKTREE"),
            Err(Error::DepsAtWorktree)
        ));
        for rev in ["HEAD", "worktree", "v1", "WORKTREE~1"] {
            assert!(refuse_deps_at_worktree(rev).is_ok(), "{rev}");
        }
    }
}
