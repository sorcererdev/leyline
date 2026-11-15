//! Step 6, the only pass that guesses: similarity of shingles for definitions, the
//! overlap of member shapes for modules.
//!
//! Every pair that can reach its threshold is scored, and no other: a pair of different
//! kinds never is, nor one with a tiny end. Multiset Jaccard over shingles is set
//! Jaccard over (shingle, occurrence) tokens, so the standard prefix filter is exact:
//! two token sets whose Jaccard is at least `t` share a token among the first
//! `|A| - ceil(t |A|) + 1` of each, in one global order (rarest first).
//!
//! Pairs with equal skeletons score at least the floor whatever their tokens, and a
//! skeleton shared by thousands of definitions (getters, say) would make millions of
//! them. So they are not listed: a pair scoring above the floor is found by the prefix
//! filter like any other, and the pairs at exactly the floor are linked in candidate
//! order straight from indexes of each group of equal skeletons, with the same result
//! as listing and sorting them.

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeMap, BTreeSet};

use montjoie_lang::{Hash, similarity};

use super::MatchError;
use super::state::{At, OrderKey, State};
use crate::params::{MODULE_OVERLAP, SIMILARITY_THRESHOLD, SKELETON_FLOOR};

/// A group's new definitions by name (or any name) and leading path.
type Index = BTreeMap<(Option<String>, String), BTreeSet<At>>;

/// A shingle and which occurrence of it in its list.
type Token = (u64, u32);

/// The definitions of each side, not tiny, of one kind and one skeleton: every pair of
/// them scores at least the floor.
struct Group {
    gone: Vec<At>,
    came: Vec<At>,
}

/// A scored pair, with what sorts it: score descending, then the candidate order.
struct Scored {
    score: f64,
    key: OrderKey,
    o: At,
    n: At,
}

