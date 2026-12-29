//! What `changed` answers: each definition added, removed, changed, reordered or moved
//! between two revisions, under a path, and how; with what it was found from, which
//! `city` draws.

use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::folder::Folder;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::semantic_diff::SemanticDiff;
use sorcerer_leyline_store::domain::lineage::EventKind;

use crate::domain::answer::{Answer, Item, Remainder};
use crate::domain::history_answer::{About, history_answer, notes};

/// The notes of `changed`.
pub(crate) const CHANGED_NOTES: [&str; 4] = [
    "added, removed, body_changed and identifiers_changed are changes to the definition's \
     code; references_updated differs only by names renamed between the two revisions; moved \
     changed nothing but its address; reordered has its members in another order",
    "a module is listed when code at its top level, outside every definition, changed",
    "a class or a module that only gained or lost members is not listed: its members are",
    "formatting, comments and docstrings alone are not changes",
];

/// What `changed` found between two revisions, and what it was found from.
pub(crate) struct Changed {
    pub(crate) from: CommitId,
    pub(crate) to: CommitId,
    /// The two revisions as typed, `from`'s first.
    pub(crate) typed: [String; 2],
    /// The path from the root the items are under; none for every file.
    pub(crate) under: Option<String>,
    /// The semantic diff from `from` to `to`.
    pub(crate) diff: SemanticDiff,
    /// The definitions at `from`.
    pub(crate) defs_a: Vec<DefAt>,
    /// The definitions at `to`.
    pub(crate) defs_b: Vec<DefAt>,
    /// The language files read at either revision, under the path: each path once.
    pub(crate) files: u32,
    /// The files not read at either revision, under the path: each path once.
    pub(crate) unread: u32,
    /// The definitions changed whose file, at either revision, is under the path, by
    /// address; two of one address in the order of the diff's lists.
    pub(crate) items: Vec<ChangedItem>,
}

/// A definition the diff lists, and how it changed.
pub(crate) struct ChangedItem {
    /// At the second revision; at the first for a removal.
    pub(crate) address: String,
    /// At the first revision, when it differs.
    pub(crate) from: Option<String>,
    /// The definition's kind: `function`, `class`, `module`.
    pub(crate) kind: String,
    pub(crate) change: Change,
    pub(crate) guess: Option<f64>,
}

/// How a definition changed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Change {
    Added,
    Removed,
    /// Its code changed, as the event of that kind says: its body, or its identifiers.
    Edited(EventKind),
    /// Its members are in another order.
    Reordered,
    /// Only its address changed.
    Moved,
    /// It differs only by names renamed between the two revisions.
    ReferencesUpdated,
}

impl Change {
    /// The change as the answer names it: `added`, `body_changed`, `references_updated`.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Change::Added => "added",
            Change::Removed => "removed",
            Change::Edited(kind) => kind.as_str(),
            Change::Reordered => "reordered",
            Change::Moved => "moved",
            Change::ReferencesUpdated => "references_updated",
        }
    }
}

impl Changed {
    /// The answer `changed` writes, `items` being what it says of each item, with
    /// `folder`, the working folder attached, if any. Its target is the path from the
    /// root, when there is one, and the two revisions as typed.
    pub(crate) fn answer<T>(&self, folder: Option<&Folder>, items: T) -> Answer<T, Item> {
        let [a, b] = &self.typed;
        let target = match &self.under {
            Some(under) => format!("{under} {a}..{b}"),
            None => format!("{a}..{b}"),
        };
        let about = About {
            question: "changed",
            target,
            at: &self.to,
            within: self.under.clone(),
            files_not_read: self.unread,
            shallow: false,
            notes: notes(&CHANGED_NOTES),
            folder,
        };
        history_answer::<_, Item>(about, items, Remainder::whole(Vec::new()))
    }
}
