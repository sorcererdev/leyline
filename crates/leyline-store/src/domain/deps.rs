//! The dependency cache: the key of what an indexer said about a tree (design 8.6).

use crate::domain::oid::Oid;

/// The key of what an indexer said about a tree: every field decides it, and only a
/// change to one of them costs an indexer run.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct DepsKey {
    /// The commit's root tree.
    pub tree: Oid,
    pub language: String,
    /// The indexer's name and the version it gives.
    pub indexer: String,
    pub version: String,
    /// How it was run: `isolated`.
    pub mode: String,
    /// What else decides what the indexer says, hashed by the caller: the fingerprint of
    /// the language's `deps.toml`, the version of what is computed from the index, and
    /// the files of the tree the indexer was not shown by request.
    pub config: [u8; 32],
}

/// The dependency file's schema version. A file with any other version is deleted and
/// created again. It moves with any change to the tables of `sqlite_deps.rs` or to what
/// their bytes hold.
pub const DEPS_SCHEMA_VERSION: u32 = 3;
