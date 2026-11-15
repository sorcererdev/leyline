//! One parse of a file, kept so that several questions about its definitions are each
//! one walk: the normalised text, the `shape` under renames, the identifier table and
//! the shingles.

use std::collections::BTreeMap;
use std::ops::Range;

use tree_sitter::{Node, Tree};

use crate::budget::{Budget, Meter, OverBudget};
use crate::extract::{DefNodes, FileDefs, extract, fill_trees, parse};
use crate::hash::Hash;
use crate::normalize::{File, Idents, Walker};
use crate::registry::Language;
use crate::renames::{Renamer, Renames};
use crate::similarity::shingle_hashes;

/// A file's tree and definitions, with their hashes.
pub struct ParsedFile<'s> {
    lang: &'s Language,
    source: &'s [u8],
    tree: Tree,
    defs: FileDefs,
    /// The node ids of each definition, index for index with `defs.defs`.
    ids: Vec<DefIds>,
    /// The file's budget, which every walk is metered against.
    budget: Budget,
}

/// One of a definition's nodes: its id, by which it is found again in the tree, and
/// its byte range, which says where to look.
pub(crate) struct NodeAt {
    pub id: usize,
    range: Range<usize>,
}

/// [`DefNodes`] as node ids, which stay valid while the tree is kept: a definition's
/// nodes are found again by id when it is walked.
pub(crate) struct DefIds {
    pub nodes: Vec<NodeAt>,
    pub names: Vec<usize>,
    pub holes: Vec<u32>,
    pub attached: BTreeMap<usize, Range<usize>>,
}

impl DefIds {
    fn of(def: &DefNodes) -> DefIds {
        DefIds {
            nodes: def
                .nodes
                .iter()
                .map(|n| NodeAt {
                    id: n.id(),
                    range: n.byte_range(),
                })
                .collect(),
            names: def.names.iter().map(Node::id).collect(),
            holes: def.holes.clone(),
            attached: def.attached.clone(),
        }
    }
}

/// Parses `source` and finds and hashes its definitions, giving up once the budget is
/// exceeded; see [`analyze_within`](crate::analyze_within).
pub fn parse_file<'s>(
    lang: &'s Language,
    source: &'s [u8],
    budget: Budget,
) -> Result<ParsedFile<'s>, OverBudget> {
    let meter = Meter::new(budget);
    meter.check()?;
    let tree = parse(lang, source, budget)?;
    meter.check()?;
    let (mut defs, ids) = {
        let extraction = extract(lang, source, &tree, &meter)?;
        let ids: Vec<DefIds> = extraction.nodes.iter().map(DefIds::of).collect();
        let mut hashes: Vec<(Hash, Hash, u32)> = Vec::with_capacity(ids.len());
        let file = File {
            lang,
            source,
            defs: &extraction.defs,
            ids: &ids,
        };
        for (i, def) in extraction.nodes.iter().enumerate() {
            meter.check()?;
            let tops = def.nodes.clone();
            let Some(walker) = Walker::new(file, i, tops, None, &meter) else {
                unreachable!("definition index {i} out of range");
            };
            hashes.push(walker.hashes()?);
        }
        let mut defs = extraction.defs;
        for (def, (shape, skeleton, size)) in defs.defs.iter_mut().zip(hashes) {
            def.shape = shape;
            def.skeleton = skeleton;
            def.size = size;
        }
        (defs, ids)
    };
    fill_trees(lang, &mut defs);
    Ok(ParsedFile {
        lang,
        source,
        tree,
        defs,
        ids,
        budget,
    })
}

impl<'s> ParsedFile<'s> {
    pub fn defs(&self) -> &FileDefs {
        &self.defs
    }

    pub(crate) fn into_defs(self) -> FileDefs {
        self.defs
    }

    /// The text that is hashed for definition `index`. Each method that walks a
    /// definition gives None when `index` is out of range, or when the file's budget
    /// is exceeded during the walk.
    pub fn normalized_text(&self, index: usize, idents: Idents) -> Option<String> {
        self.with_walker(index, &Renames::default(), |w| w.text(idents))
    }

    /// The `shape` this definition would have with the renames applied.
    pub fn shape_under(&self, index: usize, renames: &Renames) -> Option<Hash> {
        self.with_walker(index, renames, |w| w.shape())
    }

    /// Its distinct identifiers in the order the skeleton numbers them ($1, $2, …).
    /// Text that is not UTF-8 is decoded lossily.
    pub fn identifiers(&self, index: usize) -> Option<Vec<String>> {
        let numbered = self.with_walker(index, &Renames::default(), |w| w.identifiers())?;
        Some(
            numbered
                .iter()
                .map(|t| String::from_utf8_lossy(t).into_owned())
                .collect(),
        )
    }

    /// A hash of every run of SHINGLE (3) consecutive items of its `shape` text, sorted,
    /// with repeats; one hash of all its items when it has fewer.
    pub fn shingles(&self, index: usize) -> Option<Vec<u64>> {
        let items = self.with_walker(index, &Renames::default(), |w| w.items())?;
        Some(shingle_hashes(&items))
    }

    /// `f` of the walker of definition `index` under `renames`, metered against the
    /// file's budget.
    fn with_walker<T>(
        &self,
        index: usize,
        renames: &Renames,
        f: impl FnOnce(&Walker<'_, '_>) -> Result<T, OverBudget>,
    ) -> Option<T> {
        let ids = self.ids.get(index)?;
        let meter = Meter::new(self.budget);
        meter.check().ok()?;
        let root = self.tree.root_node();
        let tops = ids
            .nodes
            .iter()
            .map(|at| find(root, at, &meter))
            .collect::<Option<Vec<_>>>()?;
        let renamer = Renamer::new(renames, &self.lang.config);
        let file = File {
            lang: self.lang,
            source: self.source,
            defs: &self.defs,
            ids: &self.ids,
        };
        let walker = Walker::new(file, index, tops, renamer, &meter)?;
        f(&walker).ok()
    }
}

/// The node of `root`'s tree that `at` names: searched for among the nodes whose range
/// holds its range, iteratively. None if absent or the budget is exceeded.
fn find<'t>(root: Node<'t>, at: &NodeAt, meter: &Meter) -> Option<Node<'t>> {
    let mut stack = vec![root];
    let mut cursor = root.walk();
    while let Some(node) = stack.pop() {
        meter.tick().ok()?;
        if node.id() == at.id {
            return Some(node);
        }
        stack.extend(
            node.children(&mut cursor)
                .filter(|c| c.start_byte() <= at.range.start && at.range.end <= c.end_byte()),
        );
    }
    None
}
