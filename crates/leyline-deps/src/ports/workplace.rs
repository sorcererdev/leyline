//! The indexer's workplace for one tree: what a run of the indexer needs of the disk and
//! of processes. The scratch workplace implements it in the directory of the dependency
//! file; a test may implement it over anything else.

use sorcerer_leyline_store::domain::oid::Oid;

use crate::domain::tree::{Ran, ToRun};
use crate::domain::unavailable::Unavailable;

/// Where the indexer runs on a tree, and what is kept of a run that failed.
pub trait Workplace {
    /// The tree's lock, held until the value is dropped.
    type Lock;

    /// Takes the lock of `tree`, waiting while another holds it. A wait that is stopped,
    /// or a lock that cannot be had, is the half unavailable.
    fn lock(&self, tree: &Oid) -> Result<Self::Lock, Unavailable>;

    /// One run of the indexer as `run` says: what an earlier run left removed, the tree
    /// exported without the files left out, the edits laid over it and the data file's
    /// files written beside them, the program run there within the budget, and what the
    /// run made removed. `Err` when the place of the run cannot be had, before anything
    /// is removed or run: no run then.
    fn run(&self, run: &ToRun<'_>) -> Result<Ran, Unavailable>;

    /// Keeps `tail`, the end of a failed run's error output, as the last for `tree`; a
    /// run that wrote none removes the last kept. What cannot be kept is not said.
    fn keep_errors(&self, tree: &Oid, tail: &[u8]);
}
