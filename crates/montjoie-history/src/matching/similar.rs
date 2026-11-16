//! Step 6, the only pass that guesses: similarity of shingles for definitions, the
//! overlap of direct members for containers with members (never their own text: a
//! container's own text is its shell, which unrelated containers share).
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
//!
//! Nor is every scored pair kept: a thousand near-identical functions renamed and
//! edited are a million pairs at or above the threshold. Each definition, old or new,
//! keeps its best [`SIMILAR_CANDIDATES`] (by score, then candidate order), and a pair
//! is kept when either of its ends keeps it. The kept pairs are linked in descending
//! score, as every pair would be, and the links are the same up to the first pair, in
//! that order, that every pair would link and neither end keeps. For such a pair to
//! exist, both its ends must have had all their kept candidates, each at least as
//! good, taken by other definitions first: more than [`SIMILAR_CANDIDATES`]
//! definitions on each side that resemble one another at or above the threshold. From
//! there on the bound can change the answer: that pair is not linked, and its two
//! definitions stay free, to take a later pair that the other end keeps (another
//! guess, with its score) or to be left created and deleted. What is kept depends on
//! the scores and the candidate order alone.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use montjoie_lang::{Hash, Renames, similarity};

use super::MatchError;
use super::classes::Node;
use super::renames::for_definition;
use super::state::{At, OrderKey, State};
use crate::params::{
    MIN_SIZE, MODULE_OVERLAP, SIMILAR_CANDIDATES, SIMILARITY_THRESHOLD, SKELETON_FLOOR,
};

/// A shingle and which occurrence of it in its list.
type Token = (u64, u32);

/// The definitions of each side, not tiny, of one kind and one skeleton: every pair of
/// them scores at least the floor.
struct Group {
    gone: Vec<At>,
    came: Vec<At>,
}

/// A scored pair, with what sorts it: score descending, then the candidate order.
#[derive(Clone, Copy)]
struct Scored {
    score: f64,
    key: OrderKey,
    o: At,
    n: At,
}

impl Scored {
    /// The order pairs are linked in: the better first.
    fn order(&self, other: &Scored) -> Ordering {
        other
            .score
            .total_cmp(&self.score)
            .then_with(|| self.key.cmp(&other.key))
    }
}

/// The scored pairs worth keeping: for each definition of either side, its best
/// [`SIMILAR_CANDIDATES`].
#[derive(Default)]
struct Best {
    of_old: BTreeMap<At, Vec<Scored>>,
    of_new: BTreeMap<At, Vec<Scored>>,
}

impl Best {
    fn push(&mut self, s: Scored) {
        for list in [
            self.of_old.entry(s.o).or_default(),
            self.of_new.entry(s.n).or_default(),
        ] {
            list.push(s);
            // Pruned at half as many again as the bound, so that a list costs a sort
            // only now and then.
            if list.len() >= SIMILAR_CANDIDATES + SIMILAR_CANDIDATES / 2 {
                prune(list);
            }
        }
    }

    /// The kept pairs, each once, in the order they are linked in.
    fn finish(self) -> Vec<Scored> {
        let mut kept: Vec<Scored> = Vec::new();
        for mut list in self.of_old.into_values().chain(self.of_new.into_values()) {
            prune(&mut list);
            kept.extend(list);
        }
        kept.sort_by(Scored::order);
        // A pair both of whose ends keep it is there twice, side by side.
        kept.dedup_by(|a, b| (a.o, a.n) == (b.o, b.n));
        kept
    }
}

/// Cuts a definition's candidates down to its best [`SIMILAR_CANDIDATES`].
fn prune(list: &mut Vec<Scored>) {
    list.sort_by(Scored::order);
    list.truncate(SIMILAR_CANDIDATES);
}

