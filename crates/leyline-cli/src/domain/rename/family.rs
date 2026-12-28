//! The family of a method (structural rename design, decision 3): the methods renamed
//! with it, found by following the index's relations in both directions, and the
//! refusals of a family that reaches outside the repository or cannot be worked out.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use sorcerer_leyline_deps::domain::graph::{DefId, Use};
use sorcerer_leyline_deps::domain::lists::without_ordinals;
use sorcerer_leyline_deps::domain::positions::{Place, What};
use sorcerer_leyline_lang::budget::OverBudget;
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::members::container;
use sorcerer_leyline_lang::domain::parsed::ParsedFile;

use crate::domain::rename::edits::{Refusal, Tree};

/// `place`'s path and, when the engine reads its file, its line, from 1.
fn line_of(tree: &Tree, place: &Place) -> (String, Option<u32>) {
    let file = tree.deps.files.iter().position(|(p, _)| *p == place.path);
    let line = file.map(|f| {
        let source = tree.parsed[f].source();
        let before = &source[..place.range.start.min(source.len())];
        before.iter().filter(|&&b| b == b'\n').count() as u32 + 1
    });
    (place.path.clone(), line)
}

/// An element of the list of bases a class names: its range, and the range of the name
/// it designates when it designates one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Base {
    pub(crate) range: Range<usize>,
    pub(crate) name: Option<Range<usize>>,
}

/// The bases every class of `file` names, by start, as the language's `query` captures
/// them: each `base` that is not also a `not_base`, with the `name` inside it; the three
/// from one run of the query over the file.
pub(crate) fn bases_of(file: &ParsedFile, query: &str) -> Result<Vec<Base>, OverBudget> {
    let mut found = file
        .captures(query, &["base", "name", "not_base"])?
        .into_iter();
    let (bases, names, not_bases) = (
        found.next().unwrap_or_default(),
        found.next().unwrap_or_default(),
        found.next().unwrap_or_default(),
    );
    Ok(bases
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
pub(crate) fn family(tree: &Tree, target: &[DefId]) -> Result<Vec<DefId>, Refusal> {
    if !target.iter().any(|&d| {
        let (file, index) = tree.at(d);
        tree.is_method(file, index)
    }) {
        return Ok(Vec::new());
    }
    if tree.config.bases.is_none() {
        return Err(Refusal::NoBases {
            address: address_of(tree, target[0]),
            language: tree.language.name.to_string(),
        });
    }
    let (defined_at, by_address) = own_names(tree);
    let members = members_of(tree, target, &defined_at, &by_address)?;
    bases_are_known(tree, &defined_at, &members)?;
    let mut members: Vec<DefId> = members.into_iter().collect();
    members.sort_by_key(|&d| (address_of(tree, d), d));
    Ok(members)
}

/// The address, without ordinals, of the definition `d` of the graph.
fn address_of(tree: &Tree, d: DefId) -> String {
    without_ordinals(&tree.deps.graph.defs[d as usize].address)
}

/// The definitions at each place of a definition's own name.
type DefinedAt = BTreeMap<Place, Vec<DefId>>;

/// Where the definitions of the graph are, by place and by address.
fn own_names(tree: &Tree) -> (DefinedAt, BTreeMap<String, Vec<DefId>>) {
    // Each place of a definition's own name, with the definitions that have it; and the
    // definitions of each address.
    let mut defined_at: DefinedAt = BTreeMap::new();
    let mut by_address: BTreeMap<String, Vec<DefId>> = BTreeMap::new();
    for d in 0..tree.deps.graph.defs.len() as DefId {
        for place in places(tree, d) {
            defined_at.entry(place).or_default().push(d);
        }
        by_address.entry(address_of(tree, d)).or_default().push(d);
    }
    (defined_at, by_address)
}

/// The members of the family: `target` and all it is related to, each with its address.
fn members_of(
    tree: &Tree,
    target: &[DefId],
    defined_at: &DefinedAt,
    by_address: &BTreeMap<String, Vec<DefId>>,
) -> Result<BTreeSet<DefId>, Refusal> {
    let mut members: BTreeSet<DefId> = BTreeSet::new();
    let mut queue: Vec<DefId> = Vec::new();
    let join = |d: DefId, members: &mut BTreeSet<DefId>, queue: &mut Vec<DefId>| {
        for &same in &by_address[&address_of(tree, d)] {
            if members.insert(same) {
                queue.push(same);
            }
        }
    };
    for &d in target {
        join(d, &mut members, &mut queue);
    }
    while let Some(d) = queue.pop() {
        for n in related_to(tree, defined_at, d)? {
            join(n, &mut members, &mut queue);
        }
    }
    Ok(members)
}

/// The definitions related to `d`, in the order read, or why the family cannot be had.
fn related_to(tree: &Tree, defined_at: &DefinedAt, d: DefId) -> Result<Vec<DefId>, Refusal> {
    let own: BTreeSet<Place> = places(tree, d).into_iter().collect();
    // Whether a symbol related to `d` has no place, and the places of those related to
    // it where the graph has no definition: either refuses, once every relation of
    // `d` has been read.
    let mut no_place = false;
    let mut unplaced: BTreeSet<(String, Option<u32>)> = BTreeSet::new();
    let mut related = Vec::new();
    // The definitions at `related`, the places of a symbol related to `d`; whether
    // it has none; and those of its places where the graph has no definition.
    let reached = |related: &[Place]| {
        let mut found: Vec<DefId> = Vec::new();
        let mut missing = Vec::new();
        for place in related {
            match defined_at.get(place) {
                Some(defs) => found.extend(defs),
                None => missing.push(line_of(tree, place)),
            }
        }
        (found, related.is_empty(), missing)
    };
    let refused = |unplaced: BTreeSet<(String, Option<u32>)>| Refusal::Unplaced {
        member: address_of(tree, d),
        at: unplaced.into_iter().collect(),
    };
    for relation in &tree.positions.implements {
        let mine = |places: &[Place]| places.iter().any(|p| own.contains(p));
        let mut got = Vec::new();
        if mine(&relation.from) {
            match &relation.to {
                // A relation read before this one refuses first, as it always did.
                What::Outside(_) if no_place || !unplaced.is_empty() => {
                    return Err(refused(unplaced));
                }
                What::Outside(symbol) => {
                    return Err(Refusal::Outside {
                        member: address_of(tree, d),
                        symbol: symbol.clone(),
                    });
                }
                What::Defined(to) => got.push(reached(to)),
                // A local or a module is nothing a method implements: what the
                // member implements cannot be worked out. `positions` drops such a
                // relation today; this guards a change that would keep it.
                What::Local(_) | What::Module { .. } => got.push((Vec::new(), true, Vec::new())),
            }
        }
        if let What::Defined(to) = &relation.to
            && mine(to)
        {
            got.push(reached(&relation.from));
        }
        for (found, none, missing) in got {
            no_place |= none;
            unplaced.extend(missing);
            related.extend(found);
        }
    }
    if no_place || !unplaced.is_empty() {
        return Err(refused(unplaced));
    }
    Ok(related)
}

/// Refuses the family when a class above a member names a base that is not known.
fn bases_are_known(
    tree: &Tree,
    defined_at: &DefinedAt,
    members: &BTreeSet<DefId>,
) -> Result<(), Refusal> {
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
        for above in known_bases(tree, defined_at, file, class, &address_of(tree, member))? {
            let (f, index) = tree.at(above);
            classes.push((f, index, member));
        }
    }
    Ok(())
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
