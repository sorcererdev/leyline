//! The answer of a history question (`changed`, `changes`, `origin`, `copies`): nothing
//! elsewhere, implied or not covered; and the notes its JSON carries.

use sorcerer_leyline_history::domain::folder::Folder;
use sorcerer_leyline_history::domain::git::CommitId;

use crate::domain::answer::{Answer, Elsewhere, NOT_COVERED, Remainder};
use crate::domain::folder_keys::FolderKeys;
use crate::domain::shown::{folder_keys, shown};

/// The notes of `changes`.
pub(crate) const CHANGES_NOTES: [&str; 2] = [
    "created, body_changed and identifiers_changed are changes to the definition's code; \
     references_updated differs only by names renamed in that commit; the other kinds change \
     its address, its members or their order",
    "a commit that only formats, comments or documents is not listed",
];

/// The note of `origin`, and of `changes` on a shallow history (with `--since`, when a
/// listed commit holds a `created` event).
pub(crate) const SHALLOW_NOTE: &str =
    "the history is shallow: the definition may be older than its first event";

/// The note of `copies`.
pub(crate) const COPIES_NOTE: &str =
    "the same apart from formatting, comments, docstrings and the definition's own name";

/// What a history question's answer says besides the answer itself and its remainder.
pub(crate) struct About<'a> {
    pub(crate) question: &'static str,
    /// The definition's address, or for `changed` the path and the two revisions.
    pub(crate) target: String,
    /// The commit answered at: the working folder's id at `WORKTREE`.
    pub(crate) at: &'a CommitId,
    /// The path from the root the answer is cut to, when one was given.
    pub(crate) within: Option<String>,
    pub(crate) files_not_read: u32,
    /// The answer depends on how far back a shallow history goes.
    pub(crate) shallow: bool,
    pub(crate) notes: Vec<String>,
    /// The working folder attached to the repository, if any.
    pub(crate) folder: Option<&'a Folder>,
}

/// The answer of a history question: complete when nothing is in the remainder, every
/// file was read, the history's depth does not matter, and the working folder, when it
/// is the commit, was read whole.
pub(crate) fn history_answer<T, I>(
    about: About<'_>,
    answer: T,
    remainder: Remainder<I>,
) -> Answer<T, I> {
    let folder = folder_keys(about.folder);
    Answer {
        question: about.question,
        target: about.target,
        at: shown(about.folder, about.at),
        answer,
        complete: remainder.count == 0
            && about.files_not_read == 0
            && !about.shallow
            && folder.as_ref().is_none_or(FolderKeys::whole),
        remainder,
        elsewhere: Elsewhere::none(),
        implied: Vec::new(),
        within: about.within,
        files_not_read: about.files_not_read,
        files_not_covered: Vec::new(),
        not_covered: NOT_COVERED,
        notes: about.notes,
        target_not_covered: false,
        shallow: about.shallow,
        folder,
        edited: None,
        inputs_changed: None,
    }
}

/// `notes` as an answer holds them.
pub(crate) fn notes(notes: &[&str]) -> Vec<String> {
    notes.iter().map(|n| n.to_string()).collect()
}
