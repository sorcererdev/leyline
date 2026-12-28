//! The indexers as the machine has them: by variable, by `leyline setup`'s copy, on PATH.

use sorcerer_leyline_deps::{DepsConfig, Found, Unavailable};

use crate::ports::indexers::Indexers;

/// Finds an indexer as the dependency crate's `find` does, from the process's
/// environment.
pub(crate) struct FoundIndexers;

impl Indexers for FoundIndexers {
    fn find(&self, config: &DepsConfig) -> Result<Found, Unavailable> {
        sorcerer_leyline_deps::find(config)
    }
}