impl State<'_, '_> {
    /// Scores every pair that can reach its threshold and links them in descending
    /// score, each when both ends are still free, as a guess carrying its score.
    pub fn similar(&mut self) -> Result<(), MatchError> {
        let mut best = Best::default();
        let groups = self.score_definitions(&mut best)?;
        self.score_containers(&mut best)?;
        let scored = best.finish();
        super::count(|w| w.kept += scored.len() as u64);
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
    /// are still free: every pair of a group, and the `listed` pairs, without listing the
    /// groups' pairs (see [`super::classes`]).
    fn link_at_floor(&mut self, groups: &[Group], listed: &[Scored]) {
        if groups.is_empty() && listed.is_empty() {
            return;
        }
        let mut sources: Vec<(Node, Vec<usize>)> = Vec::new();
        let mut targets: Vec<(Node, Vec<usize>)> = Vec::new();
        let mut source_of: BTreeMap<At, usize> = BTreeMap::new();
        let mut target_of: BTreeMap<At, usize> = BTreeMap::new();
        let mut source = |st: &Self, sources: &mut Vec<(Node, Vec<usize>)>, o: At| {
            *source_of.entry(o).or_insert_with(|| {
                sources.push((st.old_node(o, st.old.has_members(o)), Vec::new()));
                sources.len() - 1
            })
        };
        let mut target = |st: &Self, targets: &mut Vec<(Node, Vec<usize>)>, n: At| {
            *target_of.entry(n).or_insert_with(|| {
                targets.push((st.new_node(n, st.new.has_members(n)), Vec::new()));
                targets.len() - 1
            })
        };
        for (g, group) in groups.iter().enumerate() {
            for &o in &group.gone {
                let i = source(self, &mut sources, o);
                sources[i].1.push(g);
            }
            for &n in &group.came {
                let j = target(self, &mut targets, n);
                targets[j].1.push(g);
            }
        }
        let mut extras = Vec::new();
        for s in listed {
            if self.same_kind(s.o, s.n) {
                let i = source(self, &mut sources, s.o);
                let j = target(self, &mut targets, s.n);
                extras.push((i, j));
            }
        }
        self.link_classes(&sources, &targets, &extras, false, Some(SKELETON_FLOOR));
    }

    /// Scores the definitions without members into `best`; returns the groups of equal
    /// skeletons, whose pairs at the floor are not listed.
    fn score_definitions(&mut self, best: &mut Best) -> Result<Vec<Group>, MatchError> {
        let gone: Vec<At> = self
            .gone()
            .into_iter()
            .filter(|&o| !self.old.has_members(o) && !self.old.tiny(o, false))
            .collect();
        let came: Vec<At> = self
            .came()
            .into_iter()
            .filter(|&n| !self.new.has_members(n) && !self.new.tiny(n, false))
            .collect();
        if gone.is_empty() || came.is_empty() {
            return Ok(Vec::new());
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
        let mut by_skeleton: BTreeMap<(bool, &str, Hash), Group> = BTreeMap::new();
        for &o in &gone {
            let d = self.old.def(o);
            let group = by_skeleton.entry((self.old.is_module(o), d.kind.as_str(), d.skeleton));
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
            let key = (self.new.is_module(n), d.kind.as_str(), d.skeleton);
            if let Some(group) = by_skeleton.get_mut(&key) {
                group.came.push(n);
            }
        }
        let groups: Vec<Group> = by_skeleton
            .into_values()
            .filter(|g| !g.came.is_empty())
            .collect();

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
                if !self.same_kind(o, n) {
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
                    best.push(Scored {
                        score,
                        key: self.order_key(o, n),
                        o,
                        n,
                    });
                }
            }
        }
        Ok(groups)
    }

