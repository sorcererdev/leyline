//! What differs between two commits: the answer of the semantic diff, as plain values.

use sorcerer_leyline_lang::domain::renames::Renames;
use sorcerer_leyline_store::domain::lineage::EventKind;

/// What differs between two commits. Every list is sorted by address; each definition
/// of either end is in at most one list.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct SemanticDiff {
    /// Definitions nothing at the first commit continues: addresses at the second.
    pub added: Vec<String>,
    /// Definitions nothing at the second commit continues: addresses at the first.
    pub removed: Vec<String>,
    pub changed: Vec<ChangedDef>,
    pub reordered: Vec<ReorderedDef>,
    /// Sorted by `to`.
    pub moved: Vec<MovedDef>,
    /// Definitions whose address is the same, or that moved with their container under
    /// their own name, and that differ only by names renamed elsewhere.
    pub references_updated: Vec<UpdatedDef>,
    /// Changed language files in which no definition is in any list above.
    pub formatting_only_files: u32,
    /// Every definition of the second commit, in a file that differs, that continues one
    /// of the first, whatever list it is in: sorted by `to`, then `from`.
    pub pairs: Vec<PairedDef>,
    /// What the matcher is sure was renamed between the two ends: no guessed pair
    /// supplies a rename.
    pub renames: Renames,
}

/// A definition of the second commit and the one of the first it continues.
#[derive(Clone, PartialEq, Debug)]
pub struct PairedDef {
    /// At the first commit.
    pub from: String,
    /// At the second commit.
    pub to: String,
    /// As for [`ChangedDef::guess`].
    pub guess: Option<f64>,
    /// Its address at the second commit is in [`SemanticDiff::changed`].
    pub changed: bool,
}

/// A definition whose content changed.
#[derive(Clone, PartialEq, Debug)]
pub struct ChangedDef {
    /// At the second commit.
    pub address: String,
    /// At the first commit, when it differs.
    pub from: Option<String>,
    /// `BodyChanged` or `IdentifiersChanged`.
    pub kind: EventKind,
    /// For `IdentifiersChanged`: the old and new identifiers no rename explains.
    pub renaming: Vec<(String, String)>,
    /// The lowest score among the guesses that link the two versions (pass 3's score for
    /// the pair, whichever pass linked it), when any does.
    pub guess: Option<f64>,
}

/// A container whose continuing members are in a different order.
#[derive(Clone, PartialEq, Debug)]
pub struct ReorderedDef {
    /// At the second commit.
    pub address: String,
    /// At the first commit, when it differs.
    pub from: Option<String>,
    /// As for [`ChangedDef::guess`].
    pub guess: Option<f64>,
}

/// A definition whose references alone were updated.
#[derive(Clone, PartialEq, Debug)]
pub struct UpdatedDef {
    /// At the second commit.
    pub address: String,
    /// As for [`ChangedDef::guess`].
    pub guess: Option<f64>,
}

/// A definition whose address changed by more than its container's (it moved, or its
/// own name changed), and whose content did not change beyond names renamed elsewhere.
#[derive(Clone, PartialEq, Debug)]
pub struct MovedDef {
    /// At the first commit.
    pub from: String,
    /// At the second commit.
    pub to: String,
    /// Its text differs only by renamed names, its own rename included: the content
    /// event is `references_updated`, or there is none and the two `shape` hashes
    /// differ. False for a container that only gained or lost members. The syntax alone
    /// cannot show that a renamed name still means the same thing.
    pub references_updated: bool,
    /// As for [`ChangedDef::guess`].
    pub guess: Option<f64>,
}
