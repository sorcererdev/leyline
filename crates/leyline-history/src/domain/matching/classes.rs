//! Linking pairs in candidate order without listing them.
//!
//! A bucket of definitions that are all alike (equal `tree`, equal `shape`, equal
//! skeleton) pairs every old one with every new one: 20,000 constants renamed in one file
//! would be 400 million pairs. The candidate order is (depth, when it counts; same name;
//! same path; longest common leading path), call it the level and the class, then the
//! old end, then the new. So linking greedily in that order is: for each level and class
//! in turn, for each free old definition in order, the first free new one of that class
//! in one of its buckets. That one is the first free member of an index of new
//! definitions by bucket, depth, name and leading path: any free one of a better class
//! would have been taken by this old definition when that class was processed, and free
//! ones only ever become taken. A test compares this with sorting every pair.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use super::state::At;

/// What the candidate order and the tiny rule look at in a definition.
#[derive(Clone, Debug)]
pub(super) struct Node {
    pub at: At,
    pub depth: u32,
    /// The name candidates compare: the own name without ordinal; a module's path.
    pub bare: String,
    /// The name the tiny rule compares: the full name within the file; a module's path.
    pub full: String,
    pub path: String,
    pub tiny: bool,
}

/// What linking asks of, and does to, the matching.
pub(super) trait Linker {
    fn old_free(&self, at: At) -> bool;
    fn new_free(&self, at: At) -> bool;
    fn link(&mut self, o: At, n: At);
}

/// The class of a pair in the candidate order: smaller is preferred.
pub(super) type Class = (bool, bool, Reverse<usize>);

pub(super) fn class(o: &Node, n: &Node) -> Class {
    (
        o.bare != n.bare,
        o.path != n.path,
        Reverse(common(&o.path, &n.path)),
    )
}

/// The leading path components two paths share.
pub(super) fn common(a: &str, b: &str) -> usize {
    a.split('/')
        .zip(b.split('/'))
        .take_while(|(x, y)| x == y)
        .count()
}

/// The tiny rule: a tiny definition pairs only with one of the same full name or path.
pub(super) fn allowed(o: &Node, n: &Node) -> bool {
    !(o.tiny || n.tiny) || o.full == n.full || o.path == n.path
}

// The indexes of new definitions, by what a query names.
/// Every one, by name, at its full path.
const ALL_NAME: u8 = 0;
/// Every one, at its full path.
const ALL_ANY: u8 = 1;
/// Those not tiny, by name, at each leading path.
const BIG_NAME: u8 = 2;
/// Those not tiny, at each leading path.
const BIG_ANY: u8 = 3;
/// Every one, by full name, at each leading path.
const FULL_ALL: u8 = 4;
/// The tiny ones, by full name, at each leading path.
const FULL_TINY: u8 = 5;
const ANY: u32 = u32::MAX;

type IndexKey = (u32, u32, u8, u32, u32);

#[derive(Default)]
struct Interner(BTreeMap<String, u32>);

impl Interner {
    fn id(&mut self, s: &str) -> u32 {
        if let Some(&id) = self.0.get(s) {
            return id;
        }
        let id = u32::try_from(self.0.len()).unwrap_or(ANY - 1);
        self.0.insert(s.to_string(), id);
        id
    }

    fn get(&self, s: &str) -> Option<u32> {
        self.0.get(s).copied()
    }
}

/// The leading paths of a path: none, the first component, ..., the whole path.
pub(crate) fn prefixes(path: &str) -> Vec<String> {
    let parts: Vec<&str> = path.split('/').collect();
    (0..=parts.len()).map(|c| parts[..c].join("/")).collect()
}

