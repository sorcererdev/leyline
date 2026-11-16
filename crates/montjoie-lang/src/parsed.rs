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
    /// The budget the file was parsed under: each later walk runs under a fresh deadline
    /// of its duration.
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

    /// For tests: the budget each later question runs under, as if parsed under it. A
    /// budget of zero seconds makes every question fail with `OverBudget`.
    #[doc(hidden)]
    pub fn set_budget(&mut self, budget: Budget) {
        self.budget = budget;
    }

    pub(crate) fn into_defs(self) -> FileDefs {
        self.defs
    }

    /// The text that is hashed for definition `index`.
    ///
    /// Each method that walks a definition runs under a fresh deadline of the duration
    /// of the budget the file was parsed under, so an answer does not depend on when it
    /// is asked. `Ok(None)` means there is no definition `index`; running out of budget
    /// is `Err(OverBudget)`.
    pub fn normalized_text(
        &self,
        index: usize,
        idents: Idents,
    ) -> Result<Option<String>, OverBudget> {
        self.with_walker(index, &Renames::default(), |w| w.text(idents))
    }

    /// The `shape` this definition would have with the renames applied.
    ///
    /// Identifier leaves whose text is a key of `renames.names` are written with the
    /// replacement; a node of a `qualified` kind whose dotted name is, or starts with, an
    /// old module name is written with the new one. Note:
    /// - A rename whose target already occurs in the definition collapses two
    ///   identifiers into one: `def f(a, b): return a - b` under `a -> b` has the shape
    ///   of `return b - b`. Such a rename must not be used for that definition; whether
    ///   the target occurs can be checked with [`ParsedFile::identifiers`].
    /// - Identifier renames reach every identifier leaf with that text, attribute names
    ///   and keyword-argument names included.
    /// - When a module rename matches a qualified node, `names` renames are not applied
    ///   inside it.
    /// - A module rename of a single component also rewrites any other qualified node
    ///   equal to it, such as the imported name `b` in `from x import b`.
    /// - It is declined, and the node written as usual, when a rule touches the
    ///   separator token.
    ///
    /// Where a real rename is not explained (the renamed source's shape differs):
    /// - text inside a `source`-rule node, such as `f'{fact=}'`, is never
    ///   mapped;
    /// - a qualified use that the grammar does not give a `qualified` kind, such as an
    ///   attribute chain `pkg.old.f`, is not rewritten by a module rename;
    /// - an attached node of a definition whose kind is in `keep_name` keeps its whole
    ///   text, its name included;
    /// - a node of a `qualified` kind that is not a module's name but is spelled like
    ///   one, such as an import alias, is rewritten too;
    /// - names inside the text of a leaf, such as a pragma naming another function, are
    ///   not renamed.
    pub fn shape_under(&self, index: usize, renames: &Renames) -> Result<Option<Hash>, OverBudget> {
        self.with_walker(index, renames, |w| w.shape())
    }

    /// The definition's `shape` under the renames with the holes of these direct
    /// members left out. `without` holds definition indexes of direct members; any
    /// other index is ignored. A node left with no content once its holes are left out
    /// is left out too (a statement that only wraps a definition); the definition's own
    /// nodes are always written. With `without` empty it is exactly
    /// [`ParsedFile::shape_under`]. It is not stored.
    pub fn shape_without(
        &self,
        index: usize,
        without: &[usize],
        renames: &Renames,
    ) -> Result<Option<Hash>, OverBudget> {
        let without = without
            .iter()
            .filter_map(|&i| u32::try_from(i).ok())
            .collect();
        self.with_walker(index, renames, |w| w.shape_without(&without))
    }

    /// Its distinct identifiers in the order the skeleton numbers them ($1, $2, …).
    /// Text that is not UTF-8 is decoded lossily.
    pub fn identifiers(&self, index: usize) -> Result<Option<Vec<String>>, OverBudget> {
        let numbered = self.with_walker(index, &Renames::default(), |w| w.identifiers())?;
        Ok(numbered.map(|numbered| {
            numbered
                .iter()
                .map(|t| String::from_utf8_lossy(t).into_owned())
                .collect()
        }))
    }

    /// A hash of every run of SHINGLE (3) consecutive items of its `shape` text, sorted,
    /// with repeats; one hash of all its items when it has fewer.
    pub fn shingles(&self, index: usize) -> Result<Option<Vec<u64>>, OverBudget> {
        let items = self.with_walker(index, &Renames::default(), |w| w.items())?;
        Ok(items.map(|items| shingle_hashes(&items)))
    }

    /// `f` of the walker of definition `index` under `renames`, metered against a fresh
    /// deadline of the file's budget; `Ok(None)` if there is no definition `index`.
    fn with_walker<T>(
        &self,
        index: usize,
        renames: &Renames,
        f: impl FnOnce(&Walker<'_, '_>) -> Result<T, OverBudget>,
    ) -> Result<Option<T>, OverBudget> {
        let Some(ids) = self.ids.get(index) else {
            return Ok(None);
        };
        let meter = Meter::new(self.budget.restarted());
        meter.check()?;
        let root = self.tree.root_node();
        let mut tops = Vec::with_capacity(ids.nodes.len());
        for at in &ids.nodes {
            let Some(node) = find(root, at, &meter)? else {
                unreachable!("a definition's node is in the tree it was found in");
            };
            tops.push(node);
        }
        let renamer = Renamer::new(renames, &self.lang.config);
        let file = File {
            lang: self.lang,
            source: self.source,
            defs: &self.defs,
            ids: &self.ids,
        };
        let Some(walker) = Walker::new(file, index, tops, renamer, &meter) else {
            unreachable!("definition index {index} is in range");
        };
        f(&walker).map(Some)
    }
}

