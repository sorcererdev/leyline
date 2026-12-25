//! Reads git with `gix` and fills the store with each blob's definitions and each
//! commit's lineages, and compares two commits.

mod diff;
pub mod domain;
mod folder;
mod lineage;
pub mod ports;
mod repo;
mod syntactic;
mod walk;

pub use diff::{
    ChangedDef, MovedDef, PairedDef, ReorderedDef, SemanticDiff, UpdatedDef, semantic_diff,
};
pub use domain::ignore::IgnoreSet;
pub use domain::matching::{
    EventDraft, GivenPair, MatchError, MatchWork, Matching, Origin, Outcome, Side, SideFile,
    match_commit, match_with, match_work_on_this_thread,
};
pub use folder::{Folder, Unread, inputs_changed};
pub use lineage::{
    HistorySummary, Tracked, copy_work_on_this_thread, events_at, file_lineages,
    history_parses_on_this_thread, index_folder_step, index_history, lineages_at, names_at,
    tree_listings_on_this_thread,
};
pub use repo::{
    BlobId, Change, CommitId, ExportLimits, Repo, TreeFile, TreeListing, tree_reads_on_this_thread,
};
pub use syntactic::{DefAt, IndexSummary, LanguageFiles, defs_at, index_tree, language_files};
pub use walk::CommitInfo;

pub use domain::params;

use std::path::PathBuf;

use sorcerer_leyline_store::StoreError;

/// Files larger than this are not read or indexed. Part of the lineage parameters
/// ([`params::fingerprint`]): a file over the limit counts as absent from history.
pub const MAX_FILE_BYTES: u64 = 1_048_576;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("not a git repository: {0}")]
    NotARepository(PathBuf),
    #[error("the repository has no commits")]
    EmptyRepository,
    #[error("unknown revision: {0}")]
    UnknownRevision(String),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("not indexed: {0}")]
    NotIndexed(String),
    #[error("history not indexed: {0}")]
    HistoryNotIndexed(String),
    #[error("git: {0}")]
    Git(String),
    /// A file of the working folder that another program held, so that it could not be
    /// read then ([`sorcerer_leyline_platform::files::held_by_another_program`]); said as
    /// [`Error::Git`] is.
    #[error("git: {0}")]
    HeldByAnother(String),
    #[error("cannot export the tree: {0}")]
    Export(String),
    #[error(
        "{path} took longer than {seconds} s to analyse; add it to .leyline/ignore, \
         or raise --file-budget"
    )]
    OverBudget { path: String, seconds: f64 },
    #[error("cannot read the ignore file {0}: {1}")]
    IgnoreFile(String, String),
    #[error("the repository has no working folder")]
    NoWorkingFolder,
    #[error(
        "WORKTREE cannot be read with sparse checkout on: the files git left out would read as deleted"
    )]
    SparseCheckout,
    #[error(
        "the store would write the working folder's record: it must be told to keep it unwritten"
    )]
    FolderNotKept,
}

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

pub(crate) fn git_err(e: impl std::fmt::Display) -> Error {
    Error::Git(e.to_string())
}

impl Error {
    /// Whether this is a file that another program held so that it could not be read
    /// then: it may be read once that program lets it go.
    pub fn held_by_another(&self) -> bool {
        matches!(self, Error::HeldByAnother(_))
    }
}
