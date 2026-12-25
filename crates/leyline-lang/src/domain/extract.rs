//! Finding the addressable definitions of a source file.

use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::ops::ControlFlow;
use std::ops::Range;

use tree_sitter::{
    Node, ParseOptions, ParseState, Parser, QueryCursor, QueryCursorOptions, QueryCursorState,
    StreamingIterator, Tree,
};

use crate::budget::{Budget, Meter, OverBudget};
use crate::domain::attach::Attachables;

use crate::domain::config::LanguageConfig;
use crate::domain::hash::{Flavor, Hash, hasher};
use crate::domain::parsed::{ParsedFile, parse_file};
use crate::domain::registry::Language;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Definition {
    /// Qualified within the file: `Shop.open`, `top#2`; empty for the module.
    pub name: String,
    /// `module`, or the tags capture after `definition.`.
    pub kind: String,
    /// Index into [`FileDefs::defs`].
    pub parent: Option<u32>,
    pub start_byte: u32,
    pub end_byte: u32,
    /// 1-based, inclusive.
    pub start_line: u32,
    /// 1-based, inclusive.
    pub end_line: u32,
    /// Some of the definition's source failed to parse.
    pub partial: bool,
    pub shape: Hash,
    pub skeleton: Hash,
    /// BLAKE3 over this definition's `shape` and, in source order, the `tree` of each
    /// definition directly inside it. Equal `tree` means equal code all the way down.
    pub tree: Hash,
    /// The number of items in the `shape` text: tokens, leaves and placeholders.
    pub size: u32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileDefs {
    pub language: String,
    pub norm_version: u32,
    /// `defs[0]` is the module; the rest follow in source order.
    pub defs: Vec<Definition>,
}

/// The definitions of `source`.
pub fn analyze(lang: &Language, source: &[u8]) -> FileDefs {
    match analyze_within(lang, source, Budget::unlimited()) {
        Ok(defs) => defs,
        Err(OverBudget) => unreachable!("an unlimited budget is never exceeded"),
    }
}

/// As `analyze`, but gives up once the budget is exceeded. The parse and the tags
/// query are interrupted from tree-sitter's progress callbacks, and the engine's own
/// passes look at the clock every few thousand nodes; nothing partial is returned.
pub fn analyze_within(
    lang: &Language,
    source: &[u8],
    budget: Budget,
) -> Result<FileDefs, OverBudget> {
    parse_file(lang, source, budget).map(ParsedFile::into_defs)
}

/// Fills in every `tree`. A child's index is always greater than its parent's, so going
/// through `defs` in reverse has every child done before its parent, with no recursion.
pub(crate) fn fill_trees(lang: &Language, defs: &mut FileDefs) {
    let config = &lang.config;
    let mut hashers: Vec<blake3::Hasher> = defs
        .defs
        .iter()
        .map(|d| {
            let mut h = hasher(&config.name, config.normalization_version, Flavor::Tree);
            h.update(&d.shape.0);
            h
        })
        .collect();
    // `defs` is in source order, so each list of children is too.
    let mut children: Vec<Vec<u32>> = vec![Vec::new(); defs.defs.len()];
    for (i, d) in defs.defs.iter().enumerate() {
        if let Some(p) = d.parent {
            children[p as usize].push(i as u32);
        }
    }
    for i in (0..defs.defs.len()).rev() {
        for &c in &children[i] {
            let child_tree = defs.defs[c as usize].tree;
            hashers[i].update(&child_tree.0);
        }
        defs.defs[i].tree = hashers[i].finalize().into();
    }
}

/// The tree-sitter nodes behind one [`Definition`].
pub(crate) struct DefNodes<'t> {
    /// One or more nodes, in source order: siblings, except that an attached node may
    /// be beside a transparent node the others are in; the root for the module.
    pub nodes: Vec<Node<'t>>,
    /// The nodes of the definition's own name; empty for the module.
    pub names: Vec<Node<'t>>,
    /// Indices into [`FileDefs::defs`] of the definitions directly inside this one.
    pub holes: Vec<u32>,
    /// The nodes among `nodes` that were attached to the definition (see
    /// [`LanguageConfig::attach`]), by id, with the byte range of the name each gives
    /// (the pattern's first capture group). The enclosing definition writes nothing for
    /// them: its one `$hole` for this definition is at the first node not attached.
    pub attached: BTreeMap<usize, Range<usize>>,
}

/// [`FileDefs`] with the nodes of each definition, index for index.
pub(crate) struct Extraction<'t> {
    pub defs: FileDefs,
    pub nodes: Vec<DefNodes<'t>>,
}

