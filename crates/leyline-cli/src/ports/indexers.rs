//! Where a language's indexer is.

use sorcerer_leyline_deps::domain::config::DepsConfig;
use sorcerer_leyline_deps::domain::unavailable::{Found, Unavailable};

/// Finds a language's indexer: its program, version and helpers, or why it cannot be had
/// (not found, or a variable that names a file that cannot be run).
pub(crate) trait Indexers {
    /// The indexer `config` names, as the dependency crate's `Ask::find` is given it.
    fn find(&self, config: &DepsConfig) -> Result<Found, Unavailable>;
}