/// Links, as `linker.link`, exactly the pairs that sorting every allowed pair (an old
/// definition of `sources` and a new one of `targets` sharing a bucket, or a pair of
/// `extras`) by (depth sum when `by_depth`, class, old, new) and linking each whose ends
/// are both free would link. `work` counts the index entries looked at.
pub(super) fn link_by_class<B: Ord + Clone>(
    sources: &[(Node, Vec<B>)],
    targets: &[(Node, Vec<B>)],
    extras: &[(usize, usize)],
    by_depth: bool,
    linker: &mut dyn Linker,
    work: &mut u64,
) {
    if sources.is_empty() || targets.is_empty() {
        return;
    }
    let mut ix = TargetIndex::build(targets, by_depth);
    // Gathering the sources also raises `ix.deepest`, so `class_order` comes after it.
    let list = ix.sources(sources, extras);
    let levels = levels(&list, &ix.depths);
    let classes = class_order(ix.deepest);
    for level in levels {
        let here: Vec<&Source> = list
            .iter()
            .filter(|s| {
                level
                    .checked_sub(s.depth)
                    .is_some_and(|dt| ix.depths.contains(&dt))
            })
            .collect();
        for &visit in &classes {
            for s in &here {
                let o = &sources[s.i].0;
                if !linker.old_free(o.at) {
                    continue;
                }
                let dt = level - s.depth;
                if let Some(n) = ix.best(s, o, dt, visit, linker, work) {
                    linker.link(o.at, n);
                }
            }
        }
    }
}

/// The new definitions indexed by bucket, depth, name and leading path, with what a
/// query against the index needs.
struct TargetIndex<'a, B> {
    targets: &'a [(Node, Vec<B>)],
    by_depth: bool,
    buckets: BTreeMap<B, u32>,
    names: Interner,
    paths: Interner,
    index: BTreeMap<IndexKey, BTreeSet<At>>,
    /// The depths of the targets.
    depths: BTreeSet<u32>,
    /// The most leading paths a path of either side has.
    deepest: usize,
    /// Each target's place in `targets`, by its address.
    node_of: BTreeMap<At, usize>,
}

/// A source in order, with what its queries need.
struct Source {
    i: usize,
    depth: u32,
    buckets: Vec<u32>,
    bare: Option<u32>,
    full: Option<u32>,
    prefixes: Vec<Option<u32>>,
    extras: Vec<usize>,
}

/// An index set a query looks in: the variant, the name and the leading path.
type Query = (u8, Option<u32>, Option<u32>);

/// A class as linking visits it: the same name or not, and the length of the common
/// leading path (none: the whole path).
type Visit = (bool, Option<usize>);

/// The depth sums at which a source can meet a target.
fn levels(list: &[Source], target_depths: &BTreeSet<u32>) -> BTreeSet<u32> {
    let source_depths: BTreeSet<u32> = list.iter().map(|s| s.depth).collect();
    let mut levels: BTreeSet<u32> = BTreeSet::new();
    for &a in &source_depths {
        for &b in target_depths {
            levels.insert(a.saturating_add(b));
        }
    }
    levels
}

/// The classes in the order they are linked in.
fn class_order(deepest: usize) -> Vec<Visit> {
    let mut classes: Vec<Visit> = Vec::new();
    for same_name in [true, false] {
        classes.push((same_name, None));
        for c in (0..deepest).rev() {
            classes.push((same_name, Some(c)));
        }
    }
    classes
}

/// The index sets that hold a class's candidates for source `s`, old definition `o`.
fn queries(s: &Source, o: &Node, same_name: bool, common_len: Option<usize>) -> Vec<Query> {
    let mut keys: Vec<Query> = Vec::new();
    match common_len {
        None => {
            let whole = s.prefixes.last().copied().flatten();
            if same_name {
                keys.push((ALL_NAME, s.bare, whole));
            } else {
                keys.push((ALL_ANY, Some(ANY), whole));
            }
        }
        Some(c) if c < s.prefixes.len() => {
            let p = s.prefixes[c];
            // A tiny end needs the same full name.
            if o.tiny {
                keys.push((FULL_ALL, s.full, p));
            } else {
                if same_name {
                    keys.push((BIG_NAME, s.bare, p));
                } else {
                    keys.push((BIG_ANY, Some(ANY), p));
                }
                keys.push((FULL_TINY, s.full, p));
            }
        }
        Some(_) => {}
    }
    keys
}

