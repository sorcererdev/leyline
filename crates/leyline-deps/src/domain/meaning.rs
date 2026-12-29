//! The `meaning` hash of every definition of a tree (design 8.5): its `shape` text with
//! each name written by what it refers to, a reference to a definition being written as
//! that definition's `meaning`.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use petgraph::algo::tarjan_scc;
use petgraph::graph::{DiGraph, NodeIndex};
use sorcerer_leyline_lang::budget::OverBudget;
use sorcerer_leyline_lang::domain::address::parse_address;
use sorcerer_leyline_lang::domain::hash::Hash;
use sorcerer_leyline_lang::domain::names::Written;
use sorcerer_leyline_lang::domain::renames::Renames;

use super::graph::{DefId, Graph, TreeFile, Use};

/// The version of the `meaning` hash, in its header.
pub const MEANING_VERSION: u32 = 1;

/// How a module among a reference's targets is written: the same for every module, in
/// place of its `meaning`. A module is a namespace: its members are resolved where they
/// are used, and its top-level code is reported for the module itself (design 8.4).
const MODULE: &str = "m";

/// One hash per definition, index for index with `graph.defs`. `binds` must be the kinds
/// `graph` was built under: the nodes of those kinds are left out of every `meaning`
/// text, and the names in them ([`Use::Binds`]) with them, so that an import statement
/// says nothing a use of the name it binds does not (design 8.4, 8.5). Under `renames`,
/// a leaf written as text (`Use::Text`, `Use::Unresolved`) whose text is a key or a
/// value of `renames.names` is written as the representative of its class (see
/// [`representatives`]), so that a chain or a swap of renames writes one name alike at
/// both ends of a diff (design 8.7).
///
/// `files` must be the files `graph` was built from, in the same order
/// ([`GraphDef::file`](crate::GraphDef::file) indexes them); this panics when their
/// number or paths say otherwise.
///
/// A reference to a module (a file's definition 0) is written as one fixed string, the
/// same for every module, and not as its `meaning` (design 8.4): the module's top-level
/// code is reported for the module itself and not for the definitions that mention it.
///
/// A definition is hashed after every definition other than a module it refers to
/// outside its strongly connected component, the components being taken without the
/// references to modules, so that a module is never a fellow member of another
/// definition. The members of a component of more than one definition, or of one that
/// refers to itself, are hashed with references to fellow members written as a
/// placeholder; their `meaning` is the hash of the component's distinct such hashes, in
/// order, and the rank of the member's own among them. A module that refers to itself
/// (one that imports itself) is hashed so, as a component of one member: its reference
/// to itself is still written as the fixed string of a module, and only the form of
/// its own `meaning` differs from that of a module that does not, harmlessly.
pub fn meanings(
    files: &[TreeFile],
    graph: &Graph,
    binds: &[String],
    renames: Option<&Renames>,
) -> Result<Vec<Hash>, OverBudget> {
    check_files(files, graph);
    let mut edges = DiGraph::<(), ()>::with_capacity(graph.defs.len(), 0);
    for _ in &graph.defs {
        edges.add_node(());
    }
    // A reference to a module writes none of its `meaning`, so it orders nothing and puts
    // the module in no component with the definition that mentions it.
    for (d, targets) in graph.uses.iter().enumerate() {
        for &t in targets
            .iter()
            .filter(|&&t| graph.defs[t as usize].index != 0)
        {
            edges.add_edge(NodeIndex::new(d), NodeIndex::new(t as usize), ());
        }
    }
    let classes = renames
        .filter(|r| !r.names.is_empty())
        .map(|r| representatives(&r.names));
    let classes = classes.as_ref();
    let mut meaning: Vec<Option<Hash>> = vec![None; graph.defs.len()];
    // Each component comes after every component its members refer to.
    for component in tarjan_scc(&edges) {
        let members: BTreeSet<DefId> = component.iter().map(|n| n.index() as DefId).collect();
        let first = *members.first().expect("a component has a member");
        let recursive = members.len() > 1 || graph.uses[first as usize].contains(&first);
        if !recursive {
            let hash = text(
                files,
                graph,
                first,
                &BTreeSet::new(),
                &meaning,
                binds,
                classes,
            )?;
            meaning[first as usize] = Some(hash);
            continue;
        }
        let mut local = Vec::with_capacity(members.len());
        for &d in &members {
            local.push((
                d,
                text(files, graph, d, &members, &meaning, binds, classes)?,
            ));
        }
        let distinct: Vec<Hash> = local
            .iter()
            .map(|&(_, h)| h)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let mut hasher = blake3::Hasher::new();
        // The tag is mixed into hashes and keeps the engine's first name, so that no hash moves.
        hasher.update(b"montjoie\0meaning-component\0");
        for h in &distinct {
            hasher.update(&h.0);
        }
        let component = hasher.finalize();
        for (d, h) in local {
            let position = distinct
                .binary_search(&h)
                .expect("among the distinct hashes");
            let mut hasher = blake3::Hasher::new();
            // The tag is mixed into hashes and keeps the engine's first name, so that no
            // hash moves.
            hasher.update(b"montjoie\0meaning-member\0");
            hasher.update(component.as_bytes());
            hasher.update(position.to_string().as_bytes());
            meaning[d as usize] = Some(hasher.finalize().into());
        }
    }
    Ok(meaning
        .into_iter()
        .map(|h| h.expect("every definition is in a component"))
        .collect())
}

