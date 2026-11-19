//! Alike families: units, their scores and the joining of units (design 6.4).

use std::collections::BTreeMap;

use montjoie_lang::similarity;
use rayon::prelude::*;

use crate::{Def, Params, Wholes, by_address};

/// Pairs of lists, `(i, j, score)`.
type Pairs = Vec<(usize, usize, f64)>;

/// Every pair `(i, j, score)`, `i < j`, of `runs` (each sorted, with repeats) whose
/// likeness is at least `threshold`, ordered by `(i, j)`: exactly the pairs that scoring
/// every pair gives, each scored by `similarity` as scoring every pair would.
///
/// Filters choose which pairs are scored; none drops a pair that `similarity` puts at or
/// above `threshold`, for any `threshold` in (0, 1] (for one of 0 or less, every pair is
/// scored).
///
/// - **Sets.** The `k`-th repeat of a run is the element `(run, k)`. The common runs of
///   two lists are then the common elements of their sets, and the union likewise: the
///   likeness is the set Jaccard of the two sets, and `|set| = |list|`.
/// - **What a pair needs.** For sizes `a` and `b`, `pair_need(a, b)` is the least `o`
///   with `fl(o / (a + b - o)) >= threshold`. That quotient grows with `o`, and it is
///   `similarity`'s own test for `o` common elements, so a pair scores at least the
///   threshold exactly when it has at least `pair_need` common elements. When no `o` up
///   to the smaller size will do, the pair is never a candidate.
/// - **Prefixes.** Every set is put in one global order, rarest element first. In a pair
///   with `o` common elements, the first common one has the other `o - 1` after it in
///   both sets, so it lies within the first `|x| - o + 1` elements of each. The lists
///   are taken shortest first, and each is probed against the earlier ones. A longer
///   list `x` probes with its first `|x| - need(x) + 1` elements, `need(x)` being the
///   least `o` with `fl(o / |x|) >= threshold`: the union is at least `|x|`, so a pair
///   that reaches the threshold has `fl(o / |x|) >= threshold` and `o >= need(x)`. A
///   shorter list `y` is indexed by its first `|y| - pair_need(|y|, |y|) + 1`: a longer
///   partner needs at least as many common elements as one of `y`'s own size.
/// - **Positions.** When `x` meets `y` at its `i`-th element and `y`'s `j`-th, the
///   common elements before it are exactly those met before (both sets are in the one
///   order, and all of them lie in the two prefixes), and at most the shorter of the two
///   rests follow. When those cannot reach `pair_need`, the pair is dropped.
/// - **Counting.** A pair that is left is merged on from just after the last element
///   met, with the common elements met, and stops once those and the shorter rest
///   cannot reach `pair_need`. Only a pair with enough common elements is scored, by
///   `similarity`.
pub fn alike_pairs(runs: &[Vec<u64>], threshold: f64) -> Vec<(usize, usize, f64)> {
    let mut out = if threshold > 0.0 {
        filtered_pairs(runs, threshold).0
    } else {
        every_pair(runs, threshold)
    };
    out.sort_by_key(|&(i, j, _)| (i, j));
    out
}

/// Scoring every pair.
fn every_pair(runs: &[Vec<u64>], threshold: f64) -> Pairs {
    let mut out = Vec::new();
    for i in 0..runs.len() {
        for j in i + 1..runs.len() {
            let score = similarity(&runs[i], &runs[j]);
            if score >= threshold {
                out.push((i, j, score));
            }
        }
    }
    out
}

/// The least `o` in `1..=len` with `fl(o / len) >= threshold`, for `threshold` in
/// (0, 1] and `len >= 1`.
fn need(len: usize, threshold: f64) -> usize {
    let at = |o: usize| o as f64 / len as f64 >= threshold;
    let mut o = ((threshold * len as f64).ceil() as usize).clamp(1, len);
    while o > 1 && at(o - 1) {
        o -= 1;
    }
    while o < len && !at(o) {
        o += 1;
    }
    o
}

