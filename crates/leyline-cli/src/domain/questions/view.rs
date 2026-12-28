//! The revision an answer is about, and how it writes the definitions of the table it
//! was asked of.

use std::collections::BTreeSet;

use sorcerer_leyline_deps::domain::lists::without_ordinals;

use crate::domain::answer::Answer;
use crate::domain::questions::worktree::Worktree;

/// The note of every answer about the working folder.
const FROM_HEAD: &str = "answered from the dependency half of HEAD";

/// The revision an answer is about, and how it writes the definitions of the table it
/// was asked of: as they are at the commit, or as they are in the working folder.
pub(crate) struct View {
    /// The revision as the answer names it.
    pub(crate) at: String,
    /// None at a commit.
    pub(crate) folder: Option<Worktree>,
}

impl View {
    /// The address of the definition at `address` in the table, as the answer writes
    /// it; none for one removed in the working folder.
    pub(crate) fn here(&self, address: &str) -> Option<String> {
        match &self.folder {
            None => Some(address.to_string()),
            Some(w) => w.here(address),
        }
    }

    /// The path of the file of the definition at `here`, an address as the answer
    /// writes it; `at_commit` is its file's path in the table.
    pub(crate) fn path_of<'a>(&'a self, here: &str, at_commit: &'a str) -> &'a str {
        match &self.folder {
            Some(w) => w
                .defs
                .get(here)
                .map_or(at_commit, |(path, _)| path.as_str()),
            None => at_commit,
        }
    }

    /// Adds to `answer`, about the working folder, its keys, the note and `edited`, and
    /// makes it not complete when anything was edited, held or not read.
    pub(crate) fn finish<T>(&self, answer: &mut Answer<T>, edited: BTreeSet<String>) {
        let Some(w) = &self.folder else {
            return;
        };
        let edited: BTreeSet<String> = edited.iter().map(|a| without_ordinals(a)).collect();
        answer.complete =
            answer.complete && edited.is_empty() && w.keys.whole() && w.inputs_changed.is_empty();
        answer.notes.push(FROM_HEAD.to_string());
        answer.folder = Some(w.keys.clone());
        answer.edited = Some(edited.into_iter().collect());
        answer.inputs_changed = Some(w.inputs_changed.clone());
    }
}
