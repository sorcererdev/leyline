//! What matching answers: the outcome of each definition, what was deleted and renamed,
//! and the error when a file takes too long.

use sorcerer_leyline_lang::domain::renames::Renames;
use sorcerer_leyline_store::domain::lineage::EventKind;

/// What became of one definition of the new side.
#[derive(Clone, PartialEq, Debug)]
pub struct Outcome {
    /// Into `new.files[file].parsed.defs().defs`.
    pub file: usize,
    pub index: usize,
    pub origin: Origin,
    /// Events for this definition's lineage in this commit: `moved` or
    /// `moved_with_parent`, `renamed`, one content event, `reordered`, each when it
    /// applies.
    pub events: Vec<EventDraft>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum Origin {
    /// It continues an old definition; `guess` is the score, above 0 and at most 1, when
    /// the link is a guess.
    Continues {
        old_file: usize,
        old_index: usize,
        guess: Option<f64>,
    },
    /// It is new; `copied_from` is an old definition that survives with the same `shape`.
    Created { copied_from: Option<(usize, usize)> },
}

#[derive(Clone, PartialEq, Debug)]
pub struct EventDraft {
    pub kind: EventKind,
    /// For `identifiers_changed`: the old and new identifiers that differ, less those
    /// this commit renamed. Empty for every other kind.
    pub renaming: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct Matching {
    /// One per new definition, in (file, index) order.
    pub outcomes: Vec<Outcome>,
    /// Old definitions nothing continues, in (file, index) order.
    pub deleted: Vec<(usize, usize)>,
    /// What this commit renamed: the renames given, and those found by the passes that
    /// do not guess.
    pub renames: Renames,
}

/// A question to a ParsedFile ran out of budget; `path` is the file it was asked of.
#[derive(thiserror::Error, Clone, PartialEq, Eq, Debug)]
pub enum MatchError {
    #[error("{path} took too long to analyse while matching")]
    OverBudget { path: String },
}
