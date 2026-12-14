//! The family of a method (structural rename design, decision 3): the methods renamed
//! with it, found by following the index's relations in both directions, and the
//! refusals of a family that reaches outside the repository or cannot be worked out.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use sorcerer_leyline_deps::{DefId, Place, Use, What, without_ordinals};
use sorcerer_leyline_lang::{OverBudget, ParsedFile, address, container};

use super::edits::{Refusal, Tree};

/// An element of the list of bases a class names: its range, and the range of the name
/// it designates when it designates one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Base {
    pub range: Range<usize>,
    pub name: Option<Range<usize>>,
}

/// The bases every class of `file` names, by start, as the language's `query` captures
/// them: each `base` that is not also a `not_base`, with the `name` inside it.
pub fn bases_of(file: &ParsedFile, query: &str) -> Result<Vec<Base>, OverBudget> {
    let not_bases = file.captured(query, "not_base")?;
    let names = file.captured(query, "name")?;
    Ok(file
        .captured(query, "base")?
        .into_iter()
        .filter(|range| !not_bases.contains(range))
        .map(|range| {
            let name = names
                .iter()
                .find(|n| range.start <= n.start && n.end <= range.end)
                .cloned();
            Base { range, name }
        })
        .collect())
}

/// The methods renamed with `target`, the definitions of the graph that share an
/// address: itself, what it implements, what implements it, and so on until nothing is
/// added, each with every definition that shares its address; sorted by address, then
/// by id. Empty when the target is no method. Or why the family cannot be had: a member
/// implements a symbol outside the repository; the index puts a symbol related to a
/// member, or a class above one, where the graph has no definition; a class that holds
/// a member, or a class of the repository it derives from, names a base that is not
/// known; the language gives no way to read a class's bases.
pub fn family(tree: &Tree, target: &[DefId]) -> Result<Vec<DefId>, Refusal> {
    if !target.iter().any(|&d| {
        let (file, index) = tree.at(d);
        tree.is_method(file, index)
    }) {
        return Ok(Vec::new());
    }
    let graph = &tree.deps.graph;
    let address_of = |d: DefId| without_ordinals(&graph.defs[d as usize].address);
    if tree.config.bases.is_none() {
        return Err(Refusal::NoBases {
            address: address_of(target[0]),
            language: tree.language.name.to_string(),
        });
    }
    // Each place of a definition's own name, with the definitions that have it; and the
    // definitions of each address.
    let mut defined_at: BTreeMap<Place, Vec<DefId>> = BTreeMap::new();
    let mut by_address: BTreeMap<String, Vec<DefId>> = BTreeMap::new();
    for d in 0..graph.defs.len() as DefId {
        for place in places(tree, d) {
            defined_at.entry(place).or_default().push(d);
        }
        by_address.entry(address_of(d)).or_default().push(d);
    }
    let mut members: BTreeSet<DefId> = BTreeSet::new();
    let mut queue: Vec<DefId> = Vec::new();
    let join = |d: DefId, members: &mut BTreeSet<DefId>, queue: &mut Vec<DefId>| {
        for &same in &by_address[&address_of(d)] {
            if members.insert(same) {
                queue.push(same);
            }
        }
    };
    for &d in target {
        join(d, &mut members, &mut queue);
    }
    while let Some(d) = queue.pop() {
        let own: BTreeSet<Place> = places(tree, d).into_iter().collect();
        // The definitions at `related`, the places of a symbol related to `d`.
        let reached = |related: &[Place]| -> Result<Vec<DefId>, Refusal> {
            let unplaced = Refusal::Unplaced {
                member: address_of(d),
            };
            if related.is_empty() {
                return Err(unplaced);
            }
            let mut found = Vec::new();
            for place in related {
                found.extend(defined_at.get(place).ok_or_else(|| unplaced.clone())?);
            }
            Ok(found)
        };
        for relation in &tree.positions.implements {
            let mine = |places: &[Place]| places.iter().any(|p| own.contains(p));
            let mut next = Vec::new();
            if mine(&relation.from) {
                match &relation.to {
                    What::Outside(symbol) => {
                        return Err(Refusal::Outside {
                            member: address_of(d),
                            symbol: symbol.clone(),
                        });
                    }
                    What::Defined(to) => next.extend(reached(to)?),
                    _ => {}
                }
            }
            if let What::Defined(to) = &relation.to
                && mine(to)
            {
                next.extend(reached(&relation.from)?);
            }
            for n in next {
                join(n, &mut members, &mut queue);
            }
        }
    }
    // Each class that holds a member, then every class of the repository it derives
    // from through the index's relations, level by level, each with the member it
    // stands above.
    let mut classes: Vec<(usize, usize, DefId)> = members
        .iter()
        .filter_map(|&d| {
            let (file, index) = tree.at(d);
            container(&tree.parsed[file].defs().defs, index)
                .filter(|&c| c > 0)
                .map(|c| (file, c, d))
        })
        .collect();
    classes.sort();
    let mut checked = BTreeSet::new();
    let mut next = 0;
    while let Some(&(file, class, member)) = classes.get(next) {
        next += 1;
        if !checked.insert((file, class)) {
            continue;
        }
        settled(tree, file, class, &address_of(member))?;
        let own = class_places(tree, file, class);
        let unplaced = || Refusal::Unplaced {
            member: class_address(tree, file, class),
        };
        for relation in &tree.positions.implements {
            if !relation.from.iter().any(|p| own.contains(p)) {
                continue;
            }
            if let What::Defined(to) = &relation.to {
                if to.is_empty() {
                    return Err(unplaced());
                }
                for place in to {
                    for &d in defined_at.get(place).ok_or_else(unplaced)? {
                        let (f, index) = tree.at(d);
                        classes.push((f, index, member));
                    }
                }
            }
        }
    }
    let mut members: Vec<DefId> = members.into_iter().collect();
    members.sort_by_key(|&d| (address_of(d), d));
    Ok(members)
}

