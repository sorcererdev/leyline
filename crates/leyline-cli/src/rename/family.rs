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
/// member where the graph has no definition; a class that holds a member, or a class of
/// the repository its bases are settled on, names a base that is not known; the language
/// gives no way to read a class's bases.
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
                    // A local or a module is nothing a method implements: what the
                    // member implements cannot be worked out.
                    What::Local(_) | What::Module { .. } => {
                        return Err(Refusal::Unplaced {
                            member: address_of(d),
                        });
                    }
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
    // Each class that holds a member, then every class of the repository its bases are
    // settled on, level by level, each with the member it stands above.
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
        for above in known_bases(tree, &defined_at, file, class, &address_of(member))? {
            let (f, index) = tree.at(above);
            classes.push((f, index, member));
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

/// The address, without ordinals, of the definition at `index` of the file `file`.
fn class_address(tree: &Tree, file: usize, index: usize) -> String {
    let name = &tree.parsed[file].defs().defs[index].name;
    without_ordinals(&address(&tree.deps.files[file].0, name))
}

/// What a name is settled on, for the bases of a class.
enum On {
    /// Definitions of the repository, in the graph's order.
    Defs(Vec<DefId>),
    /// A symbol outside the repository.
    Outside,
    /// Nothing the engine can name.
    Nothing,
}

/// What the name at `range` of the file `file` is settled on: by the engine's graph,
/// the name at that range among the names, written or hidden, of the tree's
/// definitions; only where the graph holds no name there, by the index's occurrence at
/// it, whose places are taken to the definitions at them (`defined_at`).
fn settled_on(
    tree: &Tree,
    defined_at: &BTreeMap<Place, Vec<DefId>>,
    file: usize,
    range: &Range<usize>,
) -> On {
    let graph = &tree.deps.graph;
    for (def, names) in graph.defs.iter().zip(&graph.names) {
        if def.file as usize != file {
            continue;
        }
        let written = names.written.iter().map(|(r, u)| (r, u));
        let mut all = written.chain(names.hidden_at.iter().zip(&names.hidden));
        if let Some((_, u)) = all.find(|(r, _)| *r == range) {
            return match u {
                Use::Defs(ids) => On::Defs(ids.clone()),
                Use::Outside(_) => On::Outside,
                _ => On::Nothing,
            };
        }
    }
    let path = &tree.deps.files[file].0;
    let Some(name) = tree
        .positions
        .files
        .iter()
        .filter(|f| f.path == *path)
        .flat_map(|f| &f.names)
        .find(|n| n.range == *range)
    else {
        return On::Nothing;
    };
    match &name.what {
        What::Outside(_) => On::Outside,
        What::Defined(places) if !places.is_empty() => {
            let mut ids = Vec::new();
            for place in places {
                match defined_at.get(place) {
                    Some(found) => ids.extend(found),
                    None => return On::Nothing,
                }
            }
            On::Defs(ids)
        }
        _ => On::Nothing,
    }
}

/// The classes of the repository the bases of the class at `class` of the file `file`
/// are settled on; or the refusal of the family of `member` when a base is not known.
/// A base is known when the name it designates ([`settled_on`]) is settled outside the
/// repository, or on definitions every one of which is a class of the repository, a
/// definition of a container kind by the language's data (a class's implied members,
/// which the graph lists after it, aside). A class that names no base has nothing to
/// settle.
fn known_bases(
    tree: &Tree,
    defined_at: &BTreeMap<Place, Vec<DefId>>,
    file: usize,
    class: usize,
    member: &str,
) -> Result<Vec<DefId>, Refusal> {
    let parsed = &tree.parsed[file];
    let mut above = Vec::new();
    for base in tree.bases[file]
        .iter()
        .filter(|b| parsed.owner_of(b.range.start) == Some(class))
    {
        let on = match &base.name {
            Some(name) => settled_on(tree, defined_at, file, name),
            None => On::Nothing,
        };
        let text = parsed.source().get(base.range.clone()).unwrap_or_default();
        let base_text = String::from_utf8_lossy(text).into_owned();
        match on {
            On::Outside => {}
            On::Defs(ids) => {
                let held: BTreeSet<DefId> = ids.iter().copied().collect();
                // A definition inside another of the list is an implied member.
                let outermost: Vec<DefId> = ids
                    .iter()
                    .copied()
                    .filter(|&d| !inside_any(tree, d, &held))
                    .collect();
                let no_class: Vec<DefId> = outermost
                    .iter()
                    .copied()
                    .filter(|&d| {
                        let (f, index) = tree.at(d);
                        !tree.is_container(f, index)
                    })
                    .collect();
                if outermost.is_empty() || !no_class.is_empty() {
                    let mut on: Vec<String> = no_class
                        .iter()
                        .map(|&d| without_ordinals(&tree.deps.graph.defs[d as usize].address))
                        .collect();
                    on.dedup();
                    return Err(Refusal::NoClass {
                        class: class_address(tree, file, class),
                        base: base_text,
                        on,
                        member: member.to_string(),
                    });
                }
                above.extend(outermost);
            }
            On::Nothing => {
                return Err(Refusal::Unsettled {
                    class: class_address(tree, file, class),
                    base: base_text,
                    member: member.to_string(),
                });
            }
        }
    }
    Ok(above)
}

/// Whether the definition `d` of the graph is inside one of `held`.
fn inside_any(tree: &Tree, d: DefId, held: &BTreeSet<DefId>) -> bool {
    let (file, index) = tree.at(d);
    let defs = &tree.parsed[file].defs().defs;
    let mut at = container(defs, index);
    while let Some(c) = at {
        if held.iter().any(|&h| tree.at(h) == (file, c)) {
            return true;
        }
        at = container(defs, c);
    }
    false
}
