//! The families listed, their lines repeated, the two sections and the order (design
//! 6.3 to 6.6, and 13).

use std::collections::BTreeMap;

use crate::domain::alike;
use crate::domain::def::{Def, Level, Wholes, by_address};
use crate::domain::exact::{ExactSet, sets};
use crate::domain::params::Params;

/// A definition of a family.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// An index into `defs`.
    pub def: usize,
    /// In an alike family, for a member whose exact set has another member in the
    /// family: the set's number within the family, from 1, and its level.
    pub exact: Option<(u32, Level)>,
}

/// Two or more definitions that are copies of one another.
#[derive(Clone, Debug, PartialEq)]
pub struct Family {
    pub level: Level,
    /// For an alike family, the lowest score between two of its units.
    pub likeness: Option<f64>,
    /// In address order.
    pub members: Vec<Member>,
    /// The lines of its members that count less the longest of them: those with no
    /// definition around them in another family, and for each other family around some
    /// of them, those inside the one member of it that holds the most (design 13, item 3).
    pub lines_repeated: u64,
}

/// The families under one heading.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub families: Vec<Family>,
    /// The members of all its families.
    pub definitions: usize,
    pub lines_repeated: u64,
}

impl Section {
    pub fn of(families: Vec<Family>) -> Section {
        Section {
            definitions: families.iter().map(|f| f.members.len()).sum(),
            lines_repeated: families.iter().map(|f| f.lines_repeated).sum(),
            families,
        }
    }
}

/// The families of code, and those whose every member is test code.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub code: Section,
    pub tests: Section,
}

/// The families of `defs` with the levels cut at `loosest`, in report order: by lines
/// repeated, largest first, then by first address.
pub fn report(defs: &[Def], loosest: Level, params: &Params) -> Report {
    let w = Wholes::of(defs);
    let exact = sets(defs, &w, loosest, params);
    let alike = if loosest == Level::Alike {
        alike::groups(defs, &w, params)
    } else {
        Vec::new()
    };

    let mut in_alike: Vec<bool> = vec![false; defs.len()];
    for g in &alike {
        for &m in &g.members {
            in_alike[m] = true;
        }
    }
    // The set of each definition in an exact set.
    let mut set_of: Vec<Option<usize>> = vec![None; defs.len()];
    for (s, set) in exact.iter().enumerate() {
        for &m in &set.members {
            set_of[m] = Some(s);
        }
    }

    let mut families: Vec<Family> = Vec::new();
    for g in &alike {
        families.push(alike_family(g, &set_of, &exact));
    }
    // An exact set inside an alike family is listed there, marked.
    for set in exact
        .iter()
        .filter(|s| !s.members.iter().all(|&m| in_alike[m]))
    {
        families.push(exact_family(set));
    }

    // Families inside families (design 13, item 3). A member's cover is the nearest
    // definition around it, at any depth, that is a member of another family. A family
    // around others says that its members are copies, and so that the things inside them,
    // one in each, are copies; it says nothing of two things inside one member.
    let mut family_of: Vec<Vec<usize>> = vec![Vec::new(); defs.len()];
    for (f, family) in families.iter().enumerate() {
        for m in &family.members {
            family_of[m.def].push(f);
        }
    }
    // The other family of a definition, the first when there were more than one.
    let other = |f: usize, c: usize| family_of[c].iter().copied().find(|&g| g != f);
    let mut listed: Vec<Family> = Vec::new();
    for (f, mut family) in families.into_iter().enumerate() {
        let count = counted_members(defs, &w, f, &family, &other);
        if count.len() < 2 {
            continue;
        }
        let lines: Vec<u64> = count.iter().map(|&m| u64::from(defs[m].lines)).collect();
        let longest = lines.iter().copied().max().unwrap_or(0);
        family.lines_repeated = lines.iter().sum::<u64>() - longest;
        listed.push(family);
    }

    listed.sort_by(|a, b| {
        b.lines_repeated
            .cmp(&a.lines_repeated)
            .then_with(|| by_address(defs, a.members[0].def, b.members[0].def))
    });
    let (tests, code): (Vec<Family>, Vec<Family>) = listed
        .into_iter()
        .partition(|f| f.members.iter().all(|m| defs[m.def].test));
    Report {
        code: Section::of(code),
        tests: Section::of(tests),
    }
}

/// The family of an alike group, its members marked with the exact sets that repeat in it.
fn alike_family(g: &alike::Group, set_of: &[Option<usize>], exact: &[ExactSet]) -> Family {
    let mut in_family: BTreeMap<usize, usize> = BTreeMap::new();
    for s in g.members.iter().filter_map(|&m| set_of[m]) {
        *in_family.entry(s).or_default() += 1;
    }
    // Numbered in the order of their first members.
    let mut numbers: BTreeMap<usize, u32> = BTreeMap::new();
    let members = g
        .members
        .iter()
        .map(|&m| {
            let set = set_of[m].filter(|s| in_family[s] >= 2);
            let exact = set.map(|s| {
                let next = numbers.len() as u32 + 1;
                (*numbers.entry(s).or_insert(next), exact[s].level)
            });
            Member { def: m, exact }
        })
        .collect();
    Family {
        level: Level::Alike,
        likeness: Some(g.likeness),
        members,
        lines_repeated: 0,
    }
}

/// The family of an exact set, its members unmarked.
fn exact_family(set: &ExactSet) -> Family {
    Family {
        level: set.level,
        likeness: None,
        members: set
            .members
            .iter()
            .map(|&m| Member {
                def: m,
                exact: None,
            })
            .collect(),
        lines_repeated: 0,
    }
}

/// The members of `family` that count: those with no cover, and for each other family,
/// those under the one cover that holds the most of them, on a tie the cover whose
/// address comes first. `other` is the other family of a definition.
fn counted_members(
    defs: &[Def],
    w: &Wholes,
    f: usize,
    family: &Family,
    other: &impl Fn(usize, usize) -> Option<usize>,
) -> Vec<usize> {
    let mut count: Vec<usize> = Vec::new();
    let mut under: BTreeMap<usize, BTreeMap<usize, Vec<usize>>> = BTreeMap::new();
    for m in &family.members {
        let cover = w
            .containers(m.def)
            .find_map(|c| other(f, c).map(|g| (g, c)));
        match cover {
            None => count.push(m.def),
            Some((g, c)) => under
                .entry(g)
                .or_default()
                .entry(c)
                .or_default()
                .push(m.def),
        }
    }
    for covers in under.into_values() {
        let most = covers
            .into_iter()
            .max_by(|(a, x), (b, y)| x.len().cmp(&y.len()).then_with(|| by_address(defs, *b, *a)))
            .map(|(_, members)| members)
            .unwrap_or_default();
        count.extend(most);
    }
    count
}
