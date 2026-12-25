//! The git port: a repository as the use cases read it. `Repo` implements it over git;
//! a test may implement it over anything else.

use std::path::Path;

use sorcerer_leyline_store::domain::oid::Oid;

use crate::domain::folder::Folder;
use crate::domain::git::{BlobId, Change, CommitId, CommitInfo, ExportLimits, TreeListing};
use crate::domain::ignore::IgnoreSet;
use crate::error::Error;

/// A git repository as the use cases read it, shared between threads.
pub trait Repository: Sync {
    /// One thread's handle for its reads.
    type Reader<'a>: Reader
    where
        Self: 'a;

    /// A handle for the calling thread, through which it reads blobs. A thread that
    /// reads many blobs takes one and keeps it, rather than reading through the
    /// shared repository.
    fn reader(&self) -> Self::Reader<'_>;

    /// The working folder this repository answers for, if one is attached.
    fn folder(&self) -> Option<&Folder>;

    /// The working folder, when `commit` is its id; `None` for any other commit.
    fn folder_of(&self, commit: &CommitId) -> Option<&Folder>;

    /// The regular files of the commit's tree, without those `ignore` matches, which
    /// are only counted and named.
    fn files_at(&self, commit: &CommitId, ignore: &IgnoreSet) -> Result<TreeListing, Error>;

    /// The regular files that differ between two commits' trees, sorted by path.
    /// `from: None` is the empty tree.
    fn changed_paths(&self, from: Option<&CommitId>, to: &CommitId) -> Result<Vec<Change>, Error>;

    /// The id of the commit's root tree.
    fn tree_id(&self, commit: &CommitId) -> Result<Oid, Error>;

    /// The blob at a path in a commit; `None` when the path is not a regular file there.
    fn blob_at(&self, commit: &CommitId, path: &str) -> Result<Option<BlobId>, Error>;

    /// A blob's bytes, read through the shared repository.
    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error>;

    /// The blob, unless it is over the size limit, which makes the file count as
    /// absent: `None` then, and for no blob.
    fn within_limit(&self, blob: Option<BlobId>) -> Result<Option<BlobId>, Error>;

    /// Whether the commit is in the object store with every one of its parents.
    fn has_all_parents(&self, commit: &CommitId) -> Result<bool, Error>;

    /// Every commit reachable from `tips`, parents before children.
    fn walk(&self, tips: &[CommitId]) -> Result<Vec<CommitInfo>, Error>;

    /// Writes the regular files of the commit's tree whose paths `include` accepts
    /// under `dir`, within `limits`. Returns the number of files written.
    fn export_tree(
        &self,
        commit: &CommitId,
        dir: &Path,
        include: &dyn Fn(&str) -> bool,
        limits: ExportLimits,
    ) -> Result<u64, Error>;
}

/// What one thread reads through its handle.
pub trait Reader {
    /// A blob's bytes.
    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error>;
}