impl<'a, B: Ord + Clone> TargetIndex<'a, B> {
    /// Indexes every target in each of its buckets.
    fn build(targets: &'a [(Node, Vec<B>)], by_depth: bool) -> Self {
        let mut ix = TargetIndex {
            targets,
            by_depth,
            buckets: BTreeMap::new(),
            names: Interner::default(),
            paths: Interner::default(),
            index: BTreeMap::new(),
            depths: BTreeSet::new(),
            deepest: 0,
            node_of: BTreeMap::new(),
        };
        for (j, (t, _)) in targets.iter().enumerate() {
            ix.node_of.entry(t.at).or_insert(j);
        }
        for (t, bs) in targets {
            let d = ix.depth(t);
            ix.depths.insert(d);
            let pre = prefixes(&t.path);
            ix.deepest = ix.deepest.max(pre.len());
            let (bare, full) = (ix.names.id(&t.bare), ix.names.id(&t.full));
            let pre: Vec<u32> = pre.iter().map(|p| ix.paths.id(p)).collect();
            let whole = pre[pre.len() - 1];
            for b in bs {
                let next = u32::try_from(ix.buckets.len()).unwrap_or(ANY);
                let b = *ix.buckets.entry(b.clone()).or_insert(next);
                let mut put = |variant, name, prefix| {
                    ix.index
                        .entry((b, d, variant, name, prefix))
                        .or_default()
                        .insert(t.at);
                };
                put(ALL_NAME, bare, whole);
                put(ALL_ANY, ANY, whole);
                for &p in &pre {
                    put(FULL_ALL, full, p);
                    if t.tiny {
                        put(FULL_TINY, full, p);
                    } else {
                        put(BIG_NAME, bare, p);
                        put(BIG_ANY, ANY, p);
                    }
                }
            }
        }
        ix
    }

    /// A definition's depth when depth counts, else 0.
    fn depth(&self, n: &Node) -> u32 {
        if self.by_depth { n.depth } else { 0 }
    }

    /// The sources in address order, each with what its queries need, leaving out those
    /// that share no bucket with a target and have no extra.
    fn sources(&mut self, sources: &[(Node, Vec<B>)], extras: &[(usize, usize)]) -> Vec<Source> {
        let mut extra_of: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &(s, t) in extras {
            if s < sources.len() && t < self.targets.len() {
                extra_of.entry(s).or_default().push(t);
            }
        }
        let mut order: Vec<usize> = (0..sources.len()).collect();
        order.sort_by_key(|&i| sources[i].0.at);
        let mut list: Vec<Source> = Vec::new();
        for i in order {
            let (o, bs) = &sources[i];
            let pre = prefixes(&o.path);
            self.deepest = self.deepest.max(pre.len());
            let ids: Vec<u32> = bs
                .iter()
                .filter_map(|b| self.buckets.get(b).copied())
                .collect();
            let extras = extra_of.remove(&i).unwrap_or_default();
            if ids.is_empty() && extras.is_empty() {
                continue;
            }
            list.push(Source {
                i,
                depth: self.depth(o),
                buckets: ids,
                bare: self.names.get(&o.bare),
                full: self.names.get(&o.full),
                prefixes: pre.iter().map(|p| self.paths.get(p)).collect(),
                extras,
            });
        }
        list
    }

