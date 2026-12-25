//! What matching is given: the two sides of a comparison, and the pairs known
//! beforehand.

use sorcerer_leyline_lang::domain::parsed::ParsedFile;
use sorcerer_leyline_store::domain::lineage::LineageId;

/// One side of a comparison: the files that differ, as they are on that side.
pub struct Side<'a> {
    pub files: Vec<SideFile<'a>>,
}

pub struct SideFile<'a> {
    pub path: String,
    pub parsed: ParsedFile<'a>,
    /// On the old side: the lineage of each definition. Empty on the new side.
    pub lineages: Vec<LineageId>,
}

/// A pair already known before matching.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GivenPair {
    /// An old (file, index), in the caller's order.
    pub old: (usize, usize),
    /// A new (file, index), likewise.
    pub new: (usize, usize),
    /// Some when the link is a guess. A guessed pair records no rename, and its Outcome
    /// carries this score (the lower, if the matcher has its own).
    pub guess: Option<f64>,
}
