//! Alike families: units, their scores and the joining of units (design 6.4).

use std::collections::BTreeMap;

use montjoie_lang::similarity;

use crate::{Def, Params, Wholes, by_address};

/// Every pair `(i, j, score)`, `i < j`, of `runs` (each sorted, with repeats) whose
/// likeness is at least `threshold`, ordered by `(i, j)`: exactly the pairs that scoring
/// every pair gives.
///
/// A pair is skipped only when its sizes alone keep it under the threshold: with
/// `|a| <= |b|`, at most `|a|` runs are common and at least `|b|` are in the union, so
/// the likeness is at most `|a| / |b|`, and rounding a quotient keeps that order.
pub fn alike_pairs(runs: &[Vec<u64>], threshold: f64) -> Vec<(usize, usize, f64)> {
    let mut by_len: Vec<usize> = (0..runs.len()).collect();
    by_len.sort_by_key(|&i| (runs[i].len(), i));
    let mut out = Vec::new();
    for (p, &a) in by_len.iter().enumerate() {
        for &b in &by_len[p + 1..] {
            let (short, long) = (runs[a].len(), runs[b].len());
            // Two empty lists score 1; otherwise the bound only falls from here on.
            if long > 0 && (short as f64 / long as f64) < threshold {
                break;
            }
            let score = similarity(&runs[a], &runs[b]);
            if score >= threshold {
                out.push((a.min(b), a.max(b), score));
            }
        }
    }
    out.sort_by_key(|&(i, j, _)| (i, j));
    out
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