    /// The first free target of the class `visit` for source `s`, old definition `o`, at
    /// target depth `dt`: from the index, or one of its extras before it.
    fn best(
        &mut self,
        s: &Source,
        o: &Node,
        dt: u32,
        (same_name, common_len): Visit,
        linker: &dyn Linker,
        work: &mut u64,
    ) -> Option<At> {
        // The index sets that hold this class's candidates.
        let keys = queries(s, o, same_name, common_len);
        let want: Class = match common_len {
            None => (!same_name, false, Reverse(common(&o.path, &o.path))),
            Some(c) => (!same_name, true, Reverse(c)),
        };
        let fits = |n: &Node| {
            let k = class(o, n);
            let same = match common_len {
                None => (k.0, k.1) == (want.0, want.1),
                Some(_) => k == want,
            };
            same && allowed(o, n)
        };
        let mut best = self.first_in_index(&s.buckets, dt, &keys, &fits, linker, work);
        for &t in &s.extras {
            *work += 1;
            let n = &self.targets[t].0;
            if self.depth(n) == dt
                && fits(n)
                && linker.new_free(n.at)
                && best.is_none_or(|b| n.at < b)
            {
                best = Some(n.at);
            }
        }
        best
    }

    /// The first free target that `fits` in the index sets `keys` of each of `buckets`
    /// at target depth `dt`, dropping the taken ones met at the front of a set.
    fn first_in_index(
        &mut self,
        buckets: &[u32],
        dt: u32,
        keys: &[Query],
        fits: &impl Fn(&Node) -> bool,
        linker: &dyn Linker,
        work: &mut u64,
    ) -> Option<At> {
        let mut best: Option<At> = None;
        for &b in buckets {
            for &(variant, name, prefix) in keys {
                let (Some(name), Some(prefix)) = (name, prefix) else {
                    continue;
                };
                let Some(set) = self.index.get_mut(&(b, dt, variant, name, prefix)) else {
                    continue;
                };
                // Taken entries never become free again: drop them as met.
                while let Some(&n) = set.first() {
                    *work += 1;
                    if linker.new_free(n) {
                        break;
                    }
                    set.pop_first();
                }
                // The first is of this class but in odd cases (a name with an
                // ordinal, say); look on for one that is.
                for &n in set.iter() {
                    *work += 1;
                    if best.is_some_and(|b| b <= n) {
                        break;
                    }
                    let node = self.node_of.get(&n).map(|&j| &self.targets[j].0);
                    if linker.new_free(n) && node.is_some_and(fits) {
                        best = Some(n);
                        break;
                    }
                }
            }
        }
        best
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::collections::BTreeSet;

    use super::{Linker, Node, allowed, class, link_by_class};
    use crate::domain::matching::state::At;

    /// Linking with nothing carried: two sets of taken ends.
    #[derive(Default)]
    struct Plain {
        old: BTreeSet<At>,
        new: BTreeSet<At>,
        made: Vec<(At, At)>,
    }

    impl Linker for Plain {
        fn old_free(&self, at: At) -> bool {
            !self.old.contains(&at)
        }
        fn new_free(&self, at: At) -> bool {
            !self.new.contains(&at)
        }
        fn link(&mut self, o: At, n: At) {
            self.old.insert(o);
            self.new.insert(n);
            self.made.push((o, n));
        }
    }

    /// The reference: every allowed pair, sorted, linked greedily.
    fn brute(
        sources: &[(Node, Vec<u8>)],
        targets: &[(Node, Vec<u8>)],
        extras: &[(usize, usize)],
        by_depth: bool,
    ) -> Vec<(At, At)> {
        let mut pairs = Vec::new();
        for (i, (o, ob)) in sources.iter().enumerate() {
            for (j, (n, nb)) in targets.iter().enumerate() {
                let shared = ob.iter().any(|b| nb.contains(b)) || extras.contains(&(i, j));
                if shared && allowed(o, n) {
                    let level = if by_depth { o.depth + n.depth } else { 0 };
                    pairs.push((level, class(o, n), o.at, n.at));
                }
            }
        }
        pairs.sort();
        let mut p = Plain::default();
        for (_, _, o, n) in pairs {
            if p.old_free(o) && p.new_free(n) {
                p.link(o, n);
            }
        }
        p.made
    }

    pub(crate) struct Rng(pub u64);

    impl Rng {
        pub(crate) fn below(&mut self, m: usize) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((self.0 >> 33) as usize) % m.max(1)
        }
    }

