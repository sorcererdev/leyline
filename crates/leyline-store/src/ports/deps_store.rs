//! The dependency cache: what an indexer said about a tree, by position, behind the
//! `DepsStore` trait (design 8.6).

use crate::domain::deps::DepsKey;
use crate::domain::oid::Oid;
use crate::error::StoreError;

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
