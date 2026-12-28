//! What `origin` answers: the first event of the lineage of the definition a target names
//! at a commit, and each move since.

use std::collections::BTreeMap;

use sorcerer_leyline_history::domain::folder::Folder;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_store::domain::lineage::Event;
use sorcerer_leyline_store::domain::oid::Oid;

use crate::domain::answer::{Answer, Remainder};
use crate::domain::history_answer::{About, SHALLOW_NOTE, history_answer};

/// Where a definition's lineage began, and each move since.
pub(crate) struct Origin {
    /// The commit asked about: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The definition's address at the commit.
    pub(crate) address: String,
    /// The lineage's first event.
    pub(crate) first: Event,
    /// For a copy, where the definition it was copied from was then.
    pub(crate) copied_from: Option<String>,
    /// Each `renamed`, `moved` and `moved_with_parent` event after the first, in order.
    pub(crate) moves: Vec<Event>,
    /// Each event that rests on a guess, the first among them, in order.
    pub(crate) guessed: Vec<Event>,
    /// The author time of the commit of each event, in seconds since the epoch.
    pub(crate) times: BTreeMap<Oid, i64>,
    /// The history is shallow: the definition may be older than its first event.
    pub(crate) shallow: bool,
}

impl Origin {
    /// The answer `origin` writes, `answer` and `remainder` being what it says of the
    /// first event and the moves and of the guessed events, with `folder`, the working
    /// folder attached, if any: never complete on a shallow history, which a note says.
    pub(crate) fn answer<T, I>(
        &self,
        folder: Option<&Folder>,
        answer: T,
        remainder: Remainder<I>,
    ) -> Answer<T, I> {
        let mut notes = Vec::new();
        if self.shallow {
            notes.push(SHALLOW_NOTE.to_string());
        }
        let about = About {
            question: "origin",
            target: self.address.clone(),
            at: &self.commit,
            within: None,
            files_not_read: 0,
            shallow: self.shallow,
            notes,
            folder,
        };
        history_answer(about, answer, remainder)
    }
}
