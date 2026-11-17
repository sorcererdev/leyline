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
    /// The fingerprint of the language's `deps.toml`.
    pub config: [u8; 32],
}

/// The cache of what indexers said, by position, as encoded bytes.
pub trait DepsStore {
    /// The bytes stored under `key`, if any.
    fn positions(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError>;
    /// The first entry for a key is kept.
    fn put_positions(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError>;
    /// The file's name without its directory, as errors name it: never an absolute
    /// path, which must not reach an output that can be compared between machines.
    fn file_name(&self) -> String;
}

/// The dependency file's schema version. A file with any other version is deleted and
/// created again. It moves with any change to the table of `sqlite_deps.rs` or to what
/// its bytes hold.
pub const DEPS_SCHEMA_VERSION: u32 = 1;
