//! What `index` answers: the history it indexed and, with `--deps`, the dependency half
//! of each revision named.

use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::lineage::summary::HistorySummary;

use crate::domain::reports::deps_half::LanguageHalf;

/// The history indexed, and the halves asked.
pub(crate) struct Indexed {
    /// The commits walked, processed and already done, the events, and whether the
    /// history is shallow.
    pub(crate) history: HistorySummary,
    /// With `--deps` only: one entry per commit named, under the name first given for it,
    /// in the order given.
    pub(crate) halves: Option<Vec<RevisionHalves>>,
}

/// The dependency half of one revision named: each language with a file at its commit,
/// in name order, with its half or why it has none.
pub(crate) struct RevisionHalves {
    /// The revision as typed.
    pub(crate) revision: String,
    pub(crate) commit: CommitId,
    pub(crate) languages: Vec<LanguageHalf>,
}
