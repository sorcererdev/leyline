//! Reads git with `gix` and fills the store with each blob's definitions and each
//! commit's lineages, and compares two commits.

pub mod adapters;
mod diff;
pub mod domain;
pub mod error;
mod lineage;
pub mod ports;
mod syntactic;
#[cfg(feature = "tuning")]
pub mod tuning;

pub use adapters::folder::inputs_changed;
pub use adapters::repo::{Repo, tree_reads_on_this_thread};
pub use diff::semantic_diff;
pub use domain::def_at::DefAt;
pub use domain::folder::{Folder, Unread};
pub use domain::git::{BlobId, Change, CommitId, CommitInfo, ExportLimits, TreeFile, TreeListing};
pub use domain::ignore::IgnoreSet;
pub use domain::index_summary::IndexSummary;
pub use domain::language_files::LanguageFiles;
pub use domain::matching::{
    EventDraft, GivenPair, MatchWork, Matching, Origin, Outcome, Side, SideFile, match_commit,
    match_with, match_work_on_this_thread,
};
pub use domain::options::{EngineMade, MAX_FILE_BYTES, Options};
pub use domain::params;
pub use domain::semantic_diff::{
    ChangedDef, MovedDef, PairedDef, ReorderedDef, SemanticDiff, UpdatedDef,
};
pub use error::{Error, MatchError};
pub use lineage::{
    HistorySummary, Tracked, copy_work_on_this_thread, events_at, file_lineages,
    history_parses_on_this_thread, index_folder_step, index_history, lineages_at, names_at,
    tree_listings_on_this_thread,
};
pub use syntactic::{defs_at, index_tree, language_files};
