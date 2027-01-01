//! Changed through a dependency (design 8.7): the definitions whose own content did not
//! change between two commits but whose `meaning` did, each grouped under the changed
//! definitions that caused it.
//!
//! The pairs are those of the semantic diff not in its list `changed`, and, for a file
//! with the same blob at the same path at both ends, each of its definitions with
//! itself. A container whose members changed is compared like any other pair: its
//! `meaning` covers its shell alone. The category is an overlay: it reads the diff's
//! lists and changes none.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use sorcerer_leyline_history::domain::semantic_diff::SemanticDiff;

use super::graph::{DefId, Graph, Use};
use super::tree::TreeDeps;

/// A definition changed through a dependency.
#[derive(Debug, Clone, PartialEq)]
pub struct Affected {
    /// At the second commit.
    pub address: String,
    /// At the first commit, when it differs.
    pub from: Option<String>,
    /// It refers to the cause it is listed under itself. Always false when unattributed.
    pub direct: bool,
    /// The score of the guess its pairing rests on, when it rests on one.
    pub guess: Option<f64>,
    /// Unattributed only: the kinds of its names differ between the two ends (see
    /// [`through_dependency`]). Always false under a cause.
    pub resolves_differently: bool,
    /// Under a cause: the address at the second commit of the definition before it on
    /// the way from the cause (see [`through_dependency`]). None when unattributed.
    pub through: Option<String>,
}

/// A changed or added definition and the definitions changed through it.
#[derive(Debug, Clone, PartialEq)]
pub struct Cause {
    /// At the second commit.
    pub cause: String,
    /// How many definitions are under it.
    pub affected: u32,
    /// How many of them refer to it themselves.
    pub direct: u32,
    /// By address.
    pub definitions: Vec<Affected>,
}

/// What changed through a dependency between two commits.
#[derive(Debug, Clone, PartialEq)]
pub struct Through {
    /// How many definitions changed through a dependency, each counted once.
    pub total: u32,
    /// By `affected`, most first, then by `cause`. A definition with several causes is
    /// under each.
    pub causes: Vec<Cause>,
    /// The definitions for which no cause was found: the definition they used was
    /// removed, or a name in them now resolves differently. By address.
    pub unattributed: Vec<Affected>,
}

/// A definition of the second graph and the one of the first it continues.
#[derive(Debug, Clone, PartialEq)]
struct Pair {
    from: DefId,
    to: DefId,
    guess: Option<f64>,
}

/// What changed through a dependency from `a` to `b`, two ends of `diff` in one
/// language.
///
/// A pair is affected when the `meaning` of its definition at `b` differs from that at
/// `a`, each end's taken from its `meanings_renamed` when it has them: both ends are
/// asked with the diff's renames when there are any, so that a name left as text that
/// a rename touched is written alike at both. A caller must ask both ends alike, with
/// the same renames or with none: one end hashed under renames and the other not would
/// list what did not change. A definition the diff lists
/// as changed or added is a cause, never affected. The causes of an affected
/// definition are found at `b`, breadth first along what each definition refers to: a
/// changed or added target is a cause and the walk stops there; an affected target is
/// walked through; any other target ends the path. A module (a file's definition 0) is
/// never a cause and is not walked through: a reference to it writes none of its
/// `meaning`, so a changed module cannot be why a definition's `meaning` differs.
///
/// An unattributed definition [`resolves differently`](Affected::resolves_differently)
/// when what the index made of its names differs in kind between the two ends: the
/// sequence of what each of its names is ([`Use`] without what it carries), written
/// then hidden, at `a` is not the one at `b`. The two definitions of a pair have the
/// same text up to renames, so their names line up; sequences of different lengths
/// differ.
///
/// A definition under a cause has the definition before it: going out from the cause one
/// step at a time over the definitions under it, a definition first reached at step `k`
/// has before it one of step `k - 1` that it uses and that is no module (the cause at
/// step 0), of several the one with the smaller address at `b`.
pub fn through_dependency(a: &TreeDeps, b: &TreeDeps, diff: &SemanticDiff) -> Through {
    let causes: BTreeSet<&str> = diff
        .changed
        .iter()
        .map(|c| c.address.as_str())
        .chain(diff.added.iter().map(String::as_str))
        .collect();
    let is_cause = |d: DefId| causes.contains(b.graph.defs[d as usize].address.as_str());
    // An end with no definition (a language with files at one end only) has nothing to
    // compare, however it was asked.
    debug_assert!(
        a.graph.defs.is_empty()
            || b.graph.defs.is_empty()
            || a.meanings_renamed.is_some() == b.meanings_renamed.is_some(),
        "both ends are asked with the same renames"
    );
    let before = a.meanings_renamed.as_ref().unwrap_or(&a.meanings);
    let after = b.meanings_renamed.as_ref().unwrap_or(&b.meanings);
    let affected: BTreeMap<DefId, Pair> = pairs(a, b, diff)
        .into_iter()
        .filter(|p| !is_cause(p.to) && after[p.to as usize] != before[p.from as usize])
        .map(|p| (p.to, p))
        .collect();
    let entry = |p: &Pair, direct: bool, through: Option<String>| {
        let address = &b.graph.defs[p.to as usize].address;
        let from = &a.graph.defs[p.from as usize].address;
        Affected {
            address: address.clone(),
            from: (from != address).then(|| from.clone()),
            direct,
            guess: p.guess,
            resolves_differently: false,
            through,
        }
    };
    let mut found_under: BTreeMap<DefId, Vec<(DefId, bool)>> = BTreeMap::new();
    let mut unattributed = Vec::new();
    for (&d, pair) in &affected {
        let found = causes_of(&b.graph, d, &is_cause, &|t| affected.contains_key(&t));
        if found.is_empty() {
            let kinds = |deps: &TreeDeps, d: DefId| -> Vec<std::mem::Discriminant<Use>> {
                let names = &deps.graph.names[d as usize];
                names
                    .written
                    .iter()
                    .map(|(_, u)| u)
                    .chain(&names.hidden)
                    .map(std::mem::discriminant)
                    .collect()
            };
            unattributed.push(Affected {
                resolves_differently: kinds(a, pair.from) != kinds(b, pair.to),
                ..entry(pair, false, None)
            });
        }
        for (cause, direct) in found {
            found_under.entry(cause).or_default().push((d, direct));
        }
    }
    let mut under: BTreeMap<&str, Vec<Affected>> = BTreeMap::new();
    for (cause, found) in found_under {
        let before = befores(&b.graph, cause, &found);
        let definitions = found.into_iter().map(|(d, direct)| {
            let through = before
                .get(&d)
                .map(|&t| b.graph.defs[t as usize].address.clone());
            entry(&affected[&d], direct, through)
        });
        let cause = b.graph.defs[cause as usize].address.as_str();
        under.entry(cause).or_default().extend(definitions);
    }
    let mut causes: Vec<Cause> = under
        .into_iter()
        .map(|(cause, mut definitions)| {
            definitions.sort_by(|x, y| x.address.cmp(&y.address));
            Cause {
                cause: cause.to_string(),
                affected: definitions.len() as u32,
                direct: definitions.iter().filter(|d| d.direct).count() as u32,
                definitions,
            }
        })
        .collect();
    causes.sort_by(|x, y| y.affected.cmp(&x.affected).then(x.cause.cmp(&y.cause)));
    unattributed.sort_by(|x, y| x.address.cmp(&y.address));
    Through {
        total: affected.len() as u32,
        causes,
        unattributed,
    }
}