/// The tree of `source`. tree-sitter calls the progress callback every hundred or so
/// parser operations, and a callback that breaks cancels the parse.
pub(crate) fn parse(lang: &Language, source: &[u8], budget: Budget) -> Result<Tree, OverBudget> {
    let mut parser = Parser::new();
    parser
        .set_language(lang.grammar())
        .unwrap_or_else(|e| panic!("{}: grammar does not load: {e}", lang.name));
    let mut input = |at: usize, _| source.get(at..).unwrap_or_default();
    let mut progress = |_: &ParseState| {
        if budget.exceeded() {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let options = ParseOptions::new().progress_callback(&mut progress);
    // With a language set, the only way to get no tree is the callback's cancellation.
    parser
        .parse_with_options(&mut input, None, Some(options))
        .ok_or(OverBudget)
}

/// A match of a `definition.*` pattern of the tags query.
struct Candidate<'t> {
    /// The captured node, widened.
    node: Node<'t>,
    /// The captured node before widening.
    captured: Node<'t>,
    names: Vec<Node<'t>>,
    name: String,
    kind: String,
    /// The index of the tags query's pattern that matched: of two candidates for one
    /// node, the earlier pattern's is the definition.
    pattern: usize,
}

pub(crate) fn extract<'t>(
    lang: &Language,
    source: &[u8],
    tree: &'t Tree,
    meter: &Meter,
) -> Result<Extraction<'t>, OverBudget> {
    let config = &lang.config;
    let root = tree.root_node();
    let ancestry = Ancestry::new(config, root, meter)?;
    let candidates = candidates(lang, source, tree, &ancestry, meter.budget())?;

    let mut defs = vec![module_definition(source, root)];
    let mut nodes = vec![DefNodes {
        nodes: vec![root],
        names: Vec::new(),
        holes: Vec::new(),
        attached: BTreeMap::new(),
    }];
    // Widened and captured node ids to the definition they belong to.
    let mut owner: BTreeMap<usize, u32> = BTreeMap::new();
    // Parent index to its latest child and that child's own name, for merging.
    let mut last_child: BTreeMap<u32, (u32, String)> = BTreeMap::new();
    // (parent, own name) to how many siblings have that name so far.
    let mut seen: BTreeMap<(u32, String), u32> = BTreeMap::new();
    // Ancestor node ids to the addressable status of the chain above and at them.
    let mut chains: HashMap<usize, Chain> = HashMap::new();
    // Each definition's own name, unqualified and unnumbered.
    let mut own_names = vec![String::new()];
    let mut scan = Scan {
        config,
        ancestry: &ancestry,
        attachables: Attachables::new(lang.attach_rules(), &config.name_trim, source),
        meter,
    };

    for c in candidates {
        meter.tick()?;
        let Some(parent) =
            addressable_parent(config, root, c.node, &owner, &defs, &ancestry, &mut chains)
        else {
            continue;
        };
        // A kind that is a definition only at the top is dropped as a member of a
        // container, as a candidate with no addressable parent is.
        if parent != 0 && config.top_level_only.contains(&c.kind) {
            continue;
        }
        if let Some(&(prev, ref prev_name)) = last_child.get(&parent)
            && *prev_name == c.name
            && let Some(between) = merges(
                &mut scan,
                &defs[prev as usize],
                &nodes[prev as usize],
                &c,
                &owner,
            )?
        {
            let (def, def_nodes) = (&mut defs[prev as usize], &mut nodes[prev as usize]);
            def.end_byte = to_u32(c.node.end_byte());
            def.end_line = end_line(c.node);
            def.partial |= c.node.has_error();
            for n in between {
                def.partial |= n.has_error();
                def_nodes.nodes.push(n);
                def_nodes.attached.insert(n.id(), scan.attachables.span(n));
                owner.insert(n.id(), prev);
            }
            def_nodes.nodes.push(c.node);
            def_nodes.names.extend(c.names);
            owner.insert(c.node.id(), prev);
            owner.insert(c.captured.id(), prev);
            continue;
        }

        let count = seen.entry((parent, c.name.clone())).or_insert(0);
        *count += 1;
        let name = qualified_name(&defs[parent as usize].name, &c.name, *count);

        let index = to_u32(defs.len());
        defs.push(found_definition(name, c.kind, parent, c.node));
        nodes.push(DefNodes {
            nodes: vec![c.node],
            names: c.names,
            holes: Vec::new(),
            attached: BTreeMap::new(),
        });
        nodes[parent as usize].holes.push(index);
        owner.insert(c.node.id(), index);
        owner.insert(c.captured.id(), index);
        own_names.push(c.name.clone());
        last_child.insert(parent, (index, c.name));
    }

    if scan.attachables.any() {
        attach_adjacent(&mut scan, &mut defs, &mut nodes, &own_names, &mut owner)?;
    }
    if !config.join_next.is_empty() {
        join_following(&scan, &mut defs, &mut nodes, &mut owner)?;
    }
    if !config.lead_comments.is_empty() {
        lead_with_comments(&scan, source, &mut defs, &nodes, &owner)?;
    }

    Ok(Extraction {
        defs: FileDefs {
            language: config.name.clone(),
            norm_version: config.normalization_version,
            defs,
        },
        nodes,
    })
}

/// The definition of the module: the whole file, with its hashes still to be set.
fn module_definition(source: &[u8], root: Node<'_>) -> Definition {
    Definition {
        name: String::new(),
        kind: "module".to_string(),
        parent: None,
        start_byte: 0,
        end_byte: to_u32(source.len()),
        start_line: 1,
        end_line: line_count(source),
        partial: root.has_error(),
        shape: Hash([0; 32]),
        skeleton: Hash([0; 32]),
        tree: Hash([0; 32]),
        size: 0,
    }
}

/// The name of a definition inside `parent_name`, numbered if it is the `count`th
/// sibling of that name.
fn qualified_name(parent_name: &str, own: &str, count: u32) -> String {
    let mut name = if parent_name.is_empty() {
        own.to_string()
    } else {
        format!("{parent_name}.{own}")
    };
    if count > 1 {
        name = format!("{name}#{count}");
    }
    name
}

/// The definition `name` of `kind` at `node`, inside `parent`, with its hashes still to
/// be set.
fn found_definition(name: String, kind: String, parent: u32, node: Node<'_>) -> Definition {
    Definition {
        name,
        kind,
        parent: Some(parent),
        start_byte: to_u32(node.start_byte()),
        end_byte: to_u32(node.end_byte()),
        start_line: to_u32(node.start_position().row + 1),
        end_line: end_line(node),
        partial: node.has_error(),
        shape: Hash([0; 32]),
        skeleton: Hash([0; 32]),
        tree: Hash([0; 32]),
        size: 0,
    }
}

/// No node: the marker for an absent parent or sibling in a [`Record`].
const NONE: u32 = u32::MAX;

/// What one traversal of the tree records about a node, so that no later question
/// about a node walks the tree again: tree-sitter finds a node's parent and siblings by
/// searching down from the root, which costs the node's depth each time. Nodes are
/// indices into [`Ancestry::nodes`].
struct Record {
    parent: u32,
    depth: u32,
    /// The first named sibling after the node that is not a comment.
    next_kept: u32,
    /// The last named sibling before the node that is not a comment.
    prev_kept: u32,
}

/// [`Record`]s for the nodes of a tree that are named or have children: every node a
/// definition or an ancestor can be. An anonymous leaf is not recorded, which halves
/// the memory for a long list of tokens; a question about one, or about any node when
/// the tree has more nodes than a `u32` counts, is answered by tree-sitter instead,
/// with the same answer.
struct Ancestry<'t> {
    /// Recorded nodes in traversal order; `records[i]` is about `nodes[i]`.
    nodes: Vec<Node<'t>>,
    records: Vec<Record>,
    /// (node id, index into `nodes`), sorted by id.
    index: Vec<(usize, u32)>,
}

/// Whether [`Ancestry`] records this node.
fn is_recorded(node: Node) -> bool {
    node.is_named() || node.child_count() > 0
}