/// The places of the own name of the definition `d` of the graph.
fn places(tree: &Tree, d: DefId) -> Vec<Place> {
    let (file, index) = tree.at(d);
    let path = &tree.deps.files[file].0;
    tree.parsed[file]
        .own_name_ranges(index)
        .unwrap_or_default()
        .into_iter()
        .map(|range| Place {
            path: path.clone(),
            range,
        })
        .collect()
}

/// The places of the own name of the definition at `index` of the file `file`.
fn class_places(tree: &Tree, file: usize, index: usize) -> BTreeSet<Place> {
    let path = &tree.deps.files[file].0;
    tree.parsed[file]
        .own_name_ranges(index)
        .unwrap_or_default()
        .into_iter()
        .map(|range| Place {
            path: path.clone(),
            range,
        })
        .collect()
}

/// The address, without ordinals, of the definition at `index` of the file `file`.
fn class_address(tree: &Tree, file: usize, index: usize) -> String {
    let name = &tree.parsed[file].defs().defs[index].name;
    without_ordinals(&address(&tree.deps.files[file].0, name))
}

/// What a name is settled on, for the bases of a class.
enum On {
    /// Definitions of the repository, at these places.
    Here(BTreeSet<Place>),
    /// A symbol outside the repository, as [`What::Outside`] holds it.
    Outside(String),
}

/// What the name at `range` of the file `file` is settled on: by the index's
/// occurrences at it, or, where the index has none, by the engine's graph.
fn settled_on(tree: &Tree, file: usize, range: &Range<usize>) -> Vec<On> {
    let path = &tree.deps.files[file].0;
    let at: Vec<&What> = tree
        .positions
        .files
        .iter()
        .filter(|f| f.path == *path)
        .flat_map(|f| &f.names)
        .filter(|n| n.range == *range)
        .map(|n| &n.what)
        .collect();
    if !at.is_empty() {
        return at
            .into_iter()
            .filter_map(|what| match what {
                What::Defined(places) => Some(On::Here(places.iter().cloned().collect())),
                What::Outside(symbol) => Some(On::Outside(symbol.clone())),
                _ => None,
            })
            .collect();
    }
    let graph = &tree.deps.graph;
    let mut on = Vec::new();
    for (def, names) in graph.defs.iter().zip(&graph.names) {
        if def.file as usize != file {
            continue;
        }
        let written = names.written.iter().map(|(r, u)| (r, u));
        for (r, u) in written.chain(names.hidden_at.iter().zip(&names.hidden)) {
            if r != range {
                continue;
            }
            match u {
                Use::Defs(ids) => on.push(On::Here(
                    ids.iter().flat_map(|&d| places(tree, d)).collect(),
                )),
                Use::Outside(symbol) => on.push(On::Outside(symbol.clone())),
                _ => {}
            }
        }
    }
    on
}

/// The last descriptor of an outside symbol: what follows its last `/`, a class's own
/// name with its suffix.
fn last_descriptor(symbol: &str) -> &str {
    symbol.rsplit('/').next().unwrap_or(symbol)
}

/// Refuses the family of `member` unless every base the class at `class` of the file
/// `file` names is known. A base is known when the name it designates is settled
/// ([`settled_on`]) on definitions of the repository and the index has the class
/// implement one of them; or settled outside the repository and the index has the class
/// implement an outside symbol of the same last descriptor; or settled outside on a
/// class the language's data says every class has. A class that names no base has
/// nothing to settle.
fn settled(tree: &Tree, file: usize, class: usize, member: &str) -> Result<(), Refusal> {
    let parsed = &tree.parsed[file];
    let own = class_places(tree, file, class);
    let relations: Vec<&What> = tree
        .positions
        .implements
        .iter()
        .filter(|i| i.from.iter().any(|p| own.contains(p)))
        .map(|i| &i.to)
        .collect();
    let every_class_has = tree.config.every_class_has.as_deref().unwrap_or_default();
    let known = |on: &On| match on {
        On::Here(places) => relations
            .iter()
            .any(|to| matches!(to, What::Defined(at) if at.iter().any(|p| places.contains(p)))),
        On::Outside(symbol) => {
            every_class_has.iter().any(|entry| {
                symbol
                    .strip_suffix(entry.as_str())
                    .is_some_and(|package| package.ends_with(' '))
            }) || relations.iter().any(|to| {
                matches!(to, What::Outside(other)
                    if last_descriptor(other) == last_descriptor(symbol))
            })
        }
    };
    for base in tree.bases[file]
        .iter()
        .filter(|b| parsed.owner_of(b.range.start) == Some(class))
    {
        let is_known = base
            .name
            .as_ref()
            .is_some_and(|name| settled_on(tree, file, name).iter().any(known));
        if !is_known {
            let text = parsed.source().get(base.range.clone()).unwrap_or_default();
            return Err(Refusal::Unsettled {
                class: class_address(tree, file, class),
                base: String::from_utf8_lossy(text).into_owned(),
                member: member.to_string(),
            });
        }
    }
    Ok(())
}