impl State<'_, '_> {
    /// Scores every pair that can reach its threshold and links them in descending
    /// score, each when both ends are still free, as a guess carrying its score.
    pub fn similar(&mut self) -> Result<(), MatchError> {
        let (mut scored, groups) = self.score_definitions()?;
        scored.extend(self.score_modules());
        scored.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.key.cmp(&b.key)));
        let above = scored.partition_point(|s| s.score > SKELETON_FLOOR);
        let at = scored.partition_point(|s| s.score >= SKELETON_FLOOR);
        for s in &scored[..above] {
            if self.free(s.o, s.n) {
                self.link(s.o, s.n, Some(s.score));
            }
        }
        self.link_at_floor(&groups, &scored[above..at]);
        for s in &scored[at..] {
            if self.free(s.o, s.n) {
                self.link(s.o, s.n, Some(s.score));
            }
        }
        Ok(())
    }

    /// Links the pairs scoring exactly the floor, in candidate order, each when both ends
    /// are still free: every pair of a group, and the `listed` pairs.
    ///
    /// The candidate order is (same name, same path, longest common leading path), call
    /// it the class, then the old end, then the new. So it is: for each class in turn,
    /// for each free old definition in order, the first free new one of that class. In a
    /// group, that is the first free member of an index of new definitions by name and
    /// leading path: any free one of a better class would have been taken by this old
    /// definition when that class was processed.
    fn link_at_floor(&mut self, groups: &[Group], listed: &[Scored]) {
        if groups.is_empty() && listed.is_empty() {
            return;
        }
        // Per old definition: its group, and its listed partners.
        let mut group_of: BTreeMap<At, usize> = BTreeMap::new();
        let mut index: Vec<Index> = Vec::new();
        let mut deepest = 0;
        for (g, group) in groups.iter().enumerate() {
            let mut by: Index = BTreeMap::new();
            for &n in &group.came {
                let name = self.new.name_key(n).to_string();
                let parts: Vec<&str> = self.new.path(n).split('/').collect();
                deepest = deepest.max(parts.len());
                for c in 0..=parts.len() {
                    let prefix = parts[..c].join("/");
                    by.entry((Some(name.clone()), prefix.clone()))
                        .or_default()
                        .insert(n);
                    by.entry((None, prefix)).or_default().insert(n);
                }
            }
            index.push(by);
            for &o in &group.gone {
                group_of.insert(o, g);
            }
        }
        let mut partners: BTreeMap<At, Vec<At>> = BTreeMap::new();
        for s in listed {
            partners.entry(s.o).or_default().push(s.n);
        }
        let olds: BTreeSet<At> = group_of.keys().chain(partners.keys()).copied().collect();
        for o in &olds {
            deepest = deepest.max(self.old.path(*o).split('/').count());
        }
        let mut classes = Vec::new();
        for same_name in [true, false] {
            classes.push((same_name, true, None));
            for c in (0..=deepest).rev() {
                classes.push((same_name, false, Some(c)));
            }
        }
        for (same_name, same_path, common) in classes {
            for &o in &olds {
                if self.old_link(o).is_some() {
                    continue;
                }
                let class = (!same_name, !same_path, Reverse(common.unwrap_or(0)));
                let mut best: Option<At> = None;
                if let Some(&g) = group_of.get(&o) {
                    let parts: Vec<&str> = self.old.path(o).split('/').collect();
                    let prefix = match common {
                        None => Some(self.old.path(o).to_string()),
                        Some(c) if c < parts.len() => Some(parts[..c].join("/")),
                        Some(_) => None,
                    };
                    if let Some(prefix) = prefix {
                        let name = same_name.then(|| self.old.name_key(o).to_string());
                        if let Some(set) = index[g].get_mut(&(name, prefix)) {
                            // Entries only ever become taken: drop them as they are met.
                            while let Some(&n) = set.first() {
                                if self.new_link(n).is_none() {
                                    break;
                                }
                                set.pop_first();
                            }
                            best = set.first().copied();
                        }
                    }
                }
                for &n in partners.get(&o).into_iter().flatten() {
                    let key = self.order_key(o, n);
                    let of_class = match common {
                        None => (key.0, key.1) == (class.0, class.1),
                        Some(_) => (key.0, key.1, key.2) == class,
                    };
                    if of_class && self.new_link(n).is_none() && best.is_none_or(|b| n < b) {
                        best = Some(n);
                    }
                }
                if let Some(n) = best {
                    self.link(o, n, Some(SKELETON_FLOOR));
                }
            }
        }
    }

    fn score_definitions(&mut self) -> Result<(Vec<Scored>, Vec<Group>), MatchError> {
        let gone: Vec<At> = self
            .gone()
            .into_iter()
            .filter(|&o| !self.old.is_module(o) && !self.old.tiny(o, false))
            .collect();
        let came: Vec<At> = self
            .came()
            .into_iter()
            .filter(|&n| !self.new.is_module(n) && !self.new.tiny(n, false))
            .collect();
        if gone.is_empty() || came.is_empty() {
            return Ok((Vec::new(), Vec::new()));
        }
        let gone_kinds: BTreeMap<&str, ()> = gone
            .iter()
            .map(|&o| (self.old.def(o).kind.as_str(), ()))
            .collect();
        let came: Vec<At> = came
            .into_iter()
            .filter(|&n| gone_kinds.contains_key(self.new.def(n).kind.as_str()))
            .collect();
        let came_kinds: BTreeMap<&str, ()> = came
            .iter()
            .map(|&n| (self.new.def(n).kind.as_str(), ()))
            .collect();
        let gone: Vec<At> = gone
            .into_iter()
            .filter(|&o| came_kinds.contains_key(self.old.def(o).kind.as_str()))
            .collect();

        let mut old_shingles: Vec<Vec<u64>> = Vec::with_capacity(gone.len());
        for &o in &gone {
            old_shingles.push(self.old.shingles(o)?.to_vec());
        }
        let mut new_shingles: Vec<Vec<u64>> = Vec::with_capacity(came.len());
        for &n in &came {
            new_shingles.push(self.new.shingles(n)?.to_vec());
        }
        let old_tokens: Vec<Vec<Token>> = old_shingles.iter().map(|s| tokens(s)).collect();
        let new_tokens: Vec<Vec<Token>> = new_shingles.iter().map(|s| tokens(s)).collect();

        // The global order: rarest first, then by value.
        let mut frequency: BTreeMap<Token, u32> = BTreeMap::new();
        for t in old_tokens.iter().chain(&new_tokens).flatten() {
            *frequency.entry(*t).or_default() += 1;
        }
        let rank = |t: &Token| (frequency.get(t).copied().unwrap_or(0), *t);
        let prefix = |ts: &[Token]| -> Vec<Token> {
            let mut ts = ts.to_vec();
            ts.sort_by_key(rank);
            ts.truncate(prefix_len(ts.len()));
            ts
        };
        let mut index: BTreeMap<Token, Vec<usize>> = BTreeMap::new();
        for (g, ts) in old_tokens.iter().enumerate() {
            for t in prefix(ts) {
                index.entry(t).or_default().push(g);
            }
        }
        let mut by_skeleton: BTreeMap<(&str, Hash), Group> = BTreeMap::new();
        for &o in &gone {
            let d = self.old.def(o);
            let group = by_skeleton.entry((d.kind.as_str(), d.skeleton));
            group
                .or_insert_with(|| Group {
                    gone: Vec::new(),
                    came: Vec::new(),
                })
                .gone
                .push(o);
        }
        for &n in &came {
            let d = self.new.def(n);
            if let Some(group) = by_skeleton.get_mut(&(d.kind.as_str(), d.skeleton)) {
                group.came.push(n);
            }
        }
        let groups: Vec<Group> = by_skeleton
            .into_values()
            .filter(|g| !g.came.is_empty())
            .collect();

        let mut scored = Vec::new();
        for (c, &n) in came.iter().enumerate() {
            let nd = self.new.def(n);
            let mut partners: Vec<usize> = prefix(&new_tokens[c])
                .iter()
                .filter_map(|t| index.get(t))
                .flatten()
                .copied()
                .collect();
            partners.sort_unstable();
            partners.dedup();
            for g in partners {
                let o = gone[g];
                let od = self.old.def(o);
                if od.kind != nd.kind {
                    continue;
                }
                let floor = od.skeleton == nd.skeleton;
                let (a, b) = (&old_shingles[g], &new_shingles[c]);
                if !floor && bound(a.len(), b.len()) < SIMILARITY_THRESHOLD {
                    continue;
                }
                let score = similarity(a, b);
                // A pair of a group at the floor is linked from the group.
                if floor && score <= SKELETON_FLOOR {
                    continue;
                }
                if score >= SIMILARITY_THRESHOLD {
                    scored.push(Scored {
                        score,
                        key: self.order_key(o, n),
                        o,
                        n,
                    });
                }
            }
        }
        Ok((scored, groups))
    }

    /// Modules: the member `shape` hashes they share (with repeats) divided by the
    /// number the larger has, at or above [`MODULE_OVERLAP`]. A module none of whose
    /// definitions, itself included, reach [`MIN_SIZE`](crate::params::MIN_SIZE)
    /// together is tiny and not scored.
    fn score_modules(&self) -> Vec<Scored> {
        let members = |old: bool, at: At| -> Vec<Hash> {
            let table = if old { &self.old } else { &self.new };
            let mut shapes: Vec<Hash> = table.files[at.0]
                .defs
                .get(1..)
                .unwrap_or_default()
                .iter()
                .map(|d| d.shape)
                .collect();
            shapes.sort_unstable();
            shapes
        };
        let gone: Vec<(At, Vec<Hash>)> = self
            .gone()
            .into_iter()
            .filter(|&o| self.old.is_module(o) && !self.old.tiny(o, true))
            .map(|o| (o, members(true, o)))
            .filter(|(_, m)| !m.is_empty())
            .collect();
        let came: Vec<(At, Vec<Hash>)> = self
            .came()
            .into_iter()
            .filter(|&n| self.new.is_module(n) && !self.new.tiny(n, true))
            .map(|n| (n, members(false, n)))
            .filter(|(_, m)| !m.is_empty())
            .collect();
        let mut scored = Vec::new();
        for (o, a) in &gone {
            for (n, b) in &came {
                if !self.same_kind(*o, *n) || bound(a.len(), b.len()) < MODULE_OVERLAP {
                    continue;
                }
                let score = shared(a, b) as f64 / a.len().max(b.len()) as f64;
                if score >= MODULE_OVERLAP {
                    scored.push(Scored {
                        score,
                        key: self.order_key(*o, *n),
                        o: *o,
                        n: *n,
                    });
                }
            }
        }
        scored
    }
}