impl<'t> Ancestry<'t> {
    /// One counting traversal to size the tables, then one recording traversal; both
    /// iterative, and both looking at the budget as they go.
    fn new(config: &LanguageConfig, root: Node<'t>, meter: &Meter) -> Result<Self, OverBudget> {
        let mut count = 0usize;
        let mut cursor = root.walk();
        loop {
            meter.tick()?;
            if is_recorded(cursor.node()) {
                count += 1;
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    break;
                }
            }
            if cursor.node().id() == root.id() {
                break;
            }
        }
        let mut ancestry = Ancestry {
            nodes: Vec::new(),
            records: Vec::new(),
            index: Vec::new(),
        };
        if u32::try_from(count).is_ok_and(|c| c < NONE) {
            ancestry.record(config, root, count, meter)?;
        }
        Ok(ancestry)
    }

    fn record(
        &mut self,
        config: &LanguageConfig,
        root: Node<'t>,
        count: usize,
        meter: &Meter,
    ) -> Result<(), OverBudget> {
        self.nodes.reserve_exact(count);
        self.records.reserve_exact(count);
        self.nodes.push(root);
        self.records.push(Record {
            parent: NONE,
            depth: 0,
            next_kept: NONE,
            prev_kept: NONE,
        });
        let mut cursor = root.walk();
        let mut open: Vec<u32> = vec![0];
        while let Some(at) = open.pop() {
            let node = self.nodes[at as usize];
            let depth = self.records[at as usize].depth + 1;
            let first = self.nodes.len();
            for child in node.children(&mut cursor) {
                meter.tick()?;
                if !is_recorded(child) {
                    continue;
                }
                let i = self.nodes.len() as u32;
                self.nodes.push(child);
                self.records.push(Record {
                    parent: at,
                    depth,
                    next_kept: NONE,
                    prev_kept: NONE,
                });
                if child.child_count() > 0 {
                    open.push(i);
                }
            }
            let kept = |child: Node| {
                child.is_named() && !config.comments.iter().any(|k| k == child.kind())
            };
            let mut next_kept = NONE;
            for i in (first..self.nodes.len()).rev() {
                self.records[i].next_kept = next_kept;
                if kept(self.nodes[i]) {
                    next_kept = i as u32;
                }
            }
            let mut prev_kept = NONE;
            for i in first..self.nodes.len() {
                self.records[i].prev_kept = prev_kept;
                if kept(self.nodes[i]) {
                    prev_kept = i as u32;
                }
            }
        }
        self.index = self
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.id(), i as u32))
            .collect();
        self.index.sort_unstable();
        Ok(())
    }

    fn lookup(&self, node: Node<'t>) -> Option<&Record> {
        self.position(node).map(|i| &self.records[i])
    }

    /// The index into `nodes` of a recorded node.
    fn position(&self, node: Node<'t>) -> Option<usize> {
        let id = node.id();
        let at = self.index.binary_search_by_key(&id, |&(k, _)| k).ok()?;
        Some(self.index[at].1 as usize)
    }

    /// The named sibling directly before `node`, comments included. A node's recorded
    /// children are recorded one after the other, so it is the recorded node before it
    /// when that one has the same parent (an anonymous leaf is not recorded, and is
    /// passed over).
    fn prev_named(&self, node: Node<'t>) -> Option<Node<'t>> {
        let Some(i) = self.position(node) else {
            return node.prev_named_sibling();
        };
        let before = i.checked_sub(1)?;
        (self.records[before].parent == self.records[i].parent)
            .then(|| self.nodes[before])
            .filter(|n| n.is_named())
    }

    fn node(&self, i: u32) -> Option<Node<'t>> {
        (i != NONE).then(|| self.nodes[i as usize])
    }

    fn parent(&self, node: Node<'t>) -> Option<Node<'t>> {
        match self.lookup(node) {
            Some(r) => self.node(r.parent),
            None => node.parent(),
        }
    }

    fn depth(&self, node: Node<'t>) -> usize {
        let mut steps = 0;
        let mut at = node;
        loop {
            if let Some(r) = self.lookup(at) {
                return steps + r.depth as usize;
            }
            match at.parent() {
                Some(p) => {
                    steps += 1;
                    at = p;
                }
                None => return steps,
            }
        }
    }

    fn next_kept(&self, node: Node<'t>, config: &LanguageConfig) -> Option<Node<'t>> {
        if let Some(r) = self.lookup(node) {
            return self.node(r.next_kept);
        }
        let mut next = node.next_sibling();
        while let Some(n) = next {
            if n.is_named() && !config.comments.iter().any(|k| k == n.kind()) {
                return Some(n);
            }
            next = n.next_sibling();
        }
        None
    }

    fn prev_kept(&self, node: Node<'t>, config: &LanguageConfig) -> Option<Node<'t>> {
        if let Some(r) = self.lookup(node) {
            return self.node(r.prev_kept);
        }
        let mut prev = node.prev_sibling();
        while let Some(n) = prev {
            if n.is_named() && !config.comments.iter().any(|k| k == n.kind()) {
                return Some(n);
            }
            prev = n.prev_sibling();
        }
        None
    }
}

/// Every `definition.*` match with a name, widened, outermost first and in source order;
/// of several matches widened to one node, only that of the earliest pattern.
/// tree-sitter calls the progress callback after a bounded amount of matching work, and
/// a callback that breaks ends the matches early; that is reported as `OverBudget`.
fn candidates<'t>(
    lang: &Language,
    source: &[u8],
    tree: &'t Tree,
    ancestry: &Ancestry<'t>,
    budget: Budget,
) -> Result<Vec<Candidate<'t>>, OverBudget> {
    let config = &lang.config;
    let query = lang.tags();
    let capture_names = query.capture_names();
    let halted = Cell::new(false);
    let mut progress = |_: &QueryCursorState| {
        if budget.exceeded() {
            halted.set(true);
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    };
    let options = QueryCursorOptions::new().progress_callback(&mut progress);
    let mut cursor = QueryCursor::new();
    let mut matches = cursor.matches_with_options(query, tree.root_node(), source, options);
    let mut found = Vec::new();
    while let Some(m) = matches.next() {
        if halted.get() {
            break;
        }
        let mut def = None;
        let mut names = Vec::new();
        let mut unit = Vec::new();
        for capture in m.captures() {
            match capture_names[capture.index as usize] {
                "name" => names.push(capture.node),
                "unit.name" => unit.push(text(source, capture.node)),
                capture_name => {
                    if let Some(kind) = capture_name.strip_prefix("definition.") {
                        def.get_or_insert((capture.node, kind));
                    }
                }
            }
        }
        let (Some((captured, kind)), Some(first_name)) = (def, names.first()) else {
            continue;
        };
        let mut name = text(source, *first_name)
            .trim_matches(|ch| config.name_trim.contains(ch))
            .to_string();
        if !unit.is_empty() {
            name.push(' ');
            let words: Vec<&str> = unit.iter().flat_map(|u| u.split_whitespace()).collect();
            name.push_str(&words.join(" "));
        }
        let mut node = captured;
        while let Some(parent) = ancestry.parent(node)
            && config.widen_to.iter().any(|k| k == parent.kind())
        {
            node = parent;
        }
        found.push(Candidate {
            node,
            captured,
            names,
            name,
            kind: kind.to_string(),
            pattern: m.pattern_index,
        });
    }
    if halted.get() || budget.exceeded() {
        return Err(OverBudget);
    }
    found.sort_by_cached_key(|c| {
        (
            c.node.start_byte(),
            Reverse(c.node.end_byte()),
            ancestry.depth(c.node),
            c.pattern,
        )
    });
    found.dedup_by_key(|c| c.node.id());
    Ok(found)
}

/// Whether the ancestors of a node, from one of them up to the root, allow a member:
/// `None` if one is neither transparent nor a container definition's node, otherwise
/// the nearest container definition among them, if any.
type Chain = Option<Option<u32>>;

/// The definition a candidate is a member of, or `None` when the candidate is
/// not addressable: some ancestor is neither transparent nor the widened or
/// captured node of a container definition. `chains` memoises each ancestor's
/// [`Chain`]; an ancestor's own status is final before any node below it asks,
/// because candidates come outermost first.
fn addressable_parent<'t>(
    config: &LanguageConfig,
    root: Node<'t>,
    node: Node<'t>,
    owner: &BTreeMap<usize, u32>,
    defs: &[Definition],
    ancestry: &Ancestry<'t>,
    chains: &mut HashMap<usize, Chain>,
) -> Option<u32> {
    // The ancestors below the nearest one already known, nearest the candidate first.
    let mut path = Vec::new();
    let mut chain: Chain = Some(None);
    let mut ancestor = ancestry.parent(node);
    while let Some(a) = ancestor
        && a.id() != root.id()
    {
        if let Some(&known) = chains.get(&a.id()) {
            chain = known;
            break;
        }
        path.push(a);
        ancestor = ancestry.parent(a);
    }
    for a in path.into_iter().rev() {
        chain = chain.and_then(|above| {
            if let Some(&def) = owner.get(&a.id())
                && config.containers.contains(&defs[def as usize].kind)
            {
                Some(Some(def))
            } else if config.transparent.iter().any(|k| k == a.kind()) {
                Some(above)
            } else {
                None
            }
        });
        chains.insert(a.id(), chain);
    }
    chain.map(|parent| parent.unwrap_or(0))
}

