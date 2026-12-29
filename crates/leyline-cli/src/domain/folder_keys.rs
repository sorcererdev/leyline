//! What an answer about the working folder adds to its keys, the word that names the
//! folder, and the rules that refuse the word where the folder is not read.

use serde::Serialize;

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
    use super::*;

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
