//! One parse of a file, kept so that several questions about its definitions are each
//! one walk: the normalised text, the `shape` under renames, the identifier table and
//! the shingles, the frame and the runs.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use std::cell::Cell;

use tree_sitter::{
    Node, QueryCursor, QueryCursorOptions, QueryCursorState, StreamingIterator, Tree,
};

use crate::budget::{Budget, Meter, OverBudget};
use crate::domain::extract::{DefNodes, FileDefs, extract, fill_trees, parse};
use crate::domain::hash::Hash;
use crate::domain::names::{Leaves, Name, Written, names};
use crate::domain::normalize::{File, Idents, LikenessText, Walker};
use crate::domain::ready::Ready;
use crate::domain::renames::{Renamer, Renames};
use crate::domain::similarity::shingle_hashes;

/// A file's tree and definitions, with their hashes.
pub struct ParsedFile<'s> {
    lang: &'s Ready,
    source: &'s [u8],
    tree: Tree,
    defs: FileDefs,
    /// The node ids of each definition, index for index with `defs.defs`.
    ids: Vec<DefIds>,
    /// The budget the file was parsed under: each later walk runs under a fresh deadline
    /// of its duration.
    budget: Budget,
}

/// What `dupes` needs of a definition beyond its stored hashes: its own, not its
/// members'. Computed on demand from the frame and the blank text (see
/// [`LikenessText`]); never stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Likeness {
    /// The hash of the frame text, under the flavour `frame`.
    pub frame: Hash,
    /// A hash of every `run` consecutive items of the blank text, sorted, with repeats;
    /// one hash of all its items when it has fewer. Their header is their own, so no
    /// run is ever one of [`ParsedFile::shingles`].
    pub runs: Vec<u64>,
    /// The identifier leaves the skeleton numbers, each occurrence.
    pub identifiers: u32,
    /// The literal marks.
    pub values: u32,
}

/// One node of a file whose kind is in `binds`: an import statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportStatement {
    /// The bytes of the node.
    pub range: Range<usize>,
    /// The innermost definition whose own nodes hold it: 0 for the module's top level,
    /// wherever it sits there; a function's index for an import inside the function.
    pub owner: usize,
    /// It holds a node of a kind in `star`.
    pub star: bool,
    /// Its identifier leaves, in source order.
    pub names: Vec<Range<usize>>,
    /// How many levels up its module starts; 0 for an absolute one.
    pub level: usize,
    /// The identifier leaves of its module, in order; empty when it has none.
    pub module: Vec<Range<usize>>,
    /// Its imported names, in order; empty for a star import.
    pub imported: Vec<Imported>,
}

/// One name an import statement imports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// The whole clause: `a.b`, or `a.b as c`.
    pub range: Range<usize>,
    /// The identifier leaves of the name's path.
    pub path: Vec<Range<usize>>,
    /// The alias leaf, if it has one.
    pub alias: Option<Range<usize>>,
}

/// Where the parts of an import statement are, from the language's data.
#[derive(Clone, Copy, Debug)]
pub struct ImportShape<'a> {
    /// Node kinds of an import statement.
    pub binds: &'a [String],
    /// Node kinds of a star import.
    pub star: &'a [String],
    /// Node kinds of an import alias: its last identifier leaf is the alias.
    pub alias: &'a [String],
    /// Node kinds whose text is levels: one for each separator in it.
    pub level: &'a [String],
    /// What separates the parts of a module's name.
    pub separator: &'a str,
    /// The field of a statement that holds its module.
    pub module_field: &'a str,
    /// The field of a statement that holds each imported name.
    pub name_field: &'a str,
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
    /// The byte ranges of the own-name nodes, index for index with `names`.
    name_ranges: Vec<Range<usize>>,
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
            name_ranges: def.names.iter().map(Node::byte_range).collect(),
            holes: def.holes.clone(),
            attached: def.attached.clone(),
        }
    }
}

