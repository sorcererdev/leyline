//! The lines between definitions, from the table of every name alone: each settled use
//! of one definition by another, counted by the kind of the name, and the names that
//! were not followed.

use std::collections::BTreeMap;

use super::graph::{DefId, without_ordinal};
use super::kinds::Kind;
use super::places::{Places, Settled};

/// How many names of one definition stand behind a line, by kind.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub call: u32,
    pub inherits: u32,
    pub other: u32,
    pub import: u32,
}

impl Counts {
    /// The settled uses: calls, bases and other uses. An import is not one.
    pub fn uses(&self) -> u32 {
        self.call + self.inherits + self.other
    }

    fn add(&mut self, kind: Kind) {
        match kind {
            Kind::Import => self.import += 1,
            Kind::Call => self.call += 1,
            Kind::Inherits => self.inherits += 1,
            Kind::Other => self.other += 1,
        }
    }
}

/// What one definition's names say about another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub from: DefId,
    pub to: DefId,
    pub counts: Counts,
    /// Names of `from` that reach `to` only because they name its container.
    pub implied: u32,
}

/// The lines of a table.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lines {
    /// By `from`, then `to`; one for each pair.
    pub lines: Vec<Line>,
    /// For each definition with any, by id: how many of its names were not followed.
    pub unfollowed: Vec<(DefId, u32)>,
}

/// The lines of `places`: one for each pair of definitions that a name of the first
/// is settled to the second, or binds, with the names counted by kind. A definition
/// is never joined to itself, nor to another part of itself.
pub fn lines(places: &Places) -> Lines {
    let mut pairs: BTreeMap<(DefId, DefId), (Counts, u32)> = BTreeMap::new();
    let mut unfollowed: BTreeMap<DefId, u32> = BTreeMap::new();
    for name in &places.names {
        let from = name.def;
        match &name.what {
            Settled::Defs(ids) => {
                for &to in ids {
                    if same_definition(places, from, to) {
                        continue;
                    }
                    let entry = pairs.entry((from, to)).or_default();
                    let target = &places.defs[to as usize];
                    if target.implied && target.container.is_some_and(|c| ids.contains(&c)) {
                        entry.1 += 1;
                    } else {
                        entry.0.add(name.kind);
                    }
                }
            }
            Settled::Binds => {
                for &to in &name.bound {
                    if !same_definition(places, from, to) {
                        pairs.entry((from, to)).or_default().0.add(Kind::Import);
                    }
                }
            }
            Settled::Unresolved | Settled::TurnedAway(_) | Settled::NoDefinitionRead => {
                *unfollowed.entry(from).or_default() += 1;
            }
            Settled::Local
            | Settled::Outside { .. }
            | Settled::OnNoName
            | Settled::FileNotCovered => {}
        }
    }
    Lines {
        lines: pairs
            .into_iter()
            .map(|((from, to), (counts, implied))| Line {
                from,
                to,
                counts,
                implied,
            })
            .collect(),
        unfollowed: unfollowed.into_iter().collect(),
    }
}

/// Whether `a` and `b` are one definition, or two parts of one.
fn same_definition(places: &Places, a: DefId, b: DefId) -> bool {
    a == b
        || without_ordinal(&places.defs[a as usize].address)
            == without_ordinal(&places.defs[b as usize].address)
}
