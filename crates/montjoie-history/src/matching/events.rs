//! The events of a definition that continues, in order: `moved` or
//! `moved_with_parent`, `renamed`, one content event (`body_changed`,
//! `identifiers_changed`, `references_updated` or `members_changed`), `reordered`.

use montjoie_lang::Renames;
use montjoie_store::EventKind;

use super::renames::for_definition;
use super::state::{At, State};
use super::{EventDraft, MatchError};

impl State<'_, '_> {
    pub fn events(
        &mut self,
        o: At,
        n: At,
        renames: &Renames,
    ) -> Result<Vec<EventDraft>, MatchError> {
        let mut events = Vec::new();
        let mut push = |kind| {
            events.push(EventDraft {
                kind,
                renaming: Vec::new(),
            })
        };
        if let Some(kind) = self.moved(o, n) {
            push(kind);
        }
        let renamed = !self.old.is_module(o) && self.old.info(o).bare != self.new.info(n).bare;
        if renamed {
            push(EventKind::Renamed);
        }
        if let Some(content) = self.content(o, n, renames)? {
            events.push(content);
        }
        if self.reordered(o, n) {
            events.push(EventDraft {
                kind: EventKind::Reordered,
                renaming: Vec::new(),
            });
        }
        Ok(events)
    }

    /// `moved` when its path, or its container's name, changed; `moved_with_parent`
    /// when, besides, its old container continues as its new one.
    fn moved(&self, o: At, n: At) -> Option<EventKind> {
        let old_container = self
            .old
            .info(o)
            .parent
            .map(|p| &self.old.files[o.0].defs[p].name);
        let new_container = self
            .new
            .info(n)
            .parent
            .map(|p| &self.new.files[n.0].defs[p].name);
        let changed = self.old.path(o) != self.new.path(n) || old_container != new_container;
        if !changed {
            return None;
        }
        let carried = match (self.old.info(o).parent, self.new.info(n).parent) {
            (Some(op), Some(np)) => self
                .old_link((o.0, op))
                .is_some_and(|l| l.other == (n.0, np)),
            _ => false,
        };
        Some(if carried {
            EventKind::MovedWithParent
        } else {
            EventKind::Moved
        })
    }

    /// The content event, by the first rule that holds:
    /// 1. the shapes are equal: none;
    /// 2. they differ only by the definition's own rename (a recursive call): none;
    ///
    /// then, for a definition with members on either side, `members` when it answers;
    ///
    /// 3. the old shape under this commit's renames is the new one: `references_updated`;
    /// 4. the skeletons are equal and each identifier that differs, position by
    ///    position, is renamed by this commit: `references_updated`;
    /// 5. the skeletons are equal: `identifiers_changed`, with the pairs no rename
    ///    explains;
    /// 6. otherwise `body_changed`.
    fn content(
        &mut self,
        o: At,
        n: At,
        renames: &Renames,
    ) -> Result<Option<EventDraft>, MatchError> {
        let draft = |kind| {
            Some(EventDraft {
                kind,
                renaming: Vec::new(),
            })
        };
        // Rule 1.
        let new_shape = self.new.def(n).shape;
        if self.old.def(o).shape == new_shape {
            return Ok(None);
        }
        // Rule 2.
        let ids = self.old.identifiers(o)?.to_vec();
        let sep = self.old.separator(o.0);
        let own = self.with_pair(&Renames::default(), o, n);
        let own = for_definition(&own, &ids, sep);
        if !own.is_empty() && self.old.shape_under(o, &own)? == Some(new_shape) {
            return Ok(None);
        }
        let all = for_definition(&self.with_pair(renames, o, n), &ids, sep);
        // Members gained or lost.
        if (self.old.has_members(o) || self.new.has_members(n))
            && let Some(kind) = self.members(o, n, &all)?
        {
            return Ok(draft(kind));
        }
        // Rule 3.
        if !all.is_empty() && self.old.shape_under(o, &all)? == Some(new_shape) {
            return Ok(draft(EventKind::ReferencesUpdated));
        }
        if self.old.def(o).skeleton != self.new.def(n).skeleton {
            // Rule 6.
            return Ok(draft(EventKind::BodyChanged));
        }
        let new_ids = self.new.identifiers(n)?.to_vec();
        let pair = self.pair_renames(o, n);
        let renamed = |a: &String, b: &String| {
            renames.names.get(a) == Some(b) || pair.iter().any(|(x, y)| x == a && y == b)
        };
        let differing: Vec<(&String, &String)> =
            ids.iter().zip(&new_ids).filter(|(a, b)| a != b).collect();
        // Rule 4.
        if !differing.is_empty()
            && ids.len() == new_ids.len()
            && differing.iter().all(|(a, b)| renamed(a, b))
        {
            return Ok(draft(EventKind::ReferencesUpdated));
        }
        // Rule 5.
        let renaming = differing
            .into_iter()
            .filter(|(a, b)| !renamed(a, b))
            .map(|(a, b)| (a.clone(), b.clone()))
            .collect();
        Ok(Some(EventDraft {
            kind: EventKind::IdentifiersChanged,
            renaming,
        }))
    }

    /// For a definition with members on either side whose shapes differ: when its
    /// shells (its `shape` text with each run of consecutive holes written as one) are
    /// equal, it only gained or lost members beside others, `members_changed`; when
    /// the old shell under `renames` is the new one, `references_updated`. None
    /// otherwise: rules 3 to 6 decide. A member added where none stood changes the
    /// shell.
    fn members(
        &mut self,
        o: At,
        n: At,
        renames: &Renames,
    ) -> Result<Option<EventKind>, MatchError> {
        let Some(new_shell) = self.new.shell_under(n, &Renames::default())? else {
            return Ok(None);
        };
        if self.old.shell_under(o, &Renames::default())? == Some(new_shell) {
            return Ok(Some(EventKind::MembersChanged));
        }
        if !renames.is_empty() && self.old.shell_under(o, renames)? == Some(new_shell) {
            return Ok(Some(EventKind::ReferencesUpdated));
        }
        Ok(None)
    }

    /// The definitions directly inside it that continue from definitions directly
    /// inside its old self appear in a different relative order.
    fn reordered(&self, o: At, n: At) -> bool {
        let mut last = None;
        for &c in &self.new.info(n).children {
            let Some(link) = self.new_link((n.0, c)) else {
                continue;
            };
            let (of, oi) = link.other;
            if of != o.0 || self.old.info(link.other).parent != Some(o.1) {
                continue;
            }
            if last.is_some_and(|l| l > oi) {
                return true;
            }
            last = Some(oi);
        }
        false
    }
}