    fn node(rng: &mut Rng, file: usize, index: usize) -> Node {
        let paths = [
            "a/x.py", "a/y.py", "b/x.py", "c/d/e.py", "c/g.py", "q.py", "a",
        ];
        let names = ["get", "put", "run", "get#2"];
        let parents = ["", "C.", "D."];
        let bare = names[rng.below(names.len())];
        let bare = bare.split('#').next().unwrap_or(bare).to_string();
        let full = format!(
            "{}{}",
            parents[rng.below(parents.len())],
            names[rng.below(names.len())]
        );
        Node {
            at: (file, index),
            depth: 1 + rng.below(3) as u32,
            bare,
            full,
            path: paths[rng.below(paths.len())].to_string(),
            tiny: rng.below(3) == 0,
        }
    }

    /// Asking without using up, as the copy search does: the second side stays free.
    #[derive(Default)]
    struct Asking {
        answer: std::collections::BTreeMap<At, At>,
    }

    impl Linker for Asking {
        fn old_free(&self, at: At) -> bool {
            !self.answer.contains_key(&at)
        }
        fn new_free(&self, _: At) -> bool {
            true
        }
        fn link(&mut self, o: At, n: At) {
            self.answer.insert(o, n);
        }
    }

    #[test]
    fn asking_without_using_up_is_scanning_every_candidate() {
        let mut rng = Rng(23);
        let mut answered = 0;
        for round in 0..300 {
            let (ns, nt) = (1 + rng.below(14), 1 + rng.below(14));
            let sources: Vec<(Node, Vec<u8>)> = (0..ns)
                .map(|i| (node(&mut rng, i % 4, i), vec![rng.below(3) as u8]))
                .collect();
            let targets: Vec<(Node, Vec<u8>)> = (0..nt)
                .map(|i| (node(&mut rng, i % 3, 100 + i), vec![rng.below(3) as u8]))
                .collect();
            // The reference: for each source, the allowed target of its bucket that
            // is first by (class, address).
            let mut expected = std::collections::BTreeMap::new();
            for (o, ob) in &sources {
                let best = targets
                    .iter()
                    .filter(|(n, nb)| ob == nb && allowed(o, n))
                    .map(|(n, _)| (class(o, n), n.at))
                    .min();
                if let Some((_, at)) = best {
                    expected.insert(o.at, at);
                }
            }
            let mut asking = Asking::default();
            let mut work = 0;
            link_by_class(&sources, &targets, &[], false, &mut asking, &mut work);
            assert_eq!(asking.answer, expected, "round {round}");
            answered += expected.len();
        }
        assert!(answered > 500, "{answered}");
    }

    #[test]
    fn linking_by_class_is_sorting_every_pair() {
        let mut rng = Rng(7);
        for round in 0..300 {
            let (ns, nt) = (1 + rng.below(14), 1 + rng.below(14));
            let buckets = |rng: &mut Rng| -> Vec<u8> {
                let mut b = vec![rng.below(3) as u8];
                if rng.below(4) == 0 {
                    b.push(rng.below(3) as u8);
                }
                b
            };
            let sources: Vec<(Node, Vec<u8>)> = (0..ns)
                .map(|i| (node(&mut rng, i % 4, i), buckets(&mut rng)))
                .collect();
            let targets: Vec<(Node, Vec<u8>)> = (0..nt)
                .map(|i| (node(&mut rng, i % 3, 100 + i), buckets(&mut rng)))
                .collect();
            let extras: Vec<(usize, usize)> = (0..rng.below(4))
                .map(|_| (rng.below(ns), rng.below(nt)))
                .collect();
            for by_depth in [true, false] {
                let expected = brute(&sources, &targets, &extras, by_depth);
                let mut p = Plain::default();
                let mut work = 0;
                link_by_class(&sources, &targets, &extras, by_depth, &mut p, &mut work);
                let (mut got, mut want) = (p.made.clone(), expected.clone());
                got.sort();
                want.sort();
                assert_eq!(got, want, "round {round}, by depth {by_depth}");
            }
        }
    }
}
