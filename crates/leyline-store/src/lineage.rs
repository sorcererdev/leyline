//! Lineages: one definition followed through history, and the storage trait for them.

use crate::{Oid, StoreError};

/// A lineage's identity: derived from the commit that created it, and the definition's
/// path and name there.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct LineageId(pub [u8; 16]);

impl LineageId {
    /// BLAKE3 over `lineage`, 0x00, the commit's raw id, 0x00, the path, 0x00, the name;
    /// the first 16 bytes.
    pub fn derive(creating_commit: &Oid, path: &str, name: &str) -> LineageId {
        let mut h = blake3::Hasher::new();
        h.update(b"lineage");
        h.update(&[0]);
        h.update(&creating_commit.0);
        h.update(&[0]);
        h.update(path.as_bytes());
        h.update(&[0]);
        h.update(name.as_bytes());
        let mut id = [0u8; 16];
        id.copy_from_slice(&h.finalize().as_bytes()[..16]);
        LineageId(id)
    }

    /// 32 lowercase hex digits.
    pub fn to_hex(&self) -> String {
        Oid(self.0.to_vec()).to_hex()
    }

    /// The first 12 hex digits.
    pub fn short(&self) -> String {
        let mut hex = self.to_hex();
        hex.truncate(12);
        hex
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EventKind {
    Created,
    BodyChanged,
    IdentifiersChanged,
    ReferencesUpdated,
    /// A container whose two versions are equal once the members that were added or
    /// removed are left out (and any statement that held nothing but such a member):
    /// it gained or lost members, and nothing else of its own changed.
    MembersChanged,
    Renamed,
    Moved,
    MovedWithParent,
    Reordered,
    Deleted,
}

impl EventKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            EventKind::Created => "created",
            EventKind::BodyChanged => "body_changed",
            EventKind::IdentifiersChanged => "identifiers_changed",
            EventKind::ReferencesUpdated => "references_updated",
            EventKind::MembersChanged => "members_changed",
            EventKind::Renamed => "renamed",
            EventKind::Moved => "moved",
            EventKind::MovedWithParent => "moved_with_parent",
            EventKind::Reordered => "reordered",
            EventKind::Deleted => "deleted",
        }
    }

    pub fn parse(s: &str) -> Option<EventKind> {
        Some(match s {
            "created" => EventKind::Created,
            "body_changed" => EventKind::BodyChanged,
            "identifiers_changed" => EventKind::IdentifiersChanged,
            "references_updated" => EventKind::ReferencesUpdated,
            "members_changed" => EventKind::MembersChanged,
            "renamed" => EventKind::Renamed,
            "moved" => EventKind::Moved,
            "moved_with_parent" => EventKind::MovedWithParent,
            "reordered" => EventKind::Reordered,
            "deleted" => EventKind::Deleted,
            _ => return None,
        })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Event {
    pub lineage: LineageId,
    pub commit: Oid,
    /// Position among this lineage's events in this commit, from 0.
    pub seq: u32,
    pub kind: EventKind,
    /// The definition's path and name after the event (before it, for Deleted).
    pub path: String,
    pub name: String,
    /// The path and name before, for Renamed, Moved and MovedWithParent.
    pub from: Option<(String, String)>,
    /// Old and new identifier pairs, for IdentifiersChanged.
    pub renaming: Vec<(String, String)>,
    /// For Created: the lineage it was copied from.
    pub copied_from: Option<LineageId>,
    /// Set when the link that produced this event was a guess: pass 3's score for the
    /// pair, whichever pass linked it.
    pub guess: Option<f64>,
}

/// The lineages of a file's definitions, index for index with its `FileDefs::defs`.
#[derive(Clone, PartialEq, Debug)]
pub struct FileState {
    pub path: String,
    pub blob: Oid,
    pub lineages: Vec<LineageId>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct CommitRecord {
    pub commit: Oid,
    /// The parents present in the repository when the commit was processed.
    pub parents: Vec<Oid>,
    /// Some parent was absent then (the boundary of a shallow clone): the commit's
    /// lineages were computed without it, and are stale once it is present.
    pub missing_parents: bool,
    pub author_time: i64,
    /// One per language file whose blob differs from the first parent's at that path (all of them, for a root).
    pub states: Vec<FileState>,
    pub events: Vec<Event>,
}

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