/// Panics unless `files` are, by number and path, those `graph` was built from.
fn check_files(files: &[TreeFile], graph: &Graph) {
    let modules = graph.defs.iter().filter(|d| d.index == 0).count();
    assert_eq!(
        modules,
        files.len(),
        "meanings takes the files the graph was built from"
    );
    for def in graph.defs.iter().filter(|d| d.index == 0) {
        let path = files.get(def.file as usize).map(|f| f.path);
        assert_eq!(
            path,
            Some(parse_address(&def.address).0),
            "meanings takes the files the graph was built from"
        );
    }
}

/// The hash of definition `d` with each of its names written by what it is, a reference
/// to a member of `fellow` as a placeholder and to any other definition as its
/// `meaning`, which `meaning` already holds. The nodes of the kinds in `binds` are left
/// out, and so the names in them are neither written nor in the trailer.
fn text(
    files: &[TreeFile],
    graph: &Graph,
    d: DefId,
    fellow: &BTreeSet<DefId>,
    meaning: &[Option<Hash>],
    binds: &[String],
    classes: Option<&BTreeMap<String, String>>,
) -> Result<Hash, OverBudget> {
    let def = &graph.defs[d as usize];
    let names = &graph.names[d as usize];
    let parsed = files[def.file as usize].parsed;
    let source = parsed.source();
    let mut written = names.written.iter().filter(|(_, u)| *u != Use::Binds);
    let mut write = |range: Range<usize>| -> Written {
        let (at, u) = written
            .next()
            .expect("the walk writes the names the graph has, once each");
        assert_eq!(*at, range, "the walk writes the names in the graph's order");
        match form(u, graph, fellow, meaning) {
            Some(s) => Written::Mark(s),
            None => as_text(&source[range], classes),
        }
    };
    let trailer: Vec<String> = names
        .hidden
        .iter()
        .filter(|u| **u != Use::Binds)
        .map(|u| form(u, graph, fellow, meaning).unwrap_or_else(|| "t".to_string()))
        .collect();
    let hash = parsed.meaning_hash(
        def.index as usize,
        MEANING_VERSION,
        binds,
        &mut write,
        &trailer,
    )?;
    assert!(
        written.next().is_none(),
        "the walk writes every name the graph has outside the nodes that bind"
    );
    Ok(hash.expect("a definition of the graph is one of its file"))
}