/// Each shingle with the number of times it occurred before it in the sorted list.
fn tokens(shingles: &[u64]) -> Vec<Token> {
    let mut out = Vec::with_capacity(shingles.len());
    let mut run = 0u32;
    for (i, &s) in shingles.iter().enumerate() {
        run = if i > 0 && shingles[i - 1] == s {
            run.saturating_add(1)
        } else {
            0
        };
        out.push((s, run));
    }
    out
}

/// How many of a token set's rarest tokens another set at or above the threshold must
/// share one of: `|A| - ceil(t |A|) + 1`, with a margin that only lengthens it.
fn prefix_len(len: usize) -> usize {
    let need = (SIMILARITY_THRESHOLD * len as f64 - 1e-6).ceil().max(1.0) as usize;
    (len + 1).saturating_sub(need).clamp(1, len.max(1))
}

/// The most either score can be for lists of these lengths: the smaller over the larger.
fn bound(a: usize, b: usize) -> f64 {
    match a.max(b) {
        0 => 1.0,
        m => a.min(b) as f64 / m as f64,
    }
}

/// The size of the multiset intersection of two sorted lists.
fn shared<T: Ord>(a: &[T], b: &[T]) -> usize {
    let (mut i, mut j, mut common) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            Ordering::Less => i += 1,
            Ordering::Greater => j += 1,
            Ordering::Equal => {
                common += 1;
                i += 1;
                j += 1;
            }
        }
    }
    common
}