/// The pairs to compare: the diff's pairs not in `changed` whose two addresses the
/// graphs have, and each definition of a file with the same blob at both ends paired
/// with the definition of the same address at `a`.
fn pairs(a: &TreeDeps, b: &TreeDeps, diff: &SemanticDiff) -> Vec<Pair> {
    let mut out: Vec<Pair> = diff
        .pairs
        .iter()
        .filter(|p| !p.changed)
        .filter_map(|p| {
            Some(Pair {
                from: a.graph.id(&p.from)?,
                to: b.graph.id(&p.to)?,
                guess: p.guess,
            })
        })
        .collect();
    let at_a: BTreeMap<&str, _> = a.files.iter().map(|(p, blob)| (p.as_str(), blob)).collect();
    let same: BTreeSet<u32> = b
        .files
        .iter()
        .enumerate()
        .filter(|(_, (path, blob))| at_a.get(path.as_str()) == Some(&blob))
        .map(|(f, _)| f as u32)
        .collect();
    for (to, def) in b.graph.defs.iter().enumerate() {
        if !same.contains(&def.file) {
            continue;
        }
        if let Some(from) = a.graph.id(&def.address) {
            out.push(Pair {
                from,
                to: to as DefId,
                guess: None,
            });
        }
    }
    out
}

/// Each definition of `found`, those under `cause`, with the definition before it: level
/// by level from `cause` over `found`, a definition first reached at a level has before
/// it the definition of the level before with the smaller address among those it uses
/// that are no module.
fn befores(graph: &Graph, cause: DefId, found: &[(DefId, bool)]) -> BTreeMap<DefId, DefId> {
    let address = |d: DefId| graph.defs[d as usize].address.as_bytes();
    let mut before: BTreeMap<DefId, DefId> = BTreeMap::new();
    let mut level = BTreeSet::from([cause]);
    while !level.is_empty() {
        let mut next: BTreeMap<DefId, DefId> = BTreeMap::new();
        for &(u, _) in found {
            if u == cause || before.contains_key(&u) {
                continue;
            }
            let on_level = graph.uses[u as usize]
                .iter()
                .copied()
                .filter(|&t| t != u && level.contains(&t) && graph.defs[t as usize].index != 0);
            if let Some(best) = on_level.min_by(|&x, &y| address(x).cmp(address(y))) {
                next.insert(u, best);
            }
        }
        level = next.keys().copied().collect();
        before.extend(next);
    }
    // `causes_of` found `cause` from each of `found` along `uses`, walking through
    // definitions under `cause` only, so each of them is on a level.
    debug_assert_eq!(
        before.len(),
        found.len(),
        "a definition under a cause is on no level"
    );
    before
}

/// The causes of `start` in `graph`, each with whether `start` refers to it itself:
/// breadth first along `uses`, each definition visited once, skipping modules, stopping
/// at a cause, walking through an affected definition, and ending the path at any other.
fn causes_of(
    graph: &Graph,
    start: DefId,
    is_cause: &dyn Fn(DefId) -> bool,
    is_affected: &dyn Fn(DefId) -> bool,
) -> BTreeMap<DefId, bool> {
    let mut found = BTreeMap::new();
    let mut seen = BTreeSet::from([start]);
    let mut queue = VecDeque::from([start]);
    while let Some(d) = queue.pop_front() {
        for &t in &graph.uses[d as usize] {
            if graph.defs[t as usize].index == 0 || !seen.insert(t) {
                continue;
            }
            if is_cause(t) {
                found.insert(t, d == start);
            } else if is_affected(t) {
                queue.push_back(t);
            }
        }
    }
    found
}
