//! Exact sets: definitions equal at the identical, names or values level (design 6.3).

use std::collections::BTreeMap;

use sorcerer_leyline_lang::domain::hash::Hash;

use crate::domain::def::{Def, Level, Wholes, by_address};
use crate::domain::params::Params;

/// Two or more definitions of one kind, equal at `level` and at no tighter level for all
/// of them.
#[derive(Clone, Debug, PartialEq)]
pub struct ExactSet {
    pub level: Level,
    /// Indexes into `defs`, in address order.
    pub members: Vec<usize>,
}

/// For each definition, its whole size: its own items and those of everything inside it.
pub fn whole_sizes(defs: &[Def]) -> Vec<u64> {
    Wholes::of(defs).size
}

/// For each definition, whether it is mostly values (design 6.2).
pub fn mostly_values(defs: &[Def], params: &Params) -> Vec<bool> {
    let w = Wholes::of(defs);
    (0..defs.len())
        .map(|i| w.mostly_values(i, params.values_share))
        .collect()
}

/// The exact sets of `defs` with the levels cut at `loosest`; at `Alike`, as at `Values`.
/// Ordered by first member.
pub fn exact_sets(defs: &[Def], loosest: Level, params: &Params) -> Vec<ExactSet> {
    sets(defs, &Wholes::of(defs), loosest, params)
}

/// What two definitions of one kind must share to be in one set.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Tree(Hash),
    Names(u32),
    Frames(u32),
}

pub(crate) fn sets(defs: &[Def], w: &Wholes, loosest: Level, params: &Params) -> Vec<ExactSet> {
    let mut by_key: BTreeMap<(&str, Key), Vec<usize>> = BTreeMap::new();
    for (i, d) in defs.iter().enumerate() {
        if d.kind == "module" {
            continue;
        }
        let key = match loosest {
            Level::Identical => Key::Tree(d.tree),
            Level::Names => Key::Names(w.names[i]),
            // Data of one shape is not a copy: mostly values stops at names.
            Level::Values | Level::Alike if w.mostly_values(i, params.values_share) => {
                Key::Names(w.names[i])
            }
            Level::Values | Level::Alike => Key::Frames(w.frames[i]),
        };
        by_key.entry((&d.kind, key)).or_default().push(i);
    }
    // A set is taken whole (design 13, item 5): equal definitions can differ by an item
    // (an empty string has one fewer than a full one), so the floor is on the largest.
    let mut out: Vec<ExactSet> = by_key
        .into_values()
        .filter(|v| v.len() >= 2 && v.iter().any(|&i| w.size[i] >= params.min_size))
        .map(|mut members| {
            members.sort_by(|&a, &b| by_address(defs, a, b));
            let all = |same: &dyn Fn(usize) -> bool| members.iter().all(|&m| same(m));
            let first = members[0];
            let level = if all(&|m| defs[m].tree == defs[first].tree) {
                Level::Identical
            } else if all(&|m| w.names[m] == w.names[first]) {
                Level::Names
            } else {
                Level::Values
            };
            ExactSet { level, members }
        })
        .collect();
    out.sort_by(|a, b| by_address(defs, a.members[0], b.members[0]));
    out
}
