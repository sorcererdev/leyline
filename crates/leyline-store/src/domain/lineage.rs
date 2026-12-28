//! Lineages: one definition followed through history (the data).

use crate::domain::oid::Oid;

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
    /// One per language file whose blob differs from the first parent's at that path (all of
    /// them, for a root).
    pub states: Vec<FileState>,
    pub events: Vec<Event>,
}
