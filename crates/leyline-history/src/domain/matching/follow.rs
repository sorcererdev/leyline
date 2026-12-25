//! A late pass, before the last: a container nothing matched follows its members.
//!
//! When a file is moved and its only class renamed and edited, the class links by its
//! members in step 6, but the file shares no member with its new self: its one member
//! is not the same all the way down. Yet its members went somewhere. So, deepest first
//! (a class linked here counts for its file), each container with members that nothing
//! continues is scored against each container nothing continues that holds the new
//! ends of its members' links: the members so linked over the members either has (the
//! same union as step 6). At or above [`MODULE_OVERLAP`], with the linked members'
//! sizes summing to at least [`MIN_SIZE`], the pairs are linked in descending score
//! (then candidate order), each new container taking at most one old one. Always a
//! guess: its score is that overlap, capped by the lowest score among the guesses
//! that linked the members it counted (a file is no surer of where it went than its
//! one class is). Same-named members are carried as in step 6; no rename is recorded.

use std::collections::{BTreeMap, BTreeSet};

use super::state::{At, State};
use crate::domain::params::{MIN_SIZE, MODULE_OVERLAP};
use crate::error::MatchError;

impl State<'_, '_> {
    pub fn follow(&mut self) -> Result<(), MatchError> {
        let gone: Vec<At> = self
            .gone()
            .into_iter()
            .filter(|&g| self.old.has_members(g))
            .collect();
        let depths: BTreeSet<u32> = gone.iter().map(|&g| self.old.info(g).depth).collect();
        for depth in depths.into_iter().rev() {
            let mut scored = Vec::new();
            for &g in &gone {
                if self.old.info(g).depth != depth || self.old_link(g).is_some() {
                    continue;
                }
                // Per new container: members linked into it, their sizes, and the
                // lowest score among the guesses that linked them.
                let mut into: BTreeMap<At, (usize, u64, Option<f64>)> = BTreeMap::new();
                for &c in &self.old.info(g).children {
                    let Some(link) = self.old_link((g.0, c)) else {
                        continue;
                    };
                    let Some(p) = self.new.info(link.other).parent else {
                        continue;
                    };
                    let target = (link.other.0, p);
                    if self.new_link(target).is_none() {
                        let e = into.entry(target).or_default();
                        e.0 += 1;
                        e.1 = e.1.saturating_add(self.old.files[g.0].info[c].whole_size);
                        e.2 = match (e.2, link.guess) {
                            (Some(x), Some(y)) => Some(x.min(y)),
                            (x, y) => x.or(y),
                        };
                    }
                }
                let ours = self.old.info(g).children.len();
                for (target, (linked, size, lowest)) in into {
                    super::count(|w| w.scored += 1);
                    if !self.same_kind(g, target) || size < u64::from(MIN_SIZE) {
                        continue;
                    }
                    let theirs = self.new.info(target).children.len();
                    let union = (ours + theirs).saturating_sub(linked).max(1);
                    let score = linked as f64 / union as f64;
                    if score >= MODULE_OVERLAP {
                        let shown = lowest.map_or(score, |l| l.min(score));
                        scored.push((score, self.order_key(g, target), g, target, shown));
                    }
                }
            }
            // The order is by overlap, as it was before the cap: which containers
            // link is the same, only the score they carry is lower.
            scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            for (_, _, g, target, shown) in scored {
                if self.free(g, target) {
                    self.link(g, target, Some(shown));
                }
            }
        }
        Ok(())
    }
}