/// The least number of common elements with which two sets of sizes `a` and `b` (both
/// at least 1) score at least `threshold`, or `None` when no number up to the smaller
/// size will do (see [`alike_pairs`]).
fn pair_need(a: usize, b: usize, threshold: f64) -> Option<usize> {
    let most = a.min(b);
    let at = |o: usize| o as f64 / (a + b - o) as f64 >= threshold;
    let guess = threshold * (a + b) as f64 / (1.0 + threshold);
    let mut o = (guess.ceil() as usize).min(most);
    while o > 0 && at(o - 1) {
        o -= 1;
    }
    while o <= most && !at(o) {
        o += 1;
    }
    (o <= most).then_some(o)
}

/// Each list as a set of numbered elements, `(run, k)` for the `k`-th repeat of a run,
/// sorted in the global order: rarest first, then by the element.
fn ordered_sets(runs: &[Vec<u64>]) -> Vec<Vec<u32>> {
    let sets: Vec<Vec<(u64, u32)>> = runs
        .iter()
        .map(|r| {
            let mut out: Vec<(u64, u32)> = Vec::with_capacity(r.len());
            for &v in r {
                let k = match out.last() {
                    Some(&(w, k)) if w == v => k + 1,
                    _ => 0,
                };
                out.push((v, k));
            }
            out
        })
        .collect();
    let mut all: Vec<(u64, u32)> = sets.iter().flatten().copied().collect();
    all.sort_unstable();
    let elements: Vec<((u64, u32), usize)> = all
        .chunk_by(|a, b| a == b)
        .map(|c| (c[0], c.len()))
        .collect();
    let mut by_rarity: Vec<usize> = (0..elements.len()).collect();
    by_rarity.sort_unstable_by_key(|&e| (elements[e].1, elements[e].0));
    let mut rank = vec![0u32; elements.len()];
    for (r, &e) in by_rarity.iter().enumerate() {
        rank[e] = r as u32;
    }
    sets.iter()
        .map(|s| {
            let mut v: Vec<u32> = s
                .iter()
                .map(|e| {
                    rank[elements
                        .binary_search_by(|(f, _)| f.cmp(e))
                        .expect("counted")]
                })
                .collect();
            v.sort_unstable();
            v
        })
        .collect()
}

/// Whether two sets, in the global order, have at least `wanted` common elements,
/// given `common` of them before `x[i]` and `y[j]`; stopping as soon as they cannot.
fn at_least(
    x: &[u32],
    y: &[u32],
    (mut i, mut j): (usize, usize),
    mut common: usize,
    wanted: usize,
) -> bool {
    while i < x.len() && j < y.len() {
        if common + (x.len() - i).min(y.len() - j) < wanted {
            return false;
        }
        match x[i].cmp(&y[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                common += 1;
                i += 1;
                j += 1;
            }
        }
    }
    common >= wanted
}

/// What one probing thread knows of each other list, for the list it is probing.
struct Scratch {
    /// The last list each was met for.
    met: Vec<usize>,
    dropped: Vec<bool>,
    /// The common elements met so far, and the places of the last in the two sets.
    common: Vec<usize>,
    last: Vec<(usize, usize)>,
    /// What the pair needs.
    wanted: Vec<usize>,
    candidates: Vec<usize>,
}

