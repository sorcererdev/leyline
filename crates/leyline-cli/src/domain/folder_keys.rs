//! What an answer about the working folder adds to its keys, and the word that names the
//! folder.

use serde::Serialize;

/// The revision that names the working folder.
pub(crate) const WORKTREE: &str = "WORKTREE";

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