/// What the search for attachable nodes beside definitions needs.
struct Scan<'s, 't> {
    config: &'s LanguageConfig,
    ancestry: &'s Ancestry<'t>,
    attachables: Attachables<'s>,
    meter: &'s Meter,
}

impl<'t> Scan<'_, 't> {
    /// The member directly before (or after) `n`, comments aside. When `n` begins (or
    /// ends) a transparent node that no definition owns, that is the member beside the
    /// transparent node.
    fn beside(
        &self,
        n: Node<'t>,
        before: bool,
        owner: &BTreeMap<usize, u32>,
    ) -> Result<Option<Node<'t>>, OverBudget> {
        let (config, ancestry) = (self.config, self.ancestry);
        let mut at = n;
        loop {
            self.meter.tick()?;
            let beside = if before {
                ancestry.prev_kept(at, config)
            } else {
                ancestry.next_kept(at, config)
            };
            if beside.is_some() {
                return Ok(beside);
            }
            let Some(parent) = ancestry.parent(at) else {
                return Ok(None);
            };
            if !config.transparent.iter().any(|k| k == parent.kind())
                || owner.contains_key(&parent.id())
            {
                return Ok(None);
            }
            at = parent;
        }
    }
}

/// Whether `c`, of the same name, continues the run of siblings ending at `prev`: if
/// so, the attachable nodes naming it that lie between, which join the run, in order.
fn merges<'t>(
    scan: &mut Scan<'_, 't>,
    prev: &Definition,
    prev_nodes: &DefNodes<'t>,
    c: &Candidate<'t>,
    owner: &BTreeMap<usize, u32>,
) -> Result<Option<Vec<Node<'t>>>, OverBudget> {
    let config = scan.config;
    if prev.kind != c.kind || !config.merge_adjacent.contains(&c.kind) {
        return Ok(None);
    }
    let mut between = Vec::new();
    let mut next = prev_nodes
        .nodes
        .last()
        .and_then(|&n| scan.ancestry.next_kept(n, config));
    while let Some(n) = next {
        scan.meter.tick()?;
        if n.id() == c.node.id() {
            return Ok(Some(between));
        }
        if !scan.attachables.any()
            || owner.contains_key(&n.id())
            || !scan.attachables.names(n, &c.name)
        {
            return Ok(None);
        }
        between.push(n);
        next = scan.ancestry.next_kept(n, config);
    }
    Ok(None)
}