/// The pairs of the filters (see [`alike_pairs`]), threshold above 0, and how many pairs
/// were left to count. The lists are probed in parallel; each probe reads only the
/// index, so the pairs do not depend on the threads.
fn filtered_pairs(runs: &[Vec<u64>], threshold: f64) -> (Pairs, usize) {
    let ordered = ordered_sets(runs);
    let n = runs.len();
    let mut by_len: Vec<usize> = (0..n).collect();
    by_len.sort_by_key(|&i| (runs[i].len(), i));
    let empty = by_len.iter().take_while(|&&i| runs[i].is_empty()).count();
    let mut out = Vec::new();
    // Two empty lists score 1; an empty list and another score 0.
    for (p, &a) in by_len[..empty].iter().enumerate() {
        for &b in &by_len[p + 1..empty] {
            out.push((a.min(b), a.max(b), similarity(&runs[a], &runs[b])));
        }
    }
    // For each element, the lists whose index prefix holds it, by their place in
    // `by_len`, and its place in the list.
    let elements = ordered
        .iter()
        .flatten()
        .max()
        .map_or(0, |&e| e as usize + 1);
    let mut index: Vec<Vec<(usize, usize)>> = vec![Vec::new(); elements];
    for (q, &y) in by_len.iter().enumerate().skip(empty) {
        let ly = runs[y].len();
        let own = pair_need(ly, ly, threshold).expect("a list scores 1 with itself");
        for (j, &e) in ordered[y][..ly - own + 1].iter().enumerate() {
            index[e as usize].push((q, j));
        }
    }
    let scratch = || Scratch {
        met: vec![usize::MAX; n],
        dropped: vec![false; n],
        common: vec![0; n],
        last: vec![(0, 0); n],
        wanted: vec![0; n],
        candidates: Vec::new(),
    };
    let probed: Vec<(Pairs, usize)> = (empty..n)
        .into_par_iter()
        .map_init(scratch, |s, q| {
            let x = by_len[q];
            let (xs, lx) = (&ordered[x], runs[x].len());
            s.candidates.clear();
            for (i, &e) in xs[..lx - need(lx, threshold) + 1].iter().enumerate() {
                // Only the lists before this one, which come first in each entry.
                for &(p, j) in index[e as usize].iter().take_while(|&&(p, _)| p < q) {
                    let ly = runs[by_len[p]].len();
                    if s.met[p] != q {
                        s.met[p] = q;
                        s.candidates.push(p);
                        s.common[p] = 0;
                        match pair_need(lx, ly, threshold) {
                            Some(o) => (s.dropped[p], s.wanted[p]) = (false, o),
                            None => s.dropped[p] = true,
                        }
                    }
                    if s.dropped[p] {
                        continue;
                    }
                    s.common[p] += 1;
                    s.last[p] = (i, j);
                    if s.common[p] + (lx - i - 1).min(ly - j - 1) < s.wanted[p] {
                        s.dropped[p] = true;
                    }
                }
            }
            let mut found = Vec::new();
            let mut counted = 0;
            for &p in s.candidates.iter().filter(|&&p| !s.dropped[p]) {
                counted += 1;
                let y = by_len[p];
                let (i, j) = s.last[p];
                if at_least(xs, &ordered[y], (i + 1, j + 1), s.common[p], s.wanted[p]) {
                    let score = similarity(&runs[x], &runs[y]);
                    debug_assert!(score >= threshold);
                    found.push((x.min(y), x.max(y), score));
                }
            }
            (found, counted)
        })
        .collect();
    let mut counted = 0;
    for (found, c) in probed {
        out.extend(found);
        counted += c;
    }
    (out, counted)
}

/// More than one unit, every two at least the threshold alike.
pub(crate) struct Group {
    /// The definitions of its units, in address order.
    pub members: Vec<usize>,
    /// The lowest score between two of its units.
    pub likeness: f64,
}

