//! The reference graph of a tree: each name of each definition classified by what the
//! index says it is (design 8.3, 8.4), and the edges from each definition to the
//! definitions it refers to.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use montjoie_lang::{OverBudget, ParsedFile, address, container, own_name};

use crate::positions::{NameAt, Place, Positions, What};

/// A file of the tree, parsed.
#[derive(Clone, Copy)]
pub struct TreeFile<'a> {
    pub path: &'a str,
    pub parsed: &'a ParsedFile<'a>,
}

/// A definition of the graph: an index into [`Graph::defs`].
pub type DefId = u32;

/// A definition of a file of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphDef {
    /// The index of its file in the files given to [`graph`].
    pub file: u32,
    /// Its index among its file's definitions, the module being 0.
    pub index: u32,
    pub address: String,
}

/// What one name of a definition is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Use {
    /// Inside a node that binds names: no use, whatever the index says.
    Binds,
    /// A local, numbered from 1 by its first occurrence in the definition.
    Local(u32),
    /// A reference to definitions, in address order; a container is followed by its
    /// implied members, in address order.
    Defs(Vec<DefId>),
    /// A symbol the repository does not define: its package and descriptors.
    Outside(String),
    /// Defined in the repository, but not a definition of the tree; written as its text.
    Text,
    /// The index says nothing at it.
    Unresolved,
}

/// The names of one definition, and what each is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefNames {
    /// The names the `meaning` walk writes, in the order it writes them, by byte range.
    pub written: Vec<(Range<usize>, Use)>,
    /// The names it does not write, in source order.
    pub hidden: Vec<Use>,
    /// How many names, written or hidden, outside the nodes that bind (design 8.9): a
    /// name inside an import is never unresolved, so counting it would flatter the share
    /// resolved.
    pub names: u32,
    /// How many of them are [`Use::Unresolved`].
    pub unresolved: u32,
    /// How many of the unresolved the index said were definitions of another name.
    pub distrusted: u32,
}

/// Every definition of a tree and what each refers to. The default is the graph of a
/// tree with no file.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Graph {
    /// By path, then index in the file.
    pub defs: Vec<GraphDef>,
    /// Index for index with `defs`.
    pub names: Vec<DefNames>,
    /// The definitions each refers to, written or hidden: sorted, without duplicates. A
    /// definition that refers to itself is in its own list.
    pub uses: Vec<Vec<DefId>>,
    /// The inverse of `uses`: sorted, without duplicates.
    pub used_by: Vec<Vec<DefId>>,
    /// The outside symbols each refers to: sorted, without duplicates.
    pub outside: Vec<Vec<String>>,
    /// Occurrences on no name of a definition: those `positions` counted, and the names
    /// of `positions` in the files given whose range is no name of any definition of
    /// the file. Names of `positions` in a file not among those given are not counted.
    pub off_leaf: u32,
    /// How many names the index said were definitions of another name, and which are
    /// unresolved for it.
    pub distrusted: u32,
    /// Each definition by address.
    by_address: BTreeMap<String, DefId>,
}

/// What the language's data says the graph needs.
#[derive(Clone, Copy, Debug)]
pub struct Rules<'a> {
    /// Node kinds that bind names without using them.
    pub binds: &'a [String],
    /// Node kinds of an import alias.
    pub alias: &'a [String],
    /// Node kinds of a star import.
    pub star: &'a [String],
    /// What separates the parts of a module's name (`ModuleRule::separator`).
    pub separator: &'a str,
    /// Members a class has without defining them.
    pub implied_members: &'a [String],
}

