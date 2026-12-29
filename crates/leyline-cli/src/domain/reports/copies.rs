//! What `copies` answers: the definitions of the same shape as the one a target names.

use sorcerer_leyline_history::domain::folder::Folder;
use sorcerer_leyline_history::domain::git::CommitId;

use crate::domain::answer::{Answer, Remainder};
use crate::domain::history_answer::{About, COPIES_NOTE, history_answer, notes};

/// The definitions at a commit that are copies of the one a target names.
pub(crate) struct Copies {
    /// The commit asked about: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The address of the definition the target names.
    pub(crate) address: String,
    /// The addresses of the other definitions of its shape, sorted.
    pub(crate) found: Vec<String>,
    /// The files of its language that were not read.
    pub(crate) unread: u32,
}

impl Copies {
    /// The answer `copies` writes, with `folder`, the working folder attached, if any:
    /// complete when every file of the language was read.
    pub(crate) fn answer(self, folder: Option<&Folder>) -> Answer<Vec<String>> {
        let about = About {
            question: "copies",
            target: self.address,
            at: &self.commit,
            within: None,
            files_not_read: self.unread,
            shallow: false,
            notes: notes(&[COPIES_NOTE]),
            folder,
        };
        history_answer(about, self.found, Remainder::whole(Vec::new()))
    }
}