/// How a name that is not written as its text is written; `None` for one that is. A
/// reference writes its targets sorted, not in address order: a module as [`MODULE`], a
/// fellow member of `fellow` as a placeholder, any other definition as its `meaning`. A
/// name that binds is never written.
fn form(
    u: &Use,
    graph: &Graph,
    fellow: &BTreeSet<DefId>,
    meaning: &[Option<Hash>],
) -> Option<String> {
    Some(match u {
        Use::Binds => unreachable!("a name that binds is left out of the meaning"),
        Use::Local(n) => format!("l{n}"),
        Use::Outside(s) => format!("o{s}"),
        Use::Defs(targets) => {
            // In the order of their own bytes, so that no address decides: a rename or a
            // move of one target would otherwise change its users.
            let mut targets: Vec<String> = targets
                .iter()
                .map(|t| {
                    if graph.defs[*t as usize].index == 0 {
                        MODULE.to_string()
                    } else if fellow.contains(t) {
                        "s".to_string()
                    } else {
                        meaning[*t as usize]
                            .expect("a target outside the component is hashed first")
                            .to_hex()
                    }
                })
                .collect();
            targets.sort();
            format!("d{}", targets.join(","))
        }
        Use::Text | Use::Unresolved => return None,
    })
}

/// A name written as its text: as the representative of its class when `classes`
/// gives one other than itself.
fn as_text(text: &[u8], classes: Option<&BTreeMap<String, String>>) -> Written {
    let replacement = classes
        .zip(std::str::from_utf8(text).ok())
        .and_then(|(c, text)| c.get(text).filter(|to| to.as_str() != text));
    match replacement {
        Some(to) => Written::As(to.clone()),
        None => Written::Keep,
    }
}

/// Each name that is a key or a value of `names`, and the representative of its class:
/// the smallest name, in byte order, of its connected class in the undirected graph
/// whose edges are the pairs of `names`. A chain `f`→`f2`→`f3` is one class, and so is
/// a swap `f`→`h`, `h`→`f`; each is written as `f` at both ends, where applying the map
/// once would write `f2` at one end and `f3` at the other.
fn representatives(names: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut parent: BTreeMap<&str, &str> = BTreeMap::new();
    fn root<'n>(parent: &BTreeMap<&'n str, &'n str>, mut name: &'n str) -> &'n str {
        while let Some(&up) = parent.get(name).filter(|&&up| up != name) {
            name = up;
        }
        name
    }
    for (from, to) in names {
        for n in [from.as_str(), to.as_str()] {
            parent.entry(n).or_insert(n);
        }
        let (x, y) = (root(&parent, from), root(&parent, to));
        // The lesser root becomes the root of both, so a root is its class's smallest.
        let (low, high) = (x.min(y), x.max(y));
        parent.insert(high, low);
    }
    parent
        .keys()
        .map(|&n| (n.to_string(), root(&parent, n).to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use petgraph::algo::tarjan_scc;
    use petgraph::graph::{DiGraph, NodeIndex};

    /// The components, by node index, of the graph of `n` nodes with these edges.
    fn components(n: usize, edges: &[(usize, usize)]) -> Vec<Vec<usize>> {
        let mut g = DiGraph::<(), ()>::new();
        for _ in 0..n {
            g.add_node(());
        }
        for &(a, b) in edges {
            g.add_edge(NodeIndex::new(a), NodeIndex::new(b), ());
        }
        tarjan_scc(&g)
            .into_iter()
            .map(|c| {
                let mut c: Vec<usize> = c.into_iter().map(|n| n.index()).collect();
                c.sort();
                c
            })
            .collect()
    }

    /// Where component of `node` is in `order`.
    fn rank(order: &[Vec<usize>], node: usize) -> usize {
        order
            .iter()
            .position(|c| c.contains(&node))
            .expect("a node")
    }

    #[test]
    fn a_component_comes_after_those_it_points_to() {
        // A chain in both directions of node order, a cycle in the middle, and a
        // diamond: every edge's target comes no later than its source.
        let cases: [(usize, &[(usize, usize)]); 4] = [
            (3, &[(0, 1), (1, 2)]),
            (3, &[(2, 1), (1, 0)]),
            (5, &[(4, 1), (1, 2), (2, 3), (3, 1), (3, 0)]),
            (4, &[(0, 1), (0, 2), (1, 3), (2, 3)]),
        ];
        for (n, edges) in cases {
            let order = components(n, edges);
            for &(a, b) in edges {
                assert!(rank(&order, b) <= rank(&order, a), "{edges:?}: {order:?}");
            }
        }
        assert_eq!(
            components(5, &[(4, 1), (1, 2), (2, 3), (3, 1), (3, 0)]),
            [vec![0], vec![1, 2, 3], vec![4]]
        );
    }
}