    /// Containers with members, by their direct members, not their own text: the
    /// members shared divided by the members either has (a shared member counted once,
    /// and so is a member of the same relative name on both sides), at or above
    /// [`MODULE_OVERLAP`], and only when the shared members' sizes sum to at least
    /// [`MIN_SIZE`]. A member with no members of its own is shared with one on the other
    /// side of equal `tree`, or of the same relative name and a `shape` equal under the
    /// renames known so far. A member that is itself a container with members is shared
    /// only with one equal all the way down (under those renames, or plainly), never on
    /// its own text. Each member pairs once. A container that is tiny with everything
    /// inside it is not scored.
    fn score_containers(&mut self, best: &mut Best) -> Result<(), MatchError> {
        let base = self.book.current();
        let gone: Vec<At> = self
            .gone()
            .into_iter()
            .filter(|&o| self.old.has_members(o) && !self.old.tiny(o, true))
            .collect();
        let came: Vec<At> = self
            .came()
            .into_iter()
            .filter(|&n| self.new.has_members(n) && !self.new.tiny(n, true))
            .collect();
        if gone.is_empty() || came.is_empty() {
            return Ok(());
        }
        let mut theirs: BTreeMap<At, Vec<Member>> = BTreeMap::new();
        let mut by_tree: BTreeMap<Hash, Vec<At>> = BTreeMap::new();
        let mut by_name: BTreeMap<(String, Hash), Vec<At>> = BTreeMap::new();
        let mut by_deep: BTreeMap<Hash, Vec<At>> = BTreeMap::new();
        for &n in &came {
            let mut members = Vec::new();
            for d in self.new.info(n).children.clone() {
                let at = (n.0, d);
                let def = self.new.def(at);
                let (own, tree, shape) = (self.new.info(at).own.clone(), def.tree, def.shape);
                by_tree.entry(tree).or_default().push(n);
                let (shape, deep) = if self.new.has_members(at) {
                    let deep: Vec<Hash> = self
                        .new
                        .deep(at, &Renames::default())?
                        .into_iter()
                        .collect();
                    for &h in &deep {
                        by_deep.entry(h).or_default().push(n);
                    }
                    (None, deep)
                } else {
                    by_name.entry((own.clone(), shape)).or_default().push(n);
                    (Some(shape), Vec::new())
                };
                members.push(Member {
                    own,
                    tree,
                    shape,
                    deep,
                    size: self.new.info(at).whole_size,
                });
            }
            theirs.insert(n, members);
        }
        for &o in &gone {
            let sep = self.old.separator(o.0);
            let mut ours = Vec::new();
            for c in self.old.info(o).children.clone() {
                let at = (o.0, c);
                let (shape, deep) = if self.old.has_members(at) {
                    let mut deep: Vec<Hash> = Vec::new();
                    deep.extend(self.old.deep(at, &base)?);
                    deep.extend(self.old.deep(at, &Renames::default())?);
                    deep.sort();
                    deep.dedup();
                    (None, deep)
                } else {
                    let ids = self.old.identifiers(at)?.to_vec();
                    let r = for_definition(&base, &ids, sep);
                    (self.old.shape_under(at, &r)?, Vec::new())
                };
                ours.push(Member {
                    own: self.old.info(at).own.clone(),
                    tree: self.old.def(at).tree,
                    shape,
                    deep,
                    size: self.old.info(at).whole_size,
                });
            }
            let mut partners: Vec<At> = Vec::new();
            for m in &ours {
                partners.extend(by_tree.get(&m.tree).into_iter().flatten());
                if let Some(shape) = m.shape {
                    partners.extend(by_name.get(&(m.own.clone(), shape)).into_iter().flatten());
                }
                for h in &m.deep {
                    partners.extend(by_deep.get(h).into_iter().flatten());
                }
            }
            partners.sort_unstable();
            partners.dedup();
            for n in partners {
                let Some(members) = theirs.get(&n) else {
                    continue;
                };
                super::count(|w| w.scored += 1);
                if !self.same_kind(o, n) || bound(ours.len(), members.len()) < MODULE_OVERLAP {
                    continue;
                }
                let (score, size) = overlap(&ours, members);
                if score >= MODULE_OVERLAP && size >= u64::from(MIN_SIZE) {
                    best.push(Scored {
                        score,
                        key: self.order_key(o, n),
                        o,
                        n,
                    });
                }
            }
        }
        Ok(())
    }
}

/// A direct member as container scoring sees it: its relative name, its `tree`; for one
/// with no members its `shape`, for a container with members its hashes all the way
/// down (on the old side under the renames known so far, and plainly); and its size
/// with everything inside it.
struct Member {
    own: String,
    tree: Hash,
    shape: Option<Hash>,
    deep: Vec<Hash>,
    size: u64,
}

impl Member {
    /// Whether an old member (`self`) is shared with a new one.
    fn shares(&self, new: &Member) -> bool {
        if self.tree == new.tree {
            return true;
        }
        match (self.shape, new.shape) {
            (Some(a), Some(b)) => self.own == new.own && a == b,
            (None, None) => self.deep.iter().any(|h| new.deep.contains(h)),
            _ => false,
        }
    }
}

