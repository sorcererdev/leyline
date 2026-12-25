//! The walk back along a table's uses: the definitions an edit reaches, found from the
//! definitions edited, each grouped under the edited definition that reached it.
//!
//! It is [`through_dependency`](crate::through_dependency)'s walk turned round: that one
//! goes from a changed `meaning` to what caused it, this one from what was edited to what
//! uses it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::graph::DefId;
use super::places::{Places, Settled};

/// What a walk back along the uses of a table found.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Back {
    /// For each cause that reached something: the definitions reached from it, in id
    /// order, each with whether it uses the cause itself.
    pub under: BTreeMap<DefId, Vec<(DefId, bool)>>,
    /// The definitions reached from `unknown` and from no cause, in id order.
    pub apart: Vec<DefId>,
}

/// The definitions that use those of `causes` and `unknown`, at any remove.
///
/// An edge goes from the definition of a name to each definition the name resolved to;
/// no other kind of name makes one, and an edge from a definition to itself is dropped.
/// A module (a definition with no container) can be reached and listed, but nothing is
/// walked from it, as a start or on the way: a reference to a module writes none of its
/// `meaning`. A definition in `causes`, `unknown` or `gone` is never listed and never
/// walked through.
///
/// The users are followed breadth first from each cause that is no module, each
/// definition reached listed once under it, with whether it uses the cause itself. The
/// same walk, from every definition of `unknown` that is no module at once, gives
/// `apart`: what those reach and no cause does.
pub fn walk_back(places: &Places, causes: &[DefId], unknown: &[DefId], gone: &[DefId]) -> Back {
    let users = users(places);
    let barred: BTreeSet<DefId> = causes.iter().chain(unknown).chain(gone).copied().collect();
    let mut under = BTreeMap::new();
    let mut by_a_cause = BTreeSet::new();
    for &cause in causes {
        let found = reach(places, &users, &barred, &[cause]);
        if !found.is_empty() {
            by_a_cause.extend(found.keys().copied());
            under.insert(cause, found.into_iter().collect());
        }
    }
    // One walk from every definition of `unknown` together: `apart` keeps no `direct`, so
    // what it reaches is what the walks from each would reach, put together.
    let apart = reach(places, &users, &barred, unknown)
        .into_keys()
        .filter(|d| !by_a_cause.contains(d))
        .collect();
    Back { under, apart }
}

/// The definitions that use those of `starts`, at any remove, by the edges of
/// [`walk_back`], in one walk from all of them: a definition of `barred` is never reached
/// and never walked through, and nothing is walked from a module, as a start or on the
/// way. A start is reached only when another start uses it and it is not barred.
pub fn reached_back(places: &Places, starts: &[DefId], barred: &[DefId]) -> BTreeSet<DefId> {
    let barred: BTreeSet<DefId> = barred.iter().copied().collect();
    reach(places, &users(places), &barred, starts)
        .into_keys()
        .collect()
}

/// For each definition, the definitions with a name resolved to it, itself left out.
fn users(places: &Places) -> BTreeMap<DefId, BTreeSet<DefId>> {
    let mut users: BTreeMap<DefId, BTreeSet<DefId>> = BTreeMap::new();
    for name in &places.names {
        if let Settled::Defs(targets) = &name.what {
            for &t in targets.iter().filter(|&&t| t != name.def) {
                users.entry(t).or_default().insert(name.def);
            }
        }
    }
    users
}

/// Breadth first from `starts`, along `users`, each definition reached once, with whether
/// it uses one of `starts` itself. Nothing in `barred` is reached, and nothing is walked
/// from a module.
fn reach(
    places: &Places,
    users: &BTreeMap<DefId, BTreeSet<DefId>>,
    barred: &BTreeSet<DefId>,
    starts: &[DefId],
) -> BTreeMap<DefId, bool> {
    let is_module = |d: DefId| places.defs[d as usize].container.is_none();
    let mut found = BTreeMap::new();
    let mut queue: VecDeque<DefId> = starts.iter().copied().filter(|&d| !is_module(d)).collect();
    let from: BTreeSet<DefId> = queue.iter().copied().collect();
    while let Some(d) = queue.pop_front() {
        for &u in users.get(&d).into_iter().flatten() {
            if barred.contains(&u) || found.contains_key(&u) {
                continue;
            }
            found.insert(u, from.contains(&d));
            if !is_module(u) {
                queue.push_back(u);
            }
        }
    }
    found
}
