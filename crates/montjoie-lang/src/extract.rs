//! Finding the addressable definitions of a source file.

use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::ops::ControlFlow;

use tree_sitter::{
    Node, ParseOptions, ParseState, Parser, QueryCursor, QueryCursorOptions, QueryCursorState,
    StreamingIterator, Tree,
};

use crate::budget::{Budget, Meter, OverBudget};

use crate::config::LanguageConfig;
use crate::hash::Hash;
use crate::normalize;
use crate::registry::Language;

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
    let meter = Meter::new(budget);
    meter.check()?;
    let tree = parse(lang, source, budget)?;
    meter.check()?;
    let extraction = extract(lang, source, &tree, &meter)?;
    let mut hashes: Vec<(Hash, Hash)> = Vec::with_capacity(extraction.defs.defs.len());
    for i in 0..extraction.defs.defs.len() {
        meter.check()?;
        hashes.push(normalize::hashes(lang, source, &extraction, i, &meter)?);
    }
    let mut defs = extraction.defs;
    for (def, (shape, skeleton)) in defs.defs.iter_mut().zip(hashes) {
        def.shape = shape;
        def.skeleton = skeleton;
    }
    Ok(defs)
}

/// The tree-sitter nodes behind one [`Definition`].
pub(crate) struct DefNodes<'t> {
    /// One or more sibling nodes, in source order; the root for the module.
    pub nodes: Vec<Node<'t>>,
    /// The nodes of the definition's own name; empty for the module.
    pub names: Vec<Node<'t>>,
    /// Indices into [`FileDefs::defs`] of the definitions directly inside this one.
    pub holes: Vec<u32>,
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

    let mut defs = vec![Definition {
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
    }];
    let mut nodes = vec![DefNodes {
        nodes: vec![root],
        names: Vec::new(),
        holes: Vec::new(),
    }];
    // Widened and captured node ids to the definition they belong to.
    let mut owner: BTreeMap<usize, u32> = BTreeMap::new();
    // Parent index to its latest child and that child's own name, for merging.
    let mut last_child: BTreeMap<u32, (u32, String)> = BTreeMap::new();
    // (parent, own name) to how many siblings have that name so far.
    let mut seen: BTreeMap<(u32, String), u32> = BTreeMap::new();
    // Ancestor node ids to the addressable status of the chain above and at them.
    let mut chains: HashMap<usize, Chain> = HashMap::new();

    for c in candidates {
        meter.tick()?;
        let Some(parent) =
            addressable_parent(config, root, c.node, &owner, &defs, &ancestry, &mut chains)
        else {
            continue;
        };
        if let Some(&(prev, ref prev_name)) = last_child.get(&parent)
            && *prev_name == c.name
            && merges(
                config,
                &defs[prev as usize],
                &nodes[prev as usize],
                &c,
                &ancestry,
            )
        {
            let (def, def_nodes) = (&mut defs[prev as usize], &mut nodes[prev as usize]);
            def.end_byte = to_u32(c.node.end_byte());
            def.end_line = end_line(c.node);
            def.partial |= c.node.has_error();
            def_nodes.nodes.push(c.node);
            def_nodes.names.extend(c.names);
            owner.insert(c.node.id(), prev);
            owner.insert(c.captured.id(), prev);
            continue;
        }

        let count = seen.entry((parent, c.name.clone())).or_insert(0);
        *count += 1;
        let parent_name = &defs[parent as usize].name;
        let mut name = if parent_name.is_empty() {
            c.name.clone()
        } else {
            format!("{parent_name}.{}", c.name)
        };
        if *count > 1 {
            name = format!("{name}#{count}");
        }

        let index = to_u32(defs.len());
        defs.push(Definition {
            name,
            kind: c.kind,
            parent: Some(parent),
            start_byte: to_u32(c.node.start_byte()),
            end_byte: to_u32(c.node.end_byte()),
            start_line: to_u32(c.node.start_position().row + 1),
            end_line: end_line(c.node),
            partial: c.node.has_error(),
            shape: Hash([0; 32]),
            skeleton: Hash([0; 32]),
        });
        nodes.push(DefNodes {
            nodes: vec![c.node],
            names: c.names,
            holes: Vec::new(),
        });
        nodes[parent as usize].holes.push(index);
        owner.insert(c.node.id(), index);
        owner.insert(c.captured.id(), index);
        last_child.insert(parent, (index, c.name));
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
                });
                if child.child_count() > 0 {
                    open.push(i);
                }
            }
            let mut next_kept = NONE;
            for i in (first..self.nodes.len()).rev() {
                self.records[i].next_kept = next_kept;
                let child = self.nodes[i];
                if child.is_named() && !config.comments.iter().any(|k| k == child.kind()) {
                    next_kept = i as u32;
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
        let id = node.id();
        let at = self.index.binary_search_by_key(&id, |&(k, _)| k).ok()?;
        Some(&self.records[self.index[at].1 as usize])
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
}

/// Every `definition.*` match with a name, widened, outermost first and in source order.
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

/// Whether `c`, of the same name, continues the run of siblings ending at `prev`.
fn merges<'t>(
    config: &LanguageConfig,
    prev: &Definition,
    prev_nodes: &DefNodes<'t>,
    c: &Candidate<'t>,
    ancestry: &Ancestry<'t>,
) -> bool {
    if prev.kind != c.kind || !config.merge_adjacent.contains(&c.kind) {
        return false;
    }
    let next = prev_nodes
        .nodes
        .last()
        .and_then(|&n| ancestry.next_kept(n, config));
    next.is_some_and(|n| n.id() == c.node.id())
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
    use crate::registry::{Language, TEST_GRAMMAR, for_test};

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

    #[test]
    fn containers_come_from_the_config() {
        let l = lang(r#"["function"]"#, "[]", "", TAGS);
        let src = "def outer():\n    def inner(): pass\nclass C:\n    def m(self): pass\n";
        assert_eq!(names(&l, src), ["", "outer", "outer.inner", "C"]);
    }
}