/// The graph of `files`, by what `positions` says, in any order of `files`: the
/// definitions are ordered by path then index, and [`GraphDef::file`] says where in
/// `files` each one's file is. Paths are distinct.
///
/// Each name of each definition (`ParsedFile::names` under `binds`) is, in this order:
/// [`Use::Binds`] inside a node of a kind in `binds`; [`Use::Unresolved`] when no name
/// of `positions` has exactly its range; a local or outside as the index says; for a
/// symbol defined in the repository, the definitions whose own name is at one of its
/// places, a module at `0..0` (a file not among `files` has none), else [`Use::Text`].
/// A reference by another name is not trusted (design 8.3): a definition other than a
/// module is kept only when its own name without its ordinal is the leaf's text, or
/// when both are texts of identifier leaves inside one same node of a kind in `alias`
/// in the leaf's file (an import alias, `from a import f as g`). A leaf all of whose
/// definitions are turned away is [`Use::Unresolved`], and counted in
/// [`DefNames::distrusted`] and [`Graph::distrusted`].
/// When several names of `positions` have exactly a leaf's range, the first of them in
/// the order of `positions` (by what they are) is the one taken.
/// A reference to a container that is kept also refers to its direct members whose own
/// name is in `implied_members`. `binds`, `alias` and `implied_members` are those of
/// `rules`; its `star` and `separator` are not read.
pub fn graph(files: &[TreeFile], positions: &Positions, rules: Rules) -> Result<Graph, OverBudget> {
    let Rules {
        binds,
        alias,
        implied_members,
        ..
    } = rules;
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by_key(|&f| files[f].path);
    let mut defs = Vec::new();
    // The first definition of each file, by path.
    let mut first: BTreeMap<&str, DefId> = BTreeMap::new();
    for &f in &order {
        let file = files[f];
        first.insert(file.path, defs.len() as DefId);
        for (i, def) in file.parsed.defs().defs.iter().enumerate() {
            defs.push(GraphDef {
                file: f as u32,
                index: i as u32,
                address: address(file.path, &def.name),
            });
        }
    }
    let targets = Targets::of(files, &order, &first, &defs, implied_members);
    let mut names = Vec::with_capacity(defs.len());
    let mut off_leaf = positions.off_leaf;
    let mut distrusted = 0;
    let by_path: BTreeMap<&str, &[NameAt]> = positions
        .files
        .iter()
        .map(|p| (p.path.as_str(), p.names.as_slice()))
        .collect();
    for &f in &order {
        let file = files[f];
        let at: &[NameAt] = by_path.get(file.path).copied().unwrap_or_default();
        let source = file.parsed.source();
        let mut leaves: BTreeSet<(usize, usize)> = BTreeSet::new();
        let mut of_defs = Vec::with_capacity(file.parsed.defs().defs.len());
        for i in 0..file.parsed.defs().defs.len() {
            let leaf_names = file.parsed.names(i, binds)?.unwrap_or_default();
            leaves.extend(leaf_names.iter().map(|n| (n.range.start, n.range.end)));
            of_defs.push(leaf_names);
        }
        let aliases = alias_pairs(&file.parsed.alias_groups(alias)?, source);
        for leaf_names in &of_defs {
            let def_names = classify(leaf_names, at, &targets, source, &aliases);
            distrusted += def_names.distrusted;
            names.push(def_names);
        }
        off_leaf += at
            .iter()
            .filter(|n| !leaves.contains(&(n.range.start, n.range.end)))
            .count() as u32;
    }
    let mut uses = Vec::with_capacity(defs.len());
    let mut outside = Vec::with_capacity(defs.len());
    let mut used_by: Vec<BTreeSet<DefId>> = vec![BTreeSet::new(); defs.len()];
    for (d, def_names) in names.iter().enumerate() {
        let mut to: BTreeSet<DefId> = BTreeSet::new();
        let mut out: BTreeSet<String> = BTreeSet::new();
        for u in def_names.all() {
            match u {
                Use::Defs(ids) => to.extend(ids),
                Use::Outside(s) => {
                    out.insert(s.clone());
                }
                _ => {}
            }
        }
        for &t in &to {
            used_by[t as usize].insert(d as DefId);
        }
        uses.push(to.into_iter().collect());
        outside.push(out.into_iter().collect());
    }
    let by_address = defs
        .iter()
        .enumerate()
        .map(|(d, def)| (def.address.clone(), d as DefId))
        .collect();
    Ok(Graph {
        by_address,
        defs,
        names,
        uses,
        used_by: used_by
            .into_iter()
            .map(|s| s.into_iter().collect())
            .collect(),
        outside,
        off_leaf,
        distrusted,
    })
}

