//! The dependency cache: what an indexer said about a tree, by position, behind the
//! `DepsStore` trait (design 8.6).

use crate::{Oid, StoreError};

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

/// The cache of what indexers said, by position, as encoded bytes, of the runs that
/// failed, and of the table of names derived from what an indexer said, as bytes the
/// store does not read.
pub trait DepsStore {
    /// The bytes stored under `key`, if any.
    fn positions(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError>;
    /// The first entry for a key is kept. Any failure stored for the key is removed in
    /// the same transaction.
    fn put_positions(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError>;
    /// The failure stored under `key`, if any.
    fn failure(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError>;
    /// The last failure written for a key is kept.
    fn put_failure(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError>;
    /// The table stored under `key`, if any, when it was stored with `derived`: what else
    /// it was derived from, hashed by the caller.
    fn places(&self, key: &DepsKey, derived: &[u8; 32]) -> Result<Option<Vec<u8>>, StoreError>;
    /// A key has one table: the last written is kept, whatever its `derived`.
    fn put_places(
        &mut self,
        key: &DepsKey,
        derived: &[u8; 32],
        bytes: &[u8],
    ) -> Result<(), StoreError>;
    /// Removes every failure of `tree` under `language`, whatever the rest of its key,
    /// and says how many there were.
    fn forget_failures(&mut self, tree: &Oid, language: &str) -> Result<u64, StoreError>;
    /// The file's name without its directory, as errors name it: never an absolute
    /// path, which must not reach an output that can be compared between machines.
    fn file_name(&self) -> String;
}

/// The dependency file's schema version. A file with any other version is deleted and
/// created again. It moves with any change to the tables of `sqlite_deps.rs` or to what
/// their bytes hold.
pub const DEPS_SCHEMA_VERSION: u32 = 3;
