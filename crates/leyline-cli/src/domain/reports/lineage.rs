//! What `lineage` answers: the lineage of the definition a target names at a commit, its
//! events, and what its text and JSON read of each.

use std::collections::BTreeMap;

use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_store::domain::lineage::{Event, LineageId};
use sorcerer_leyline_store::domain::oid::Oid;

/// The lineage of the definition a target names at a commit.
pub(crate) struct Lineage {
    /// The commit asked about: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    pub(crate) id: LineageId,
    /// The definition's address at the commit.
    pub(crate) address: String,
    /// Its events at the commit and its ancestors, oldest first.
    pub(crate) events: Vec<Event>,
    /// The author time of the commit of each event, in seconds since the epoch.
    pub(crate) times: BTreeMap<Oid, i64>,
    /// For each event, in the order of `events`: where the definition it copied lived
    /// then, for a copy; `None` for any other event, or when no address is found.
    pub(crate) copies: Vec<Option<String>>,
    /// For each event, in the order of `events`, the names before and after it, only when
    /// they were wanted: empty for an event not listed, or neither a rename nor a move.
    pub(crate) names: Option<Vec<Names>>,
}

/// A definition's own name and its container's name before and after an event that
/// changed its address, as the engine has them: names are never split here (an
/// operator's name can hold a `.`). `None` on a side the engine cannot answer for.
#[derive(Default)]
pub(crate) struct Names {
    pub(crate) old: Option<(String, String)>,
    pub(crate) new: Option<(String, String)>,
}
