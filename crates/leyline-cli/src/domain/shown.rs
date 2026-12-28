//! How an answer names a commit, and the keys it adds when the commit is the working
//! folder's, from the folder attached to the repository, if any.

use sorcerer_leyline_history::domain::folder::Folder;
use sorcerer_leyline_history::domain::git::CommitId;

use crate::domain::folder_keys::{FolderKeys, WORKTREE};

/// A revision as an answer names it: `WORKTREE` for the folder's id, else the full id.
pub(crate) fn shown(folder: Option<&Folder>, commit: &CommitId) -> String {
    match folder {
        Some(f) if f.id == *commit => WORKTREE.to_string(),
        _ => commit.0.to_hex(),
    }
}

/// The keys an answer about the folder adds; `None` for a commit.
pub(crate) fn folder_keys(folder: Option<&Folder>) -> Option<FolderKeys> {
    folder.map(|f| FolderKeys {
        base: f.base.0.to_hex(),
        held: f.held.clone(),
        broken: f.broken.clone(),
    })
}