/// Attaches to each definition the attachable nodes naming it directly before its first
/// node and directly after its last; between its nodes they were attached as its run
/// was merged. A node directly after one definition of its name and directly before
/// another joins the later. "Directly" passes over comments, and out of a transparent
/// node that the definition begins or ends (a grammar may put a node before the first
/// declaration outside the list of declarations). Each scan stops at the first member
/// that is neither a comment nor an unattached node naming the definition, so no node
/// is looked at more than twice: the pass is linear in the number of members, times
/// the depth of nested transparent nodes for each definition.
fn attach_adjacent<'t>(
    scan: &mut Scan<'_, 't>,
    defs: &mut [Definition],
    nodes: &mut [DefNodes<'t>],
    own_names: &[String],
    owner: &mut BTreeMap<usize, u32>,
) -> Result<(), OverBudget> {
    for before in [true, false] {
        for i in 1..defs.len() {
            let def_nodes = &nodes[i];
            let (Some(&first), Some(&last)) = (def_nodes.nodes.first(), def_nodes.nodes.last())
            else {
                continue;
            };
            let mut run = Vec::new();
            let mut at = scan.beside(if before { first } else { last }, before, owner)?;
            while let Some(n) = at {
                scan.meter.tick()?;
                if owner.contains_key(&n.id()) || !scan.attachables.names(n, &own_names[i]) {
                    break;
                }
                run.push(n);
                at = scan.beside(n, before, owner)?;
            }
            if run.is_empty() {
                continue;
            }
            let index = to_u32(i);
            for n in &run {
                owner.insert(n.id(), index);
            }
            let def_nodes = &mut nodes[i];
            def_nodes
                .attached
                .extend(run.iter().map(|&n| (n.id(), scan.attachables.span(n))));
            if before {
                run.reverse();
                run.append(&mut def_nodes.nodes);
                def_nodes.nodes = run;
            } else {
                def_nodes.nodes.append(&mut run);
            }
            let def = &mut defs[i];
            let (first, last) = (
                def_nodes.nodes[0],
                def_nodes.nodes[def_nodes.nodes.len() - 1],
            );
            def.start_byte = to_u32(first.start_byte());
            def.start_line = to_u32(first.start_position().row + 1);
            def.end_byte = to_u32(last.end_byte());
            def.end_line = end_line(last);
            def.partial = def_nodes.nodes.iter().any(|n| n.has_error());
        }
    }
    Ok(())
}

/// Joins to each definition the nodes of a `join_next` kind directly before its first
/// node among its siblings (see [`LanguageConfig::join_next`]). They are plain nodes of
/// the definition, not attached ones: they give no name, and the enclosing definition
/// writes its one `$hole` for the definition at the first of them. "Directly" passes
/// over comments and other `join_next` nodes; as for attached nodes, only named
/// siblings are looked at. Each scan stops at the first sibling that is neither, so no
/// node is looked at more than twice.
fn join_following<'t>(
    scan: &Scan<'_, 't>,
    defs: &mut [Definition],
    nodes: &mut [DefNodes<'t>],
    owner: &mut BTreeMap<usize, u32>,
) -> Result<(), OverBudget> {
    let (config, ancestry) = (scan.config, scan.ancestry);
    for i in 1..defs.len() {
        let Some(&first) = nodes[i].nodes.first() else {
            continue;
        };
        let mut run = Vec::new();
        let mut at = ancestry.prev_kept(first, config);
        while let Some(n) = at {
            scan.meter.tick()?;
            if owner.contains_key(&n.id()) || !config.join_next.iter().any(|k| k == n.kind()) {
                break;
            }
            run.push(n);
            at = ancestry.prev_kept(n, config);
        }
        if run.is_empty() {
            continue;
        }
        let index = to_u32(i);
        for n in &run {
            owner.insert(n.id(), index);
        }
        let def_nodes = &mut nodes[i];
        run.reverse();
        run.append(&mut def_nodes.nodes);
        def_nodes.nodes = run;
        let def = &mut defs[i];
        let first = def_nodes.nodes[0];
        def.start_byte = to_u32(first.start_byte());
        def.start_line = to_u32(first.start_position().row + 1);
        def.partial = def_nodes.nodes.iter().any(|n| n.has_error());
    }
    Ok(())
}

/// Moves the start of each definition up over the comments of a `lead_comments` kind
/// directly above it (see [`LanguageConfig::lead_comments`]): each one a named sibling
/// before the definition's first node, or before the comment below it, that begins its
/// own line and is separated from what follows it by whitespace with at most one line
/// break. When the first node begins a transparent node that no definition owns, the
/// sibling before that node is looked at, as for attached nodes (a grammar may put a
/// comment before a body's first member outside the body). Only the span moves: the
/// comments are still comments, in no hash, and the definition's nodes are unchanged.
/// Each scan stops at the first sibling that is not such a comment.
///
/// When that sibling is the last node of another definition, the comments are looked
/// for among its trailing named children too, by the same test: a grammar may make a
/// comment above a header the last child of the section before (TOML's tables). Those
/// lead this definition, and the one before ends at the end of its last content above
/// them, so trailing whitespace is in neither span. Its nodes and hash are unchanged.
fn lead_with_comments<'t>(
    scan: &Scan<'_, 't>,
    source: &[u8],
    defs: &mut [Definition],
    nodes: &[DefNodes<'t>],
    owner: &BTreeMap<usize, u32>,
) -> Result<(), OverBudget> {
    let (config, ancestry) = (scan.config, scan.ancestry);
    let blank = |b: &u8| b.is_ascii_whitespace();
    // Whether `comment` leads the node starting at `below`: a lead kind, beginning its
    // own line, with only whitespace and at most one line break between them.
    let leads = |comment: Node<'t>, below: usize| {
        let gap = source.get(comment.end_byte()..below).unwrap_or_default();
        // What is before the comment on its line: scanned back only while blank.
        let line = &source[..comment.start_byte().min(source.len())];
        let mut before = line.iter().rev().take_while(|&&b| b != b'\n');
        config.lead_comments.iter().any(|k| k == comment.kind())
            && gap.iter().all(blank)
            && gap.iter().filter(|&&b| b == b'\n').count() <= 1
            && before.all(blank)
    };
    for i in 1..defs.len() {
        let Some(&first) = nodes[i].nodes.first() else {
            continue;
        };
        // `top` is the highest node of the span so far; `at`, the node whose sibling
        // before is looked at: `top`, or a transparent node `top` begins.
        let (mut top, mut at) = (first, first);
        // The sibling the scan stopped at, if it stopped at one.
        let stop = loop {
            scan.meter.tick()?;
            let Some(comment) = ancestry.prev_named(at) else {
                match ancestry.parent(at) {
                    Some(p)
                        if config.transparent.iter().any(|k| k == p.kind())
                            && !owner.contains_key(&p.id()) =>
                    {
                        at = p;
                        continue;
                    }
                    _ => break None,
                }
            };
            if !leads(comment, top.start_byte()) {
                break Some(comment);
            }
            (top, at) = (comment, comment);
        };
        // The definition the stopping sibling ends, if any: its trailing comments are
        // handed over.
        if let Some(sib) = stop
            && let Some(&j) = owner.get(&sib.id())
            && let j = j as usize
            && j != i
            && nodes[j].nodes.last().is_some_and(|n| n.id() == sib.id())
            && defs[j].end_byte as usize == sib.end_byte()
            && source
                .get(sib.end_byte()..top.start_byte())
                .is_some_and(|gap| gap.iter().all(blank))
        {
            // `content` is where the definition before ends: the start of the run of
            // trailing comments handed over, or its own end.
            let mut content = sib.end_byte();
            let mut k = sib.named_child_count();
            while k > 0 {
                scan.meter.tick()?;
                k -= 1;
                let Some(comment) = sib.named_child(k as u32) else {
                    break;
                };
                if !leads(comment, top.start_byte()) {
                    break;
                }
                top = comment;
                content = comment.start_byte();
            }
            let content = source[..content.min(source.len())]
                .iter()
                .rposition(|b| !blank(b))
                .map_or(0, |p| p + 1);
            if content > defs[j].start_byte as usize && content < sib.end_byte() {
                let def = &mut defs[j];
                def.end_byte = to_u32(content);
                def.end_line =
                    to_u32(source[..content].iter().filter(|&&b| b == b'\n').count() + 1);
            }
        }
        if top.id() != first.id() {
            let def = &mut defs[i];
            def.start_byte = to_u32(top.start_byte());
            def.start_line = to_u32(top.start_position().row + 1);
        }
    }
    Ok(())
}