thread_local! {
    static FINDING: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many nodes [`ParsedFile`]'s questions have looked at on this thread to find a
/// definition's nodes again in the tree. For tests that check the questions about
/// every definition of a large file cost a few steps each, not a search of the file.
#[doc(hidden)]
pub fn node_finding_steps_on_this_thread() -> u64 {
    FINDING.with(std::cell::Cell::get)
}

fn count_step() {
    FINDING.with(|c| c.set(c.get() + 1));
}

/// The node of `root`'s tree that `at` names. tree-sitter finds the smallest node that
/// spans `at`'s range by descending from the root; the node is that one or an ancestor
/// of it with the same range. Only if that fails (two nodes of the same range side by
/// side, which takes zero-width nodes) are the nodes holding the range searched.
fn find<'t>(root: Node<'t>, at: &NodeAt, meter: &Meter) -> Result<Option<Node<'t>>, OverBudget> {
    let mut next = root.descendant_for_byte_range(at.range.start, at.range.end);
    while let Some(node) = next {
        count_step();
        meter.tick()?;
        if node.id() == at.id {
            return Ok(Some(node));
        }
        if node.byte_range() != at.range {
            break;
        }
        next = node.parent();
    }
    let mut stack = vec![root];
    let mut cursor = root.walk();
    while let Some(node) = stack.pop() {
        count_step();
        meter.tick()?;
        if node.id() == at.id {
            return Ok(Some(node));
        }
        for child in node.children(&mut cursor) {
            count_step();
            meter.tick()?;
            if child.start_byte() <= at.range.start && at.range.end <= child.end_byte() {
                stack.push(child);
            }
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::parse_file;
    use crate::budget::{Budget, OverBudget};
    use crate::normalize::Idents;
    use crate::registry::{TEST_GRAMMAR, by_name};
    use crate::renames::Renames;

    #[test]
    fn a_large_definition_under_a_tiny_budget_is_over_budget() {
        let lang = by_name(TEST_GRAMMAR).unwrap();
        let mut src = String::from("def f():\n");
        for _ in 0..30_000 {
            src.push_str("    x = a + b * c - d\n");
        }
        let mut p = parse_file(lang, src.as_bytes(), Budget::unlimited()).unwrap();
        assert!(matches!(p.shape_under(1, &Renames::default()), Ok(Some(_))));
        for budget in [Budget::seconds(0.0), Budget::seconds(0.001)] {
            // As if parsed under this budget: each question gets it afresh, and the walk
            // takes far longer than a millisecond.
            p.budget = budget;
            assert_eq!(p.normalized_text(1, Idents::Keep), Err(OverBudget));
            assert_eq!(p.shape_under(1, &Renames::default()), Err(OverBudget));
            assert_eq!(
                p.shape_without(1, &[], &Renames::default()),
                Err(OverBudget)
            );
            assert_eq!(p.identifiers(1), Err(OverBudget));
            assert_eq!(p.shingles(1), Err(OverBudget));
            // No such definition is still Ok(None), whatever the budget.
            assert_eq!(p.shingles(2), Ok(None));
        }
    }
}
