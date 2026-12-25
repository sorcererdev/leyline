//! The dependency half of one commit (design 8.2, 8.6): what the index says about the
//! commit's tree, from the dependency file or from a run of the indexer on the tree
//! exported, and what is derived from it against the definitions the engine reads.
//!
//! Only what the index says is stored, with the files the indexer was not shown, keyed
//! by the tree, the language, the indexer, its version, the mode, the language's
//! `deps.toml`, [`POSITIONS_VERSION`](crate::POSITIONS_VERSION) and the files left out
//! by request: it depends on nothing else. So is a run that failed, so that it is not
//! run again (indexer-failures design, 6.6). The graph and the `meaning` hashes depend
//! also on the ignore set and the size limit, which decide the files read, so they are
//! derived on every call and never stored. The table of names ([`places_at`]) is kept
//! beside what the index says, under the same key and a hash of what else it was
//! derived from.
//!
//! The disk and the indexer's process are reached through the [`Workplace`] port alone:
//! its lock, its runs, and the error output it keeps.
//!
//! [`Workplace`]: crate::ports::workplace::Workplace

mod deps;
mod derive;
mod edited;
mod half;
mod indexed;
mod key;
mod places;

pub use deps::{Ask, deps_at, positions_at};
pub use edited::edited_tree;
pub(crate) use indexed::one_line;
pub use places::places_at;
