//! Walking history into lineages: every commit reachable from some tips, parents
//! first, matched against its first parent and written to the store as one record
//! (design 5.5, 6.2).
//!
//! A commit's record holds a state (the lineage of each definition) for each language
//! file whose blob differs from the first parent's, and the events the commit caused.
//! [`file_lineages`] finds a file's state at any commit from those records.

mod commit;
mod copies;
mod counters;
mod index;
mod lookup;
mod merge;
mod summary;

pub(crate) use lookup::check_state;
pub use lookup::{events_at, file_lineages, lineages_at, names_at};

pub use counters::{
    copy_work_on_this_thread, history_parses_on_this_thread, tree_listings_on_this_thread,
};
use counters::{count_copy_work, count_listing};
pub use index::{index_folder_step, index_history};
pub use summary::{HistorySummary, Tracked};