impl DefNames {
    /// What each name is, written then hidden.
    fn all(&self) -> impl Iterator<Item = &Use> {
        self.written.iter().map(|(_, u)| u).chain(&self.hidden)
    }
}

/// Two texts of one alias node of a file, the lesser first: the two names of one
/// definition under an import alias.
type AliasPairs<'s> = BTreeSet<(&'s [u8], &'s [u8])>;

/// The pairs of distinct texts that share a group of `groups`, ranges of `source`. A
/// dotted name on the left of an alias (`a.b as c`) pairs every two of its leaves; that
/// is accepted because the target of such an alias is a module, trusted anyway, and a
/// definition other than a module excused this way needs both the indexer to be wrong
/// and the names to coincide.
fn alias_pairs<'s>(groups: &[Vec<Range<usize>>], source: &'s [u8]) -> AliasPairs<'s> {
    let mut pairs = BTreeSet::new();
    for group in groups {
        for (i, a) in group.iter().enumerate() {
            for b in &group[i + 1..] {
                let (a, b) = (&source[a.clone()], &source[b.clone()]);
                if a != b {
                    pairs.insert((a.min(b), a.max(b)));
                }
            }
        }
    }
    pairs
}

/// What the names of one definition are; `at` is what the index says by position in
/// its file, `source` the file's bytes and `aliases` the import aliases of the file.
fn classify(
    leaf_names: &[montjoie_lang::Name],
    at: &[NameAt],
    targets: &Targets,
    source: &[u8],
    aliases: &AliasPairs,
) -> DefNames {
    let mut out = DefNames {
        written: Vec::new(),
        hidden: Vec::new(),
        names: 0,
        unresolved: 0,
        distrusted: 0,
    };
    // The index's number of each local, and its number in this definition.
    let mut locals: BTreeMap<u32, u32> = BTreeMap::new();
    for name in leaf_names {
        let u = if name.binds {
            Use::Binds
        } else {
            match name_at(at, &name.range) {
                None => Use::Unresolved,
                Some(What::Local(n)) => {
                    let next = locals.len() as u32 + 1;
                    Use::Local(*locals.entry(*n).or_insert(next))
                }
                Some(What::Outside(s)) => Use::Outside(s.clone()),
                Some(What::Defined(places)) => {
                    let text = &source[name.range.clone()];
                    let (u, turned_away) = targets.of_places(places, text, aliases);
                    if turned_away {
                        out.distrusted += 1;
                    }
                    u
                }
            }
        };
        if u != Use::Binds {
            out.names += 1;
        }
        if u == Use::Unresolved {
            out.unresolved += 1;
        }
        if name.written {
            out.written.push((name.range.clone(), u));
        } else {
            out.hidden.push(u);
        }
    }
    out
}

/// What the index says at exactly `range`: the first of the names there, if several.
fn name_at<'p>(at: &'p [NameAt], range: &Range<usize>) -> Option<&'p What> {
    let from = at.partition_point(|n| (n.range.start, n.range.end) < (range.start, range.end));
    at.get(from).filter(|n| n.range == *range).map(|n| &n.what)
}

/// Which definitions a place of the index is, and which members a reference to each
/// also refers to.
struct Targets<'a> {
    /// Each file among those given, by path: its first definition.
    first: &'a BTreeMap<&'a str, DefId>,
    /// Each definition's own-name range, by path, start and end.
    own: BTreeMap<(&'a str, usize, usize), Vec<DefId>>,
    /// Each container's direct members whose own name, without its ordinal, is in
    /// `implied_members`, in address order.
    implied: BTreeMap<DefId, Vec<DefId>>,
    /// Each definition's own name without its ordinal, by id.
    bare: Vec<&'a str>,
    defs: &'a [GraphDef],
}

