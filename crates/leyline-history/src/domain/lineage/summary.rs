//! What a history run reports, and a definition with its lineage.

use sorcerer_leyline_store::domain::lineage::LineageId;

use crate::domain::def_at::DefAt;

#[derive(Default, PartialEq, Eq, Debug)]
pub struct HistorySummary {
    /// Commits reachable from the tips.
    pub commits: u32,
    /// Of those, the commits written by this run.
    pub processed: u32,
    /// Of those, the commits the store already had.
    pub already_done: u32,
    /// Events written by this run.
    pub events: u32,
    /// Some commit has a parent absent from the object store (a shallow clone).
    pub shallow: bool,
    /// The store held lineages computed while a parent now present was missing (a
    /// shallow clone, since deepened): this run cleared them all and computed the
    /// history of the tips again.
    pub rebuilt: bool,
}

/// A definition at a commit and its lineage.
pub struct Tracked {
    pub def: DefAt,
    pub lineage: LineageId,
}
