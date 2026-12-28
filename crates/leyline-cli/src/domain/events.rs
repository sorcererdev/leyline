//! What an answer reads of a lineage's event: the addresses after and before it, and
//! whether `lineage` lists it.

use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_store::domain::lineage::{Event, EventKind};

/// The definition's address after the event (before it, for a deletion).
pub(crate) fn event_address(e: &Event) -> String {
    address(&e.path, &e.name)
}

/// Its address before the event, for an event that changed it.
pub(crate) fn from_address(e: &Event) -> Option<String> {
    e.from.as_ref().map(|(path, name)| address(path, name))
}

/// Which events `lineage` lists in text.
#[derive(Clone, Copy)]
pub(crate) enum Listed {
    /// Every event (`--all`).
    Every,
    /// All but the quiet ones: `references_updated`, `members_changed` and
    /// `moved_with_parent`, unless the event rests on a guess.
    LeaveOutQuiet,
}

impl Listed {
    /// Whether `e` is listed. An event that rests on a guess is never left out.
    pub(crate) fn lists(self, e: &Event) -> bool {
        let quiet = matches!(
            e.kind,
            EventKind::ReferencesUpdated | EventKind::MembersChanged | EventKind::MovedWithParent
        );
        !(quiet && matches!(self, Listed::LeaveOutQuiet) && e.guess.is_none())
    }
}