fn text(source: &[u8], node: Node) -> String {
    String::from_utf8_lossy(&source[node.byte_range()]).into_owned()
}

/// The 1-based last line of `node`, not counting a line it ends at the start of.
fn end_line(node: Node) -> u32 {
    let end = node.end_position();
    let start = node.start_position();
    if end.column == 0 && end.row > start.row {
        to_u32(end.row)
    } else {
        to_u32(end.row + 1)
    }
}

/// The number of lines in `source`, at least 1.
fn line_count(source: &[u8]) -> u32 {
    let newlines = source.iter().filter(|&&b| b == b'\n').count();
    let unterminated = usize::from(!source.ends_with(b"\n"));
    to_u32((newlines + unterminated).max(1))
}

fn to_u32(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::analyze;
    use crate::domain::normalize::{Idents, normalized_text};
    use crate::domain::registry::{Language, TEST_GRAMMAR, for_test};

    const TAGS: &str = r#"
(class_definition name: (identifier) @name) @definition.class
(function_definition name: (identifier) @name) @definition.function
"#;

    /// A language on the test grammar with the given generic fields and tags query.
    fn lang(containers: &str, merge_adjacent: &str, name_trim: &str, tags: &str) -> Language {
        let config = format!(
            r#"name = "synthetic"
files = []
ignore = []
normalization_version = 1
identifiers = ["identifier"]
comments = ["comment"]
containers = {containers}
transparent = ["module", "block", "decorated_definition", "expression_statement"]
widen_to = ["decorated_definition"]
merge_adjacent = {merge_adjacent}
keep_name = []
name_trim = "{name_trim}"
"#
        );
        for_test("synthetic", TEST_GRAMMAR, &config, tags)
    }

    fn names(lang: &Language, src: &str) -> Vec<String> {
        analyze(lang, src.as_bytes())
            .defs
            .into_iter()
            .map(|d| d.name)
            .collect()
    }

    #[test]
    fn adjacent_same_name_definitions_merge() {
        let l = lang(r#"["class"]"#, r#"["function"]"#, "", TAGS);
        let src = "def f(a):\n    pass\ndef f(b):\n    pass\n";
        let f = analyze(&l, src.as_bytes());
        assert_eq!(f.defs.len(), 2);
        let d = &f.defs[1];
        assert_eq!((d.name.as_str(), d.start_line, d.end_line), ("f", 1, 4));
        assert_eq!(
            (d.start_byte, d.end_byte as usize),
            (0, src.trim_end().len())
        );
    }

    #[test]
    fn a_comment_does_not_break_a_merge_run() {
        let l = lang(r#"["class"]"#, r#"["function"]"#, "", TAGS);
        assert_eq!(
            names(&l, "def f(a): pass\n# between\ndef f(b): pass\n"),
            ["", "f"]
        );
    }

    #[test]
    fn another_definition_breaks_a_merge_run_and_a_run_takes_one_number() {
        let l = lang(r#"["class"]"#, r#"["function"]"#, "", TAGS);
        let src = "def f(a): pass\ndef f(b): pass\ndef g(): pass\ndef f(c): pass\n";
        assert_eq!(names(&l, src), ["", "f", "g", "f#2"]);
    }

    #[test]
    fn name_trim_strips_the_ends_and_trimmed_names_merge() {
        let l = lang(r#"["class"]"#, r#"["function"]"#, "_", TAGS);
        assert_eq!(names(&l, "def _x_(): pass\n"), ["", "x"]);
        assert_eq!(names(&l, "def _f(): pass\ndef f_(): pass\n"), ["", "f"]);
    }

    #[test]
    fn unit_name_is_appended_untrimmed_and_collapsed() {
        let tags = r#"
(class_definition
  name: (identifier) @name
  superclasses: (argument_list) @unit.name) @definition.class
"#;
        let l = lang(r#"["class"]"#, "[]", "()", tags);
        assert_eq!(
            names(&l, "class Show(Maybe,\n           a): pass\n"),
            ["", "Show (Maybe, a)"]
        );
    }

    /// A language on the test grammar where a comment `#@ NAME` attaches to the
    /// definition `NAME`. Comments are not comments here, so that the text of one that
    /// stays in the module is part of the module's text.
    fn attaching(attach: &str) -> Language {
        let config = format!(
            r#"name = "synthetic"
files = []
ignore = []
normalization_version = 1
identifiers = ["identifier"]
comments = []
containers = ["class"]
transparent = ["module", "block", "decorated_definition", "expression_statement"]
widen_to = ["decorated_definition"]
merge_adjacent = ["function"]
keep_name = []
{attach}
"#
        );
        for_test("synthetic", TEST_GRAMMAR, &config, TAGS)
    }

    const ATTACH: &str = r#"[[attach]]
node = "comment"
name = '^#@ (\w+)'"#;

    fn lines(lang: &Language, src: &str) -> Vec<(String, u32, u32)> {
        analyze(lang, src.as_bytes())
            .defs
            .into_iter()
            .map(|d| (d.name, d.start_line, d.end_line))
            .collect()
    }

    fn owned(v: &[(&str, u32, u32)]) -> Vec<(String, u32, u32)> {
        v.iter().map(|&(n, a, b)| (n.to_string(), a, b)).collect()
    }

    fn text(lang: &Language, src: &str, index: usize) -> String {
        normalized_text(lang, src.as_bytes(), index, Idents::Keep).unwrap()
    }

    #[test]
    fn a_node_between_two_parts_of_a_run_attaches_and_does_not_split_it() {
        let l = attaching(ATTACH);
        let src = "def f(a): pass\n#@ f\ndef f(b): pass\n";
        assert_eq!(names(&l, src), ["", "f"]);
        let f = &analyze(&l, src.as_bytes()).defs[1];
        assert_eq!((f.start_line, f.end_line), (1, 3));
        assert_eq!((f.start_byte, f.end_byte as usize), (0, src.len() - 1));
        // Two such nodes naming the same definition are one stretch.
        let src = "def f(a): pass\n#@ f\n#@ f\ndef f(b): pass\n";
        assert_eq!(lines(&l, src), owned(&[("", 1, 4), ("f", 1, 4)]));
    }

    #[test]
    fn a_node_directly_before_or_after_attaches() {
        let l = attaching(ATTACH);
        let src = "#@ f\ndef f(): pass\ndef g(): pass\n#@ g\n";
        assert_eq!(
            lines(&l, src),
            owned(&[("", 1, 4), ("f", 1, 2), ("g", 3, 4)])
        );
        // Several before, and inside a container. (The grammar puts a comment before
        // the first statement of a class body outside the body.)
        let src = "class C:\n    x = 1\n    #@ m\n    #@ m\n    def m(self): pass\n";
        assert_eq!(
            lines(&l, src),
            owned(&[("", 1, 5), ("C", 1, 5), ("C.m", 3, 5)])
        );
    }

    #[test]
    fn a_node_between_two_definitions_of_its_name_joins_the_later() {
        // Classes do not merge, so the node sits after one and before the other.
        let l = attaching(ATTACH);
        let src = "class C: pass\n#@ C\nclass C: pass\n";
        assert_eq!(
            lines(&l, src),
            owned(&[("", 1, 3), ("C", 1, 1), ("C#2", 2, 3)])
        );
    }

    #[test]
    fn a_node_naming_a_distant_definition_stays_in_the_container() {
        let l = attaching(ATTACH);
        for src in [
            "#@ f\ndef g(): pass\ndef f(): pass\n",
            "def f(): pass\ndef g(): pass\n#@ f\n",
        ] {
            let defs = analyze(&l, src.as_bytes()).defs;
            assert!(
                defs.iter()
                    .filter(|d| d.name.starts_with('f'))
                    .all(|d| d.start_line == d.end_line),
                "{src:?}: {defs:?}"
            );
            assert!(text(&l, src, 0).contains("#@ f"), "{src:?}");
        }
        // A node naming another definition breaks a run.
        assert_eq!(
            names(&l, "def f(a): pass\n#@ g\ndef f(b): pass\ndef g(): pass\n"),
            ["", "f", "f#2", "g"]
        );
    }

    #[test]
    fn a_node_naming_nothing_stays() {
        let l = attaching(ATTACH);
        let src = "#@ h\ndef f(): pass\n# f\n";
        assert_eq!(lines(&l, src), owned(&[("", 1, 3), ("f", 2, 2)]));
        let module = text(&l, src, 0);
        assert!(
            module.contains("#@ h") && module.contains("# f"),
            "{module}"
        );
    }

    #[test]
    fn an_attached_node_is_in_the_definitions_text_and_not_the_containers() {
        let l = attaching(ATTACH);
        let src = "#@ f\ndef f(): pass\n";
        let module = text(&l, src, 0);
        assert!(!module.contains("#@"), "{module}");
        assert_eq!(module.matches("$hole").count(), 1, "{module}");
        let f = text(&l, src, 1);
        assert!(
            f.starts_with("(comment =\"#@ \" $self =\"\") (function_definition"),
            "{f}"
        );
        // Between two nodes, in source order, and still one hole in the container.
        let src = "def f(a): pass\n#@ f\ndef f(b): pass\n";
        let module = text(&l, src, 0);
        assert_eq!(module.matches("$hole").count(), 1, "{module}");
        assert!(!module.contains("#@"), "{module}");
        let f = text(&l, src, 1);
        let at = |s: &str| f.find(s).unwrap_or_else(|| panic!("{s} in {f}"));
        let comment = at("(comment =\"#@ \" $self =\"\")");
        assert!(at("(identifier =\"a\")") < comment && comment < at("(identifier =\"b\")"));
        // A different attached node is a different definition.
        let other = "#@ f\n#@ f\ndef f(): pass\n";
        assert_ne!(
            analyze(&l, "#@ f\ndef f(): pass\n".as_bytes()).defs[1].shape,
            analyze(&l, other.as_bytes()).defs[1].shape
        );
    }

    #[test]
    fn an_attached_nodes_name_is_written_as_self() {
        let l = attaching("[[attach]]\nnode = \"comment\"\nname = '^#@ *(\\w+) *(.*)'");
        let src = "#@ f  [x] \"q\" $self\ndef f(): pass\n";
        let full = "(comment =\"#@ \" $self =\"  [x] \\\"q\\\" $self\") \
                    (function_definition \"def\" $self (parameters \"(\" \")\") \":\" \
                    (block (pass_statement \"pass\")))";
        assert_eq!(text(&l, src, 1), full);
        assert_eq!(
            normalized_text(&l, src.as_bytes(), 1, Idents::Indexed).unwrap(),
            full
        );
        // Renamed, the same text; a literal `$self` in the text is not the placeholder.
        let renamed = "#@ g  [x] \"q\" $self\ndef g(): pass\n";
        let defs = |s: &str| analyze(&l, s.as_bytes()).defs;
        assert_eq!(defs(src)[1].shape, defs(renamed)[1].shape);
        assert_eq!(defs(src)[1].skeleton, defs(renamed)[1].skeleton);
        let literal = "#@ f $self\ndef f(): pass\n";
        assert_ne!(
            defs(literal)[1].shape,
            defs("#@ f f\ndef f(): pass\n")[1].shape
        );
        // A node that stays is written with its name as text.
        let stays = "#@ h x\ndef f(): pass\n";
        assert!(text(&l, stays, 0).contains("(comment =\"#@ h x\")"));
        // With keep_name, the attached node keeps its name as text too.
        let config_keep = "[[attach]]\nnode = \"comment\"\nname = '^#@ (\\w+)'";
        let k = for_test(
            "synthetic",
            TEST_GRAMMAR,
            &format!(
                "name = \"synthetic\"\nfiles = []\nignore = []\nnormalization_version = 1\n\
                 identifiers = [\"identifier\"]\ncomments = []\ncontainers = [\"class\"]\n\
                 transparent = [\"module\", \"block\"]\nwiden_to = []\n\
                 merge_adjacent = [\"function\"]\nkeep_name = [\"function\"]\n{config_keep}\n"
            ),
            TAGS,
        );
        assert!(
            text(&k, "#@ f\ndef f(): pass\n", 1).starts_with("(comment =\"#@ f\") "),
            "{}",
            text(&k, "#@ f\ndef f(): pass\n", 1)
        );
    }

    #[test]
    #[should_panic(expected = "languages/synthetic/language.toml: attach: ")]
    fn an_invalid_pattern_or_unknown_kind_fails_at_registry_build() {
        attaching("[[attach]]\nnode = \"comment\"\nname = '^#@ (\\w+'");
    }

    #[test]
    #[should_panic(expected = "attach: the grammar has no node kind \"coment\"")]
    fn an_unknown_attach_kind_fails_at_registry_build() {
        attaching("[[attach]]\nnode = \"coment\"\nname = '^#@ (\\w+)'");
    }

    #[test]
    #[should_panic(expected = "attach: the pattern \"^#@ \\\\w+\" has no capture group")]
    fn an_attach_pattern_without_a_capture_group_fails_at_registry_build() {
        attaching("[[attach]]\nnode = \"comment\"\nname = '^#@ \\w+'");
    }

    #[test]
    #[should_panic(expected = "attach: \"block\" is transparent")]
    fn a_transparent_attach_kind_fails_at_registry_build() {
        attaching("[[attach]]\nnode = \"block\"\nname = '(x)'");
    }

    #[test]
    fn many_attachable_nodes_are_analysed_quickly() {
        // Before the definition: this grammar's parse time grows quadratically with
        // comments after a definition, which is not what is measured here.
        let l = attaching(ATTACH);
        let mut src = "#@ g\n#@ f\n".repeat(50_000);
        src.push_str(&format!("#@ {}\n", "f".repeat(500_000)));
        src.push_str(&"#@ f\n".repeat(100_000));
        src.push_str("def f(a): pass\n");
        let start = std::time::Instant::now();
        let defs = analyze(&l, src.as_bytes()).defs;
        assert!(start.elapsed() < std::time::Duration::from_secs(30));
        assert_eq!((defs[1].start_line, defs[1].end_line), (100_002, 200_002));
    }

    /// A language on the test grammar where a `comment` above a definition leads it.
    fn leading() -> Language {
        let config = r#"name = "synthetic"
files = []
ignore = []
normalization_version = 1
identifiers = ["identifier"]
comments = ["comment"]
containers = ["class"]
transparent = ["module", "block"]
widen_to = []
merge_adjacent = []
keep_name = []
lead_comments = ["comment"]
"#;
        for_test("synthetic", TEST_GRAMMAR, config, TAGS)
    }

    #[test]
    fn a_comment_directly_above_leads_its_definition() {
        let l = leading();
        let src = "x = 1

# one
# two
def f(): pass
";
        assert_eq!(lines(&l, src), owned(&[("", 1, 5), ("f", 3, 5)]));
        let f = &analyze(&l, src.as_bytes()).defs[1];
        assert_eq!(f.start_byte as usize, src.find("# one").unwrap());
        // Inside a container too.
        let src = "class C:\n    # m\n    def m(self): pass\n";
        assert_eq!(
            lines(&l, src),
            owned(&[("", 1, 3), ("C", 1, 3), ("C.m", 2, 3)])
        );
        // Without lead_comments, the comment stays out of the span.
        let plain = lang(r#"["class"]"#, "[]", "", TAGS);
        assert_eq!(
            lines(&plain, "# c\ndef f(): pass\n"),
            owned(&[("", 1, 2), ("f", 2, 2)])
        );
    }

    #[test]
    fn a_blank_line_or_code_before_on_its_line_keeps_a_comment_out() {
        let l = leading();
        // A blank line ends the run: only the comment below it leads.
        let src = "# licence\n\n# f\ndef f(): pass\n";
        assert_eq!(lines(&l, src), owned(&[("", 1, 4), ("f", 3, 4)]));
        // A comment after code on its line belongs to that line.
        let src = "x = 1  # note\ndef f(): pass\n";
        assert_eq!(lines(&l, src), owned(&[("", 1, 2), ("f", 2, 2)]));
    }

    #[test]
    fn a_leading_comment_is_in_no_hash() {
        let l = leading();
        let a = analyze(&l, "# one\ndef f(): pass\n".as_bytes());
        let b = analyze(&l, "# two\ndef f(): pass\n".as_bytes());
        assert_eq!(a.defs[1].shape, b.defs[1].shape);
        assert_eq!(a.defs[0].shape, b.defs[0].shape);
    }

    #[test]
    #[should_panic(expected = "lead_comments: \"block\" is not one of comments")]
    fn a_lead_comment_kind_must_be_a_comment() {
        let config = "name = \"synthetic\"\nfiles = []\nignore = []\nnormalization_version = 1\n\
                      identifiers = [\"identifier\"]\ncomments = [\"comment\"]\ncontainers = []\n\
                      transparent = [\"module\"]\nwiden_to = []\nmerge_adjacent = []\n\
                      keep_name = []\nlead_comments = [\"block\"]\n";
        for_test("synthetic", TEST_GRAMMAR, config, TAGS);
    }

    #[test]
    fn containers_come_from_the_config() {
        let l = lang(r#"["function"]"#, "[]", "", TAGS);
        let src = "def outer():\n    def inner(): pass\nclass C:\n    def m(self): pass\n";
        assert_eq!(names(&l, src), ["", "outer", "outer.inner", "C"]);
    }
}