/// Parses `source` and finds and hashes its definitions, giving up once the budget is
/// exceeded; see [`analyze_within`](crate::analyze_within).
pub fn parse_file<'s>(
    lang: &'s Ready,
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

    /// The bytes the file was parsed from.
    pub fn source(&self) -> &[u8] {
        self.source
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

    /// The frame's hash and counts, and the runs of `run` items (at least 1) of the
    /// blank text, of definition `index`; see [`Likeness`].
    pub fn likeness(&self, index: usize, run: usize) -> Result<Option<Likeness>, OverBudget> {
        self.with_walker(index, &Renames::default(), |w| w.likeness(run))
    }

    /// The frame or the blank text of definition `index`.
    pub(crate) fn likeness_text(
        &self,
        index: usize,
        which: LikenessText,
    ) -> Result<Option<String>, OverBudget> {
        self.with_walker(index, &Renames::default(), |w| w.likeness_text(which))
    }

    /// The identifier leaves of definition `index` other than its own name, in source
    /// order: those of its nodes, decorators and attached nodes included, but not those
    /// of the definitions inside it. A leaf `binds` when a node around it, within the
    /// definition's nodes, has a kind in `binds`. When the definition's kind is in
    /// `keep_name`, its own name is written as any identifier, and so is one of its
    /// names.
    ///
    /// For every definition, the ranges [`ParsedFile::meaning_text`] and
    /// [`ParsedFile::meaning_hash`], under the same `binds`, call `write` with are
    /// exactly the ranges of the names whose `written` is true and whose `binds` is
    /// false, each once, in the order the walk writes them: a leaf inside a node of a
    /// kind in `binds` is listed, but the `meaning` walk does not write it.
    pub fn names(&self, index: usize, binds: &[String]) -> Result<Option<Vec<Name>>, OverBudget> {
        let Some(ids) = self.ids.get(index) else {
            return Ok(None);
        };
        let nested: BTreeSet<usize> = ids
            .holes
            .iter()
            .flat_map(|&h| self.ids[h as usize].nodes.iter().map(|n| n.id))
            .collect();
        // Under `keep_name` the walk writes the own name as an identifier.
        let own: BTreeSet<usize> = if self
            .lang
            .language()
            .config
            .keep_name
            .contains(&self.defs.defs[index].kind)
        {
            BTreeSet::new()
        } else {
            ids.names.iter().copied().collect()
        };
        let identifiers = &self.lang.language().config.identifiers;
        self.walk(index, &Renames::default(), |walker, meter| {
            let written = walker.written_leaves()?;
            let leaves = Leaves {
                tops: walker.tops(),
                nested: &nested,
                own: &own,
                identifiers,
                binds,
                written: &written,
            };
            names(&leaves, meter)
        })
    }

    /// For each node of the file whose kind is in `kinds`, the byte ranges of the
    /// identifier leaves inside it, in source order; the nodes in source order. The
    /// whole tree is walked, whichever definition a node belongs to.
    pub fn alias_groups(&self, kinds: &[String]) -> Result<Vec<Vec<Range<usize>>>, OverBudget> {
        let meter = Meter::new(self.budget.restarted());
        meter.check()?;
        let mut groups = Vec::new();
        if kinds.is_empty() {
            return Ok(groups);
        }
        let root = self.tree.root_node();
        let mut cursor = root.walk();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            meter.tick()?;
            if kinds.iter().any(|k| k == node.kind()) {
                groups.push(alias_leaves(
                    node,
                    &self.lang.language().config.identifiers,
                    &meter,
                )?);
                continue;
            }
            let children: Vec<Node> = node.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev());
        }
        Ok(groups)
    }

    /// The byte range of the text of each node that `query` captures as `capture`, in
    /// source order. `query` is a tree-sitter query of the file's grammar: one that does
    /// not compile for it is a bug of whoever wrote it, and a panic, never an empty
    /// answer ([`Ready::check_query`] tells beforehand).
    pub fn captured(&self, query: &str, capture: &str) -> Result<Vec<Range<usize>>, OverBudget> {
        let mut found = self.captures(query, &[capture])?;
        Ok(found.remove(0))
    }

    /// For each of `captures`, in that order, what [`ParsedFile::captured`] gives for it,
    /// from one run of `query` over the file. The query is compiled once for the
    /// language, not once per file or per call ([`Ready::query`]).
    pub fn captures(
        &self,
        query: &str,
        captures: &[&str],
    ) -> Result<Vec<Vec<Range<usize>>>, OverBudget> {
        let query = self.lang.query(query);
        let budget = self.budget.restarted();
        Meter::new(budget).check()?;
        let halted = Cell::new(false);
        let mut progress = |_: &QueryCursorState| {
            let over = budget.exceeded();
            if over {
                halted.set(true);
            }
            over
        };
        let options = QueryCursorOptions::new().progress_callback(&mut progress);
        let mut cursor = QueryCursor::new();
        let mut matches =
            cursor.matches_with_options(&query, self.tree.root_node(), self.source, options);
        // For each capture of the query, which of `captures` it is, if any.
        let wanted: Vec<Option<usize>> = query
            .capture_names()
            .iter()
            .map(|name| captures.iter().position(|c| c == name))
            .collect();
        let mut found = vec![Vec::new(); captures.len()];
        while let Some(m) = matches.next() {
            if halted.get() {
                break;
            }
            for c in m.captures {
                if let Some(i) = wanted[c.index as usize] {
                    found[i].push(c.node.byte_range());
                }
            }
        }
        if halted.get() || budget.exceeded() {
            return Err(OverBudget);
        }
        for ranges in &mut found {
            ranges.sort_by_key(|r| (r.start, r.end));
            ranges.dedup();
        }
        Ok(found)
    }

    /// Every node of the file of a kind in `shape.binds`, in source order, whichever
    /// definition it belongs to; a node inside another such node is not listed. Empty
    /// when `binds` is; with `star` empty no statement is a star import.
    ///
    /// A statement's level is the number of occurrences of `separator` in the text of
    /// its nodes of a kind in `level`; 0 with none. Its module is the identifier leaves
    /// under its `module_field` node, none without one. Its imported names are its
    /// `name_field` nodes: one of a kind in `alias` has its last identifier leaf as its
    /// alias and those before as its path; any other has all its leaves as its path.
    pub fn import_statements(
        &self,
        shape: ImportShape,
    ) -> Result<Vec<ImportStatement>, OverBudget> {
        let meter = Meter::new(self.budget.restarted());
        meter.check()?;
        let mut statements = Vec::new();
        if shape.binds.is_empty() {
            return Ok(statements);
        }
        let identifiers = &self.lang.language().config.identifiers;
        let root = self.tree.root_node();
        let mut cursor = root.walk();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            meter.tick()?;
            if shape.binds.iter().any(|k| k == node.kind()) {
                let range = node.byte_range();
                let module = match field_node(node, shape.module_field) {
                    Some(module) => alias_leaves(module, identifiers, &meter)?,
                    None => Vec::new(),
                };
                let mut imported = Vec::new();
                if !shape.name_field.is_empty() {
                    let names: Vec<Node> = node
                        .children_by_field_name(shape.name_field, &mut cursor)
                        .collect();
                    for name in names {
                        meter.tick()?;
                        imported.push(self.imported(name, shape.alias, &meter)?);
                    }
                }
                statements.push(ImportStatement {
                    // Unreachable in practice: a node starts inside the file. Were one
                    // empty at its end, the module's top level would hold it.
                    owner: self.owner_of(range.start).unwrap_or(0),
                    star: holds_kind(node, shape.star, &meter)?,
                    names: alias_leaves(node, identifiers, &meter)?,
                    level: self.levels(node, shape.level, shape.separator, &meter)?,
                    module,
                    imported,
                    range,
                });
                continue;
            }
            let children: Vec<Node> = node.children(&mut cursor).collect();
            stack.extend(children.into_iter().rev());
        }
        Ok(statements)
    }

    /// The imported name `node`: of a kind in `alias`, its last identifier leaf is the
    /// alias and those before it the path; otherwise all its leaves are the path.
    fn imported(
        &self,
        node: Node,
        alias: &[String],
        meter: &Meter,
    ) -> Result<Imported, OverBudget> {
        let mut path = alias_leaves(node, &self.lang.language().config.identifiers, meter)?;
        let alias = if alias.iter().any(|k| k == node.kind()) {
            path.pop()
        } else {
            None
        };
        Ok(Imported {
            range: node.byte_range(),
            path,
            alias,
        })
    }

    /// The number of occurrences of `separator` in the text of the nodes of `node`
    /// (itself included) of a kind in `kinds`; a node of such a kind is not looked into.
    /// 0 when `kinds` or `separator` is empty.
    fn levels(
        &self,
        node: Node,
        kinds: &[String],
        separator: &str,
        meter: &Meter,
    ) -> Result<usize, OverBudget> {
        if kinds.is_empty() || separator.is_empty() {
            return Ok(0);
        }
        let separator = separator.as_bytes();
        let mut count = 0;
        let mut cursor = node.walk();
        let mut stack = vec![node];
        while let Some(n) = stack.pop() {
            meter.tick()?;
            if kinds.iter().any(|k| k == n.kind()) {
                count += occurrences(&self.source[n.byte_range()], separator);
                continue;
            }
            stack.extend(n.children(&mut cursor));
        }
        Ok(count)
    }

    /// The byte ranges of definition `index`'s own-name nodes and of the names its
    /// attached nodes give, in source order, whether or not its kind is in `keep_name`;
    /// empty for a module. `None` if there is no
    /// definition `index`.
    pub fn own_name_ranges(&self, index: usize) -> Option<Vec<Range<usize>>> {
        let ids = self.ids.get(index)?;
        let mut ranges: Vec<Range<usize>> = ids.name_ranges.clone();
        ranges.extend(ids.attached.values().cloned());
        ranges.sort_by_key(|r| (r.start, r.end));
        ranges.dedup();
        Some(ranges)
    }

    /// The innermost definition whose nodes contain `byte`; the module, index 0, when
    /// no other does. `None` for a byte past the end of the file.
    pub fn owner_of(&self, byte: usize) -> Option<usize> {
        if byte >= self.source.len() || self.ids.is_empty() {
            return None;
        }
        let mut owner = 0;
        'deeper: loop {
            for &h in &self.ids[owner].holes {
                let nested = &self.ids[h as usize];
                if nested.nodes.iter().any(|n| n.range.contains(&byte)) {
                    owner = h as usize;
                    continue 'deeper;
                }
            }
            return Some(owner);
        }
    }

    /// The `meaning` text of definition `index`: its `shape` text with the holes of all
    /// its members and every node of a kind in `binds` left out, and so every node left
    /// with no content (as [`ParsedFile::shape_without`] does), and each identifier leaf
    /// the `shape` text writes (see [`Name::written`]) outside those nodes written as
    /// `write` says. Members gained, lost or reordered, and import statements added,
    /// removed or rewritten, change no `meaning` text. For a definition without members,
    /// under [`Written::Keep`] and with `binds` empty, it is the `shape` text.
    /// `write` is called once for each such leaf, in the order the text writes them,
    /// with its byte range in the file.
    pub fn meaning_text(
        &self,
        index: usize,
        binds: &[String],
        write: &mut dyn FnMut(Range<usize>) -> Written,
    ) -> Result<Option<String>, OverBudget> {
        self.with_walker(index, &Renames::default(), |w| w.meaning_text(binds, write))
    }

    /// BLAKE3 over the header (`montjoie`, the language, the normalisation version,
    /// `meaning`, then `version` in decimal, each followed by a zero byte), the
    /// [`ParsedFile::meaning_text`] under `binds` and `write`, and then each item of
    /// `trailer` preceded by a zero byte.
    pub fn meaning_hash(
        &self,
        index: usize,
        version: u32,
        binds: &[String],
        write: &mut dyn FnMut(Range<usize>) -> Written,
        trailer: &[String],
    ) -> Result<Option<Hash>, OverBudget> {
        self.with_walker(index, &Renames::default(), |w| {
            w.meaning_hash(version, binds, write, trailer)
        })
    }

    /// `f` of the walker of definition `index` under `renames`, metered against a fresh
    /// deadline of the file's budget; `Ok(None)` if there is no definition `index`.
    fn with_walker<T>(
        &self,
        index: usize,
        renames: &Renames,
        f: impl FnOnce(&Walker<'_, '_>) -> Result<T, OverBudget>,
    ) -> Result<Option<T>, OverBudget> {
        self.walk(index, renames, |walker, _| f(walker))
    }

    /// [`ParsedFile::with_walker`], where `f` also gets the meter the walker counts
    /// against.
    fn walk<T>(
        &self,
        index: usize,
        renames: &Renames,
        f: impl FnOnce(&Walker<'_, '_>, &Meter) -> Result<T, OverBudget>,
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
        let renamer = Renamer::new(renames, &self.lang.language().config);
        let file = File {
            lang: self.lang,
            source: self.source,
            defs: &self.defs,
            ids: &self.ids,
        };
        let Some(walker) = Walker::new(file, index, tops, renamer, &meter) else {
            unreachable!("definition index {index} is in range");
        };
        f(&walker, &meter).map(Some)
    }
}

