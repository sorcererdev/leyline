//! Walking history into lineages: every commit reachable from some tips, parents
//! first, matched against its first parent and written to the store as one record
//! (design 5.5, 6.2).
//!
//! A commit's record holds a state (the lineage of each definition) for each language
//! file whose blob differs from the first parent's, and the events the commit caused.
//! [`file_lineages`](super::lookup::file_lineages) finds a file's state at any commit
//! from those records.

mod commit;
mod copies;
mod index;
mod merge;

pub use index::{index_folder_step, index_history};
