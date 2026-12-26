//! How a tree is indexed, and the size above which a file is not read.

use crate::domain::ignore::IgnoreSet;

/// Files larger than this are not read or indexed. Part of the lineage parameters
/// ([`params::fingerprint`](crate::domain::params::fingerprint)): a file over the limit
/// counts as absent from history.
pub const MAX_FILE_BYTES: u64 = 1_048_576;

/// How a tree is indexed.
pub struct Options {
    /// Paths left out of the listing, before any blob is read.
    pub ignore: IgnoreSet,
    /// How long one file may take to analyse before the run fails naming it. Zero or
    /// less is a budget already spent; infinity is no limit.
    pub file_budget_seconds: f64,
    /// A directory where the engine makes things for a tree while it runs, absolute with
    /// its links resolved, and which names of its entries it gives them. A reading of the
    /// working folder passes over an entry directly in that directory whose name it
    /// accepts and under which the base has no path. `None`: nothing is passed over.
    pub engine_made: Option<EngineMade>,
}

/// A directory where the engine makes things for a tree, and which names of its entries
/// it gives them ([`Options::engine_made`]).
pub type EngineMade = (std::path::PathBuf, fn(&str) -> bool);

impl Default for Options {
    /// Nothing ignored, 10 seconds a file, and nothing of the engine's passed over.
    fn default() -> Self {
        Options {
            ignore: IgnoreSet::empty(),
            file_budget_seconds: 10.0,
            engine_made: None,
        }
    }
}