/// The number of non-overlapping occurrences of `needle`, not empty, in `text`.
fn occurrences(text: &[u8], needle: &[u8]) -> usize {
    let mut count = 0;
    let mut at = 0;
    while at + needle.len() <= text.len() {
        if &text[at..at + needle.len()] == needle {
            count += 1;
            at += needle.len();
        } else {
            at += 1;
        }
    }
    count
}

/// The child of `node` in field `field`; none when `field` is empty or `node` has no
/// such child.
fn field_node<'t>(node: Node<'t>, field: &str) -> Option<Node<'t>> {
    if field.is_empty() {
        return None;
    }
    node.child_by_field_name(field)
}

/// Whether `node` or a node inside it has a kind in `kinds`.
fn holds_kind(node: Node, kinds: &[String], meter: &Meter) -> Result<bool, OverBudget> {
    if kinds.is_empty() {
        return Ok(false);
    }
    let mut cursor = node.walk();
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        meter.tick()?;
        if kinds.iter().any(|k| k == n.kind()) {
            return Ok(true);
        }
        stack.extend(n.children(&mut cursor));
    }
    Ok(false)
}

/// The byte ranges of the identifier leaves inside `node`, in source order; a leaf the
/// parser invented has no text and is left out.
fn alias_leaves(
    node: Node,
    identifiers: &[String],
    meter: &Meter,
) -> Result<Vec<Range<usize>>, OverBudget> {
    let mut out = Vec::new();
    let mut cursor = node.walk();
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        meter.tick()?;
        if n.is_missing() {
            continue;
        }
        if n.child_count() == 0 {
            if identifiers.iter().any(|k| k == n.kind()) {
                out.push(n.byte_range());
            }
            continue;
        }
        let children: Vec<Node> = n.children(&mut cursor).collect();
        stack.extend(children.into_iter().rev());
    }
    Ok(out)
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
    use crate::adapters::testing;
    use crate::budget::{Budget, OverBudget};
    use crate::domain::names::Written;
    use crate::domain::normalize::{Idents, LikenessText};
    use crate::domain::registry::TEST_GRAMMAR;
    use crate::domain::renames::Renames;

    #[test]
    fn a_large_definition_under_a_tiny_budget_is_over_budget() {
        let lang = testing::ready(TEST_GRAMMAR);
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
            assert_eq!(p.likeness(1, 5), Err(OverBudget));
            assert_eq!(p.likeness_text(1, LikenessText::Frame), Err(OverBudget));
            assert_eq!(p.names(1, &[]), Err(OverBudget));
            let keep = &mut |_| Written::Keep;
            assert_eq!(p.meaning_text(1, &[], keep), Err(OverBudget));
            assert_eq!(p.meaning_hash(1, 1, &[], keep, &[]), Err(OverBudget));
            // No such definition is still Ok(None), whatever the budget.
            assert_eq!(p.shingles(2), Ok(None));
        }
    }
}