impl<'a> Targets<'a> {
    fn of(
        files: &[TreeFile<'a>],
        order: &[usize],
        first: &'a BTreeMap<&'a str, DefId>,
        defs: &'a [GraphDef],
        implied_members: &[String],
    ) -> Targets<'a> {
        let mut own: BTreeMap<(&'a str, usize, usize), Vec<DefId>> = BTreeMap::new();
        let mut implied: BTreeMap<DefId, Vec<DefId>> = BTreeMap::new();
        let mut bare = Vec::with_capacity(defs.len());
        for &f in order {
            let file = files[f];
            let base = first[file.path];
            let file_defs = &file.parsed.defs().defs;
            for i in 0..file_defs.len() {
                let id = base + i as DefId;
                bare.push(without_ordinal(own_name(file_defs, i)));
                for range in file.parsed.own_name_ranges(i).unwrap_or_default() {
                    own.entry((file.path, range.start, range.end))
                        .or_default()
                        .push(id);
                }
                if let Some(c) = container(file_defs, i)
                    && implied_members
                        .iter()
                        .any(|m| m.as_str() == without_ordinal(own_name(file_defs, i)))
                {
                    implied.entry(base + c as DefId).or_default().push(id);
                }
            }
        }
        for members in implied.values_mut() {
            members.sort_by(|&a, &b| defs[a as usize].address.cmp(&defs[b as usize].address));
        }
        Targets {
            first,
            own,
            implied,
            bare,
            defs,
        }
    }

    /// What a leaf whose text is `text`, defined at `places`, is, and whether it is
    /// unresolved because every definition among the places was turned away; `aliases`
    /// are the import aliases of the leaf's file. A definition is listed once: an
    /// implied member that is itself among the places is listed where its address puts
    /// it.
    fn of_places(&self, places: &[Place], text: &[u8], aliases: &AliasPairs) -> (Use, bool) {
        let mut found: BTreeSet<DefId> = BTreeSet::new();
        let mut turned_away = false;
        for place in places {
            let ids: &[DefId] = if place.range == (0..0) {
                self.first
                    .get(place.path.as_str())
                    .map(std::slice::from_ref)
                    .unwrap_or_default()
            } else {
                self.own
                    .get(&(place.path.as_str(), place.range.start, place.range.end))
                    .map(Vec::as_slice)
                    .unwrap_or_default()
            };
            for &id in ids {
                if self.trusted(id, text, aliases) {
                    found.insert(id);
                } else {
                    turned_away = true;
                }
            }
        }
        if found.is_empty() {
            return match turned_away {
                true => (Use::Unresolved, true),
                false => (Use::Text, false),
            };
        }
        let mut found: Vec<DefId> = found.into_iter().collect();
        found.sort_by(|&a, &b| self.address(a).cmp(self.address(b)));
        let mut ids = Vec::new();
        for &d in &found {
            ids.push(d);
            let implied = self.implied.get(&d).into_iter().flatten();
            ids.extend(implied.filter(|m| !found.contains(m)));
        }
        (Use::Defs(ids), false)
    }

    /// Whether a leaf whose text is `text` is believed to refer to definition `id`: a
    /// module under any name, another definition by its own name without its ordinal,
    /// or by another name when the two are the two sides of one import alias of the
    /// leaf's file.
    fn trusted(&self, id: DefId, text: &[u8], aliases: &AliasPairs) -> bool {
        if self.defs[id as usize].index == 0 {
            return true;
        }
        let name = self.bare[id as usize].as_bytes();
        name == text || aliases.contains(&(text.min(name), text.max(name)))
    }

    fn address(&self, id: DefId) -> &str {
        &self.defs[id as usize].address
    }
}

impl Graph {
    /// The definition at `address`.
    pub fn id(&self, address: &str) -> Option<DefId> {
        self.by_address.get(address).copied()
    }

    /// The names of every definition and how many of them are unresolved.
    pub fn totals(&self) -> (u64, u64) {
        self.names.iter().fold((0, 0), |(n, u), d| {
            (n + u64::from(d.names), u + u64::from(d.unresolved))
        })
    }
}

/// `name` without a trailing `#<digits>` ordinal: `__init__#2` is `__init__`.
fn without_ordinal(name: &str) -> &str {
    match name.rsplit_once('#') {
        Some((base, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => name,
    }
}
