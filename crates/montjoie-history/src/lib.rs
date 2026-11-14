//! Reads git with `gix` and fills the store with each blob's definitions.

mod repo;
mod syntactic;

pub use repo::{BlobId, CommitId, Repo, TreeFile, TreeListing};
pub use syntactic::{DefAt, IndexSummary, defs_at, index_tree};

use std::path::PathBuf;

use montjoie_store::StoreError;

/// Files larger than this are not read or indexed.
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
    #[error("git: {0}")]
    Git(String),
}

pub(crate) fn git_err(e: impl std::fmt::Display) -> Error {
    Error::Git(e.to_string())
}
