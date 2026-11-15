//! The events of a definition that continues, in order: `moved` or
//! `moved_with_parent`, `renamed`, one content event, `reordered`.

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

    /// None when the shapes are equal, or differ only by the definition's own rename
    /// (a recursive call). Otherwise `references_updated` when this commit's renames
    /// explain the change; `identifiers_changed`, with the pairs no rename explains,
    /// when the skeletons are equal; `body_changed` otherwise.
    fn content(
        &mut self,
        o: At,
        n: At,
        renames: &Renames,
    ) -> Result<Option<EventDraft>, MatchError> {
        let new_shape = self.new.def(n).shape;
        if self.old.def(o).shape == new_shape {
            return Ok(None);
        }
        let ids = self.old.identifiers(o)?.to_vec();
        let sep = self.old.separator(o.0);
        let own = self.with_pair(&Renames::default(), o, n);
        let own = for_definition(&own, &ids, sep);
        if !own.is_empty() && self.old.shape_under(o, &own)? == Some(new_shape) {
            return Ok(None);
        }
        let all = for_definition(&self.with_pair(renames, o, n), &ids, sep);
        if !all.is_empty() && self.old.shape_under(o, &all)? == Some(new_shape) {
            return Ok(Some(EventDraft {
                kind: EventKind::ReferencesUpdated,
                renaming: Vec::new(),
            }));
        }
        if self.old.def(o).skeleton == self.new.def(n).skeleton {
            let new_ids = self.new.identifiers(n)?.to_vec();
            let explained = |a: &String, b: &String| {
                renames.names.get(a) == Some(b)
                    || self.pair_renames(o, n).contains(&(a.clone(), b.clone()))
            };
            let renaming = ids
                .iter()
                .zip(&new_ids)
                .filter(|(a, b)| a != b && !explained(a, b))
                .map(|(a, b)| (a.clone(), b.clone()))
                .collect();
            return Ok(Some(EventDraft {
                kind: EventKind::IdentifiersChanged,
                renaming,
            }));
        }
        Ok(Some(EventDraft {
            kind: EventKind::BodyChanged,
            renaming: Vec::new(),
        }))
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