/// Shared members over the members either side has, and the shared members' sizes
/// summed. Each old member, in order, pairs with the first unpaired new member it shares
/// (the same name first); then each one left with an unpaired new member of the same
/// name, which is counted once but not shared.
fn overlap(ours: &[Member], theirs: &[Member]) -> (f64, u64) {
    let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    let mut by_hash: BTreeMap<Hash, Vec<usize>> = BTreeMap::new();
    for (j, t) in theirs.iter().enumerate() {
        by_name.entry(t.own.as_str()).or_default().push(j);
        by_hash.entry(t.tree).or_default().push(j);
        for &h in &t.deep {
            by_hash.entry(h).or_default().push(j);
        }
    }
    let mut used = vec![false; theirs.len()];
    let mut paired = vec![false; ours.len()];
    let (mut shared, mut size) = (0usize, 0u64);
    for (i, m) in ours.iter().enumerate() {
        let same_name = by_name.get(m.own.as_str()).into_iter().flatten().copied();
        let pick = same_name
            .clone()
            .find(|&j| !used[j] && m.shares(&theirs[j]))
            .or_else(|| {
                std::iter::once(&m.tree)
                    .chain(&m.deep)
                    .filter_map(|h| by_hash.get(h))
                    .flatten()
                    .copied()
                    .filter(|&j| !used[j] && m.shares(&theirs[j]))
                    .min()
            });
        if let Some(j) = pick {
            used[j] = true;
            paired[i] = true;
            shared += 1;
            size = size.saturating_add(m.size);
        }
    }
    let mut named = 0usize;
    for (i, m) in ours.iter().enumerate() {
        if paired[i] {
            continue;
        }
        let same_name = by_name.get(m.own.as_str()).into_iter().flatten().copied();
        if let Some(j) = same_name.clone().find(|&j| !used[j]) {
            used[j] = true;
            named += 1;
        }
    }
    let union = (ours.len() + theirs.len()).saturating_sub(shared + named);
    let score = match union {
        0 => 0.0,
        u => shared as f64 / u as f64,
    };
    (score, size)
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

#[cfg(test)]
mod tests {
    use std::cmp::Reverse;
    use std::collections::BTreeSet;

    use super::{Best, Scored};
    use crate::matching::classes::tests::Rng;
    use crate::matching::state::At;
    use crate::params::SIMILAR_CANDIDATES;

    fn pair(o: usize, n: usize, score: f64) -> Scored {
        let (o, n): (At, At) = ((0, o), (0, n));
        Scored {
            score,
            key: (false, false, Reverse(0), o, n),
            o,
            n,
        }
    }

    /// Linking in descending score, each pair when both ends are free.
    fn linked(mut pairs: Vec<Scored>) -> BTreeSet<(At, At)> {
        pairs.sort_by(Scored::order);
        let (mut old, mut new) = (BTreeSet::new(), BTreeSet::new());
        let mut out = BTreeSet::new();
        for p in pairs {
            if !old.contains(&p.o) && !new.contains(&p.n) {
                old.insert(p.o);
                new.insert(p.n);
                out.insert((p.o, p.n));
            }
        }
        out
    }

    /// The pairs in linking order, with whether each is linked.
    fn run(mut pairs: Vec<Scored>) -> Vec<((At, At), bool)> {
        pairs.sort_by(Scored::order);
        let (mut old, mut new) = (BTreeSet::new(), BTreeSet::new());
        let mut out = Vec::new();
        for p in pairs {
            let links = !old.contains(&p.o) && !new.contains(&p.n);
            if links {
                old.insert(p.o);
                new.insert(p.n);
            }
            out.push(((p.o, p.n), links));
        }
        out
    }

    /// When the bound can change an answer, exactly: the kept pairs link as every pair
    /// does up to the first pair that every pair would link and neither end keeps; and
    /// when there is no such pair, to the end.
    #[test]
    fn the_kept_pairs_link_as_every_pair_does_until_one_neither_end_keeps() {
        let mut rng = Rng(5);
        let side = 2 * SIMILAR_CANDIDATES + 20;
        let (mut same, mut differ) = (0, 0);
        for round in 0..12 {
            // Few distinct scores, so that many pairs tie; in the later rounds every
            // definition also has one partner that beats the rest.
            let levels = 1 + rng.below(4);
            let mut all = Vec::new();
            for o in 0..side {
                for n in 0..side {
                    let mut score = 0.6 + 0.05 * rng.below(levels) as f64;
                    if round >= 6 && (o + round) % side == n {
                        score = 0.95;
                    }
                    all.push(pair(o, n, score));
                }
            }
            let mut best = Best::default();
            for p in &all {
                best.push(*p);
            }
            let kept = best.finish();
            assert!(
                kept.len() <= 2 * SIMILAR_CANDIDATES * side,
                "{}",
                kept.len()
            );
            let kept_pairs: BTreeSet<(At, At)> = kept.iter().map(|p| (p.o, p.n)).collect();
            assert_eq!(kept_pairs.len(), kept.len(), "a pair is kept once");
            // Each definition's best candidates are all kept.
            for at in 0..side {
                let mut mine: Vec<Scored> =
                    all.iter().filter(|p| p.o == (0, at)).copied().collect();
                mine.sort_by(Scored::order);
                for p in &mine[..SIMILAR_CANDIDATES] {
                    assert!(kept_pairs.contains(&(p.o, p.n)), "round {round}");
                }
            }
            let full = run(all);
            // The pairs every pair links, up to the first that is not kept.
            let agreed: BTreeSet<(At, At)> = full
                .iter()
                .filter(|(_, links)| *links)
                .map(|(p, _)| *p)
                .take_while(|p| kept_pairs.contains(p))
                .collect();
            let every: BTreeSet<(At, At)> = (full.iter())
                .filter(|(_, links)| *links)
                .map(|(p, _)| *p)
                .collect();
            let bounded = linked(kept);
            assert!(bounded.is_superset(&agreed), "round {round}");
            if agreed == every {
                assert_eq!(bounded, every, "round {round}");
                same += 1;
            } else {
                differ += 1;
            }
        }
        // Both happen: with a best partner each, nothing changes; among ties, some
        // definition past the bound runs out of kept candidates.
        assert!(same >= 6 && differ >= 1, "same {same}, differ {differ}");
    }
}
