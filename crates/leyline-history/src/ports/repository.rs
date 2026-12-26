//! The git port: a repository as the use cases read it. `Repo` implements it over git;
//! a test may implement it over anything else.

use sorcerer_leyline_store::domain::oid::Oid;

use crate::domain::folder::Folder;
use crate::domain::git::{BlobId, Change, CommitId, CommitInfo, TreeListing};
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

    /// The regular files of the commit's tree, sorted by path, without those `ignore`
    /// matches, which are only counted and named.
    ///
    /// For the working folder's id: the listing of the folder's base, with what the
    /// folder found in place of the base's at each language path it looked at. The
    /// files it read are listed; a file too large to read is listed with its size; a
    /// path it did not read for another reason is counted and named as the commit the
    /// folder becomes would count and name it, but a path refused for a name that could
    /// lead out of the folder is named and counted under no kind.
    fn files_at(&self, commit: &CommitId, ignore: &IgnoreSet) -> Result<TreeListing, Error>;

    /// The regular files that differ between two commits' trees, sorted by path.
    /// `from: None` is the empty tree.
    ///
    /// With the working folder's id as `to`: from its base, exactly the folder's own
    /// changes ([`Folder::changes`]); from another commit, the changes to the base with
    /// the folder's laid over them, language files only, a file the folder returns to
    /// the old side's blob left out. With the folder's id as `from`, an error: the
    /// folder has no tree.
    fn changed_paths(&self, from: Option<&CommitId>, to: &CommitId) -> Result<Vec<Change>, Error>;

    /// The id of the commit's root tree.
    fn tree_id(&self, commit: &CommitId) -> Result<Oid, Error>;

    /// The blob at a path in a commit; `None` when the path is not a regular file there.
    fn blob_at(&self, commit: &CommitId, path: &str) -> Result<Option<BlobId>, Error>;

    /// A blob's bytes, read through the shared repository: from the attached working
    /// folder when it holds the blob, from the object store otherwise.
    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error>;

    /// The blob, unless it is over [`MAX_FILE_BYTES`] bytes, which makes the file count
    /// as absent: `None` then, and for no blob. The size is the folder's bytes for a
    /// blob the attached working folder holds, the object's size otherwise.
    ///
    /// [`MAX_FILE_BYTES`]: crate::domain::options::MAX_FILE_BYTES
    fn within_limit(&self, blob: Option<BlobId>) -> Result<Option<BlobId>, Error>;

    /// Whether the commit is in the object store with every one of its parents.
    fn has_all_parents(&self, commit: &CommitId) -> Result<bool, Error>;

    /// Every commit reachable from `tips`, parents before children. Among commits whose
    /// parents have all come, the one with the smaller id (by its bytes) comes first, so
    /// the order is the same on every call. A parent missing from the object store is
    /// left out of `parents`, and `missing_parents` says so.
    ///
    /// When the working folder's id is among `tips`, the walk is that of the other tips
    /// and the folder's base, then the folder last, as a commit whose one parent is the
    /// base.
    fn walk(&self, tips: &[CommitId]) -> Result<Vec<CommitInfo>, Error>;
}

/// What one thread reads through its handle.
pub trait Reader {
    /// A blob's bytes, as [`Repository::read_blob`] gives them: from the attached
    /// working folder when it holds the blob, from the object store otherwise.
    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error>;
}
