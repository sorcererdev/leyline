//! The family of a method (structural rename design, decision 3): the methods renamed
//! with it, found by following the index's relations in both directions, and the
//! refusals of a family that reaches outside the repository or cannot be worked out.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use sorcerer_leyline_deps::{DefId, Place, What, without_ordinals};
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
/// member where the graph has no definition; a class that holds a member names a base
/// that is not settled; the language gives no way to read a class's bases.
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
    let classes: BTreeSet<(usize, usize, DefId)> = members
        .iter()
        .filter_map(|&d| {
            let (file, index) = tree.at(d);
            container(&tree.parsed[file].defs().defs, index)
                .filter(|&c| c > 0)
                .map(|c| (file, c, d))
        })
        .collect();
    let mut checked = BTreeSet::new();
    for (file, class, member) in classes {
        if checked.insert((file, class)) {
            settled(tree, file, class, &address_of(member))?;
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

/// Refuses the family of `member` unless every base the class at `class` of the file
/// `file` names is settled: the name it designates is, in the index, a symbol of the
/// repository or one outside it, and the index has the class implement that symbol. A
/// class that names no base has nothing to settle.
fn settled(tree: &Tree, file: usize, class: usize, member: &str) -> Result<(), Refusal> {
    let parsed = &tree.parsed[file];
    let path = &tree.deps.files[file].0;
    let class_places: BTreeSet<Place> = parsed
        .own_name_ranges(class)
        .unwrap_or_default()
        .into_iter()
        .map(|range| Place {
            path: path.clone(),
            range,
        })
        .collect();
    let names = tree
        .positions
        .files
        .iter()
        .find(|f| f.path == *path)
        .map_or(&[][..], |f| &f.names[..]);
    for base in tree.bases[file]
        .iter()
        .filter(|b| parsed.owner_of(b.range.start) == Some(class))
    {
        let known =
            base.name.as_ref().is_some_and(|name| {
                names.iter().filter(|n| n.range == *name).any(|n| {
                    matches!(n.what, What::Defined(_) | What::Outside(_))
                        && tree.positions.implements.iter().any(|i| {
                            i.to == n.what && i.from.iter().any(|p| class_places.contains(p))
                        })
                })
            });
        if !known {
            let text = parsed.source().get(base.range.clone()).unwrap_or_default();
            return Err(Refusal::Unsettled {
                class: without_ordinals(&address(path, &parsed.defs().defs[class].name)),
                base: String::from_utf8_lossy(text).into_owned(),
                member: member.to_string(),
            });
        }
    }
    Ok(())
}
