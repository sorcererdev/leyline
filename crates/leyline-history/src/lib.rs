//! Reads git history and working folders, fills the store with each blob's definitions and each
//! commit's lineages, and compares two commits.

pub mod adapters;
pub mod domain;
pub mod error;
pub mod ports;
#[cfg(feature = "tuning")]
pub mod tuning;
pub mod usecases;

pub use adapters::folder::inputs_changed;
pub use adapters::repo::{Repo, tree_reads_on_this_thread};
pub use domain::def_at::DefAt;
pub use domain::folder::{Folder, Unread};
pub use domain::git::{BlobId, Change, CommitId, CommitInfo, ExportLimits, TreeFile, TreeListing};
pub use domain::ignore::IgnoreSet;
pub use domain::index_summary::IndexSummary;
pub use domain::language_files::LanguageFiles;
pub use domain::lineage::counters::{
    copy_work_on_this_thread, history_parses_on_this_thread, tree_listings_on_this_thread,
};
pub use domain::lineage::summary::{HistorySummary, Tracked};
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
pub use usecases::diff::semantic_diff;
pub use usecases::index_history::{index_folder_step, index_history};
pub use usecases::lookup::{events_at, file_lineages, lineages_at, names_at};
pub use usecases::syntactic::{defs_at, index_tree, language_files};