/// The alike groups of `defs`, each of more than one unit.
pub(crate) fn groups(defs: &[Def], w: &Wholes, params: &Params) -> Vec<Group> {
    // Units: the definitions that take part, those of one kind and one whole values hash
    // taken as one (they have the same runs).
    let mut by_frame: BTreeMap<(&str, u32), Vec<usize>> = BTreeMap::new();
    for (i, d) in defs.iter().enumerate() {
        if d.kind != "module"
            && !w.mostly_values(i, params.values_share)
            && w.size[i] >= params.alike_min_size
        {
            by_frame.entry((&d.kind, w.frames[i])).or_default().push(i);
        }
    }
    // Numbered in the order of their first addresses.
    let mut units: Vec<Vec<usize>> = by_frame
        .into_values()
        .map(|mut v| {
            v.sort_by(|&a, &b| by_address(defs, a, b));
            v
        })
        .collect();
    units.sort_by(|a, b| by_address(defs, a[0], b[0]));

    // Scores, between units of one kind.
    let mut of_kind: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (u, unit) in units.iter().enumerate() {
        of_kind.entry(&defs[unit[0]].kind).or_default().push(u);
    }
    let mut score: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    for kind in of_kind.values() {
        let runs: Vec<Vec<u64>> = kind.iter().map(|&u| w.runs[units[u][0]].clone()).collect();
        for (i, j, s) in alike_pairs(&runs, params.threshold) {
            // `kind` is in unit order, so the first of a pair is the lower unit.
            score.insert((kind[i], kind[j]), s);
        }
    }

    // Joining: in descending score, ties by the first address of each unit.
    let mut pairs: Vec<(usize, usize, f64)> = score.iter().map(|(&(u, v), &s)| (u, v, s)).collect();
    pairs.sort_by(|a, b| b.2.total_cmp(&a.2).then((a.0, a.1).cmp(&(b.0, b.1))));
    let scored = |u: usize, v: usize| score.get(&(u.min(v), u.max(v))).copied();
    let mut group_of: Vec<usize> = (0..units.len()).collect();
    let mut groups: Vec<Vec<usize>> = (0..units.len()).map(|u| vec![u]).collect();
    for (u, v, _) in pairs {
        let (g, h) = (group_of[u], group_of[v]);
        if g == h {
            continue;
        }
        let every = groups[g]
            .iter()
            .all(|&a| groups[h].iter().all(|&b| scored(a, b).is_some()));
        if every {
            let (keep, gone) = (g.min(h), g.max(h));
            let moved = std::mem::take(&mut groups[gone]);
            for &m in &moved {
                group_of[m] = keep;
            }
            groups[keep].extend(moved);
        }
    }

    groups
        .into_iter()
        .filter(|g| g.len() > 1)
        .map(|g| {
            let mut likeness = f64::INFINITY;
            for (i, &a) in g.iter().enumerate() {
                for &b in &g[i + 1..] {
                    likeness = likeness.min(scored(a, b).expect("joined units are scored"));
                }
            }
            let mut members: Vec<usize> = g.iter().flat_map(|&u| units[u].clone()).collect();
            members.sort_by(|&a, &b| by_address(defs, a, b));
            Group { members, likeness }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{every_pair, filtered_pairs};

    /// A small deterministic generator (xorshift64*).
    fn below(state: &mut u64, n: u64) -> u64 {
        *state ^= *state >> 12;
        *state ^= *state << 25;
        *state ^= *state >> 27;
        (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) % n
    }

    #[test]
    fn the_filters_leave_few_pairs_and_lose_none() {
        let mut state = 0x5eed_u64;
        let mut runs: Vec<Vec<u64>> = (0..400)
            .map(|_| {
                let mut r: Vec<u64> = (0..40 + below(&mut state, 40))
                    .map(|_| below(&mut state, 2000))
                    .collect();
                r.sort_unstable();
                r
            })
            .collect();
        // Twenty near copies.
        for k in 0..20 {
            let mut copy = runs[k * 10].clone();
            copy[0] = 5000 + k as u64;
            copy.sort_unstable();
            runs[k * 10 + 5] = copy;
        }
        let all = runs.len() * (runs.len() - 1) / 2;
        for t in [0.6, 0.9, 0.3] {
            let (mut found, counted) = filtered_pairs(&runs, t);
            found.sort_by_key(|&(i, j, _)| (i, j));
            assert_eq!(found, every_pair(&runs, t), "threshold {t}");
            assert!(found.len() >= 20, "threshold {t}: {} pairs", found.len());
            // At the thresholds that matter, the filters drop most pairs before counting.
            if t >= 0.6 {
                assert!(
                    counted * 4 < all,
                    "threshold {t}: {counted} of {all} counted"
                );
            }
        }
    }
}
