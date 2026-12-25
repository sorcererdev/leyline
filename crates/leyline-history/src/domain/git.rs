//! The ids, listings and commits that git gives, as plain values.

use sorcerer_leyline_store::domain::oid::Oid;

use crate::domain::folder::Folder;

/// A commit's object id.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CommitId(pub Oid);

/// A blob's object id.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BlobId(pub Oid);

/// A regular file that differs between two trees.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    pub path: String,
    /// The blob before, if the file existed.
    pub old: Option<BlobId>,
    /// The blob after, if the file exists.
    pub new: Option<BlobId>,
}

pub struct TreeFile {
    pub path: String,
    pub blob: BlobId,
    pub size: u64,
}

pub struct TreeListing {
    /// Regular files only, sorted by path bytes.
    pub files: Vec<TreeFile>,
    /// Regular files whose paths are not UTF-8.
    pub skipped_non_utf8: u32,
    /// Symbolic links, which are never followed or read.
    pub skipped_symlinks: u32,
    /// Submodule entries, whose trees belong to another repository.
    pub skipped_submodules: u32,
    /// Regular files whose paths the ignore set matches.
    pub skipped_ignored: u32,
    /// The paths of the regular files ignored, of those whose paths are not UTF-8, and of
    /// the symbolic links, in no order. A path that is not UTF-8 is in its lossy form, as
    /// `String::from_utf8_lossy` gives it. Submodules are not named.
    pub skipped_paths: Vec<String>,
}

/// The most one export may write: files, and bytes over all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportLimits {
    pub files: u64,
    pub bytes: u64,
}

/// One commit's place in the graph.
pub struct CommitInfo {
    pub id: CommitId,
    /// Parents present in the object store, in the commit's own order.
    pub parents: Vec<CommitId>,
    /// Seconds since the epoch, UTC. Only displayed: the committer's time when the
    /// author line cannot be read, and 0 when neither can.
    pub author_time: i64,
    /// Some parent is absent from the object store (a shallow clone's boundary).
    pub missing_parents: bool,
}

impl CommitInfo {
    /// The working folder's place: its only parent is its base, its author time is 0.
    pub(crate) fn of_folder(folder: &Folder) -> CommitInfo {
        CommitInfo {
            id: folder.id.clone(),
            parents: vec![folder.base.clone()],
            author_time: 0,
            missing_parents: false,
        }
    }
}
