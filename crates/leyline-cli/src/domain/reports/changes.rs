//! What `changes` answers: each commit that changed the definition a target names at a
//! commit, with its events and its time.

use sorcerer_leyline_history::domain::folder::Folder;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_store::domain::lineage::Event;
use sorcerer_leyline_store::domain::oid::Oid;

use crate::domain::answer::{Answer, Remainder};
use crate::domain::events::{event_address, from_address};
use crate::domain::history_answer::{About, CHANGES_NOTES, SHALLOW_NOTE, history_answer, notes};

/// The commits that changed a definition, oldest first.
pub(crate) struct Changes {
    /// The commit asked about: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The definition's address at the commit.
    pub(crate) address: String,
    /// Each commit with an event of its lineage, in the order of the events, without
    /// those that have one at `--since`.
    pub(crate) commits: Vec<CommitEvents>,
    /// The answer depends on how far back a shallow history goes: the history is shallow,
    /// and there is no `--since` or a commit listed created the definition.
    pub(crate) shallow: bool,
}

/// One commit, and what it did to the definition.
pub(crate) struct CommitEvents {
    pub(crate) commit: Oid,
    /// The commit's author time, in seconds since the epoch.
    pub(crate) seconds: i64,
    /// Its events of the lineage, in the order recorded; never empty.
    pub(crate) events: Vec<Event>,
}

impl CommitEvents {
    /// The kinds of its events, in the order recorded: `created`, `body_changed`.
    pub(crate) fn kinds(&self) -> Vec<&'static str> {
        self.events.iter().map(|e| e.kind.as_str()).collect()
    }

    /// Where the definition is after the commit.
    pub(crate) fn address(&self) -> String {
        self.events.last().map(event_address).unwrap_or_default()
    }

    /// Where it was before, when the commit renamed or moved it.
    pub(crate) fn from(&self) -> Option<String> {
        self.events.iter().find_map(from_address)
    }

    /// The lowest score among its events that rest on a guess.
    pub(crate) fn guess(&self) -> Option<f64> {
        self.events.iter().filter_map(|e| e.guess).reduce(f64::min)
    }
}

impl Changes {
    /// The answer `changes` writes, `answer` and `remainder` being what it says of the
    /// commits and of those that rest on a guess, with `folder`, the working folder
    /// attached, if any: when the history's depth matters, a note says so.
    pub(crate) fn answer<T, I>(
        &self,
        folder: Option<&Folder>,
        answer: T,
        remainder: Remainder<I>,
    ) -> Answer<T, I> {
        let mut notes = notes(&CHANGES_NOTES);
        if self.shallow {
            notes.push(SHALLOW_NOTE.to_string());
        }
        let about = About {
            question: "changes",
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
