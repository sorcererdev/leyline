//! The storage trait for lineages.

use crate::domain::lineage::{CommitRecord, Event, FileState, LineageId};
use crate::domain::oid::Oid;
use crate::error::StoreError;

pub trait LineageStore {
    /// The parameters lineages were computed under. A store holding lineages computed
    /// under different parameters has them cleared (the blob cache is kept).
    fn begin_lineages(&mut self, params: &[u8; 32]) -> Result<(), StoreError>;
    /// The parameters the stored lineages were computed under, if any are recorded and
    /// the store can say. Reads only; a store that cannot say answers `None`.
    fn recorded_params(&self) -> Result<Option<[u8; 32]>, StoreError> {
        Ok(None)
    }
    fn has_commit(&self, commit: &Oid) -> Result<bool, StoreError>;
    /// Whether the record of `commit` is kept in memory and never written. A store that
    /// cannot keep one answers no.
    fn keeps_unwritten(&self, commit: &Oid) -> bool {
        let _ = commit;
        false
    }
    /// Writes the record in one transaction. Writing a commit that is present is a no-op.
    fn put_commit(&mut self, record: &CommitRecord) -> Result<(), StoreError>;
    fn commit_parents(&self, commit: &Oid) -> Result<Option<(Vec<Oid>, i64)>, StoreError>;
    /// The commit's position in processing order, from 1: every commit comes after the
    /// commits written before it, so after each of its parents.
    fn commit_ord(&self, commit: &Oid) -> Result<Option<u64>, StoreError>;
    /// The state recorded at exactly this commit for this path.
    fn file_state(&self, commit: &Oid, path: &str) -> Result<Option<FileState>, StoreError>;
    /// The commits that recorded a state for this path with this blob, in the order written.
    fn states_of(&self, path: &str, blob: &Oid) -> Result<Vec<Oid>, StoreError>;
    /// A lineage's events, in commit processing order then `seq`.
    fn events(&self, lineage: LineageId) -> Result<Vec<Event>, StoreError>;
    /// The stored commits that were processed while a parent was missing, in the order
    /// written.
    fn commits_missing_parents(&self) -> Result<Vec<Oid>, StoreError>;
    /// Removes every stored commit with its states and events. The parameters and the
    /// blob cache are kept.
    fn clear_lineages(&mut self) -> Result<(), StoreError>;
}
