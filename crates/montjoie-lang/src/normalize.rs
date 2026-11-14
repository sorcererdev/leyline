//! The normalised text of a definition, which is what its hashes are computed from.
//!
//! - A node with children is `(`, its kind, each kept child preceded by a space, `)`.
//!   An anonymous node with children has its kind written as a JSON string.
//! - A named node with no children is `(`, its kind, a space, `=` and its text as a
//!   JSON string, `)`; when its text is empty, `(` kind `)`.
//! - An anonymous token is its kind as a JSON string.
//! - Placeholders are bare: `$self` for the definition's own name nodes (unless its
//!   kind is in `keep_name`), `$hole` once for each nested addressable definition,
//!   `$missing` for a node the parser invented to recover from an error, and with
//!   [`Idents::Indexed`] `$1`, `$2`, ... for each identifier, numbered by the first
//!   occurrence of its text.
//! - Source inside a node with children that no child covers is written where it
//!   occurs as a space, `~` and a JSON string: it is the text of tokens the grammar
//!   hides, such as the literal parts of a string. Outside a node whose kind is in
//!   `verbatim`, such text that is only whitespace is layout and is dropped.
//! - Nodes whose kind is in `comments` are skipped.
//! - The language's [`Rule`](crate::Rule)s then apply: a node may be skipped, written
//!   as its child, written under another kind, or written as `(` kind ` ~` and its
//!   exact source text as a JSON string `)`; a token may be skipped; a leaf's text may
//!   be transformed (an empty result is written `(` kind `)`). Rules match the kind the
//!   grammar gives a node.
//! - Leaf and source text has `\r\n` and a lone `\r` turned into `\n`. Bytes that are
//!   not UTF-8 are written as U+FFFD in the text, but the hasher gets the raw bytes.
//! - A definition of several sibling nodes is their texts joined by a space.
//!
//! As a grammar, where `json` is a JSON string and `kind` a node kind:
//!
//! ```text
//! text        = item { " " item }                 one item per sibling node
//! item        = node | leaf | token | source | placeholder
//! node        = "(" ( kind | json ) { " " ( item | gap ) } ")"
//! leaf        = "(" kind [ " =" json ] ")"
//! token       = json
//! source      = "(" ( kind | json ) " ~" json ")"
//! gap         = "~" json
//! placeholder = "$self" | "$hole" | "$missing" | "$" digits
//! ```

use std::collections::{BTreeMap, BTreeSet};

use tree_sitter::{Node, TreeCursor};

use crate::extract::{DefNodes, Extraction, extract, parse};
use crate::hash::{Flavor, Hash, hasher};
use crate::registry::Language;
use crate::rules::{Decision, Rules};

/// How identifiers other than the definition's own name are written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Idents {
    /// As their text: the `shape` text.
    Keep,
    /// As `$1`, `$2`, ... by first occurrence: the `skeleton` text.
    Indexed,
}

/// The text that is hashed for definition `index` of this file, or None if out of range.
pub fn normalized_text(
    lang: &Language,
    source: &[u8],
    index: usize,
    idents: Idents,
) -> Option<String> {
    let tree = parse(lang, source);
    let extraction = extract(lang, source, &tree);
    let mut text = String::new();
    Walker::new(lang, source, &extraction, index)?.walk(idents, &mut text);
    Some(text)
}

/// The `shape` and `skeleton` hashes of definition `index`, which must be in range.
pub(crate) fn hashes(
    lang: &Language,
    source: &[u8],
    extraction: &Extraction,
    index: usize,
) -> (Hash, Hash) {
    let Some(walker) = Walker::new(lang, source, extraction, index) else {
        unreachable!("definition index {index} out of range");
    };
    let config = &lang.config;
    let mut shape = hasher(&config.name, config.normalization_version, Flavor::Shape);
    walker.walk(Idents::Keep, &mut shape);
    let mut skeleton = hasher(&config.name, config.normalization_version, Flavor::Skeleton);
    walker.walk(Idents::Indexed, &mut skeleton);
    (shape.finalize().into(), skeleton.finalize().into())
}

/// Where the normalised form goes: a `String` to read, or a hasher.
trait Sink {
    /// Structure: parentheses, spaces, kinds, placeholders, quoted kinds.
    fn put(&mut self, s: &str);
    /// The body of a leaf's JSON string, from its source bytes with line endings
    /// already normalised.
    fn put_leaf(&mut self, bytes: &[u8]);
}

impl Sink for String {
    fn put(&mut self, s: &str) {
        self.push_str(s);
    }

    fn put_leaf(&mut self, bytes: &[u8]) {
        for chunk in bytes.utf8_chunks() {
            escape_into(self, chunk.valid());
            if !chunk.invalid().is_empty() {
                self.push(char::REPLACEMENT_CHARACTER);
            }
        }
    }
}

impl Sink for blake3::Hasher {
    fn put(&mut self, s: &str) {
        self.update(s.as_bytes());
    }

    fn put_leaf(&mut self, bytes: &[u8]) {
        let mut escaped = String::new();
        for chunk in bytes.utf8_chunks() {
            escaped.clear();
            escape_into(&mut escaped, chunk.valid());
            self.update(escaped.as_bytes());
            self.update(chunk.invalid());
        }
    }
}

/// What the walker does with one node.
enum Step<'r> {
    /// Write nothing and do not descend.
    Skip,
    /// The node belongs to the nested definition at this index.
    Hole(u32),
    /// One of the definition's own name nodes.
    OwnName,
    /// A node the parser invented to recover from an error.
    Missing,
    /// An identifier, written as `$n` under [`Idents::Indexed`].
    Identifier,
    /// Write the node as its kind and its exact source text.
    Source,
    /// Write the node from this kind, its children and its text.
    Node(&'r str),
}

/// A node the walk has opened: its children are being written.
struct Frame<'t> {
    node: Node<'t>,
    /// How far its children cover it.
    from: usize,
    /// Whether its kind is in `verbatim`.
    verbatim: bool,
    /// How many levels the cursor went down to reach its first child: one, plus one
    /// for each node unwrapped on the way to it.
    levels: usize,
    /// Ids of its children that `KeepLoneTrailing` keeps.
    keep: Vec<usize>,
}

/// The walk over one definition's nodes.
struct Walker<'a, 't> {
    lang: &'a Language,
    rules: Rules<'a>,
    source: &'a [u8],
    def: &'a DefNodes<'t>,
    /// Node ids of the definition's own name, when they become `$self`.
    own_names: BTreeSet<usize>,
    /// Node ids of the nested definitions to the index of their definition.
    holes: BTreeMap<usize, u32>,
}

impl<'a, 't> Walker<'a, 't> {
    fn new(
        lang: &'a Language,
        source: &'a [u8],
        extraction: &'a Extraction<'t>,
        index: usize,
    ) -> Option<Self> {
        let kind = &extraction.defs.defs.get(index)?.kind;
        let def = extraction.nodes.get(index)?;
        let own_names = if lang.config.keep_name.contains(kind) {
            BTreeSet::new()
        } else {
            def.names.iter().map(Node::id).collect()
        };
        let holes = def
            .holes
            .iter()
            .flat_map(|&h| {
                extraction.nodes[h as usize]
                    .nodes
                    .iter()
                    .map(move |n| (n.id(), h))
            })
            .collect();
        Some(Walker {
            lang,
            rules: Rules::new(&lang.config),
            source,
            def,
            own_names,
            holes,
        })
    }

    /// The decision for one node. Every per-node rule belongs here. Returns the node
    /// to write, which `Unwrap` rules may have replaced by a descendant, how many
    /// nodes were unwrapped to reach it, and what to do with it. `parent` is the
    /// node's parent when known; `keep` the ids of tokens that `DropToken` spares.
    fn step(
        &self,
        mut node: Node<'t>,
        mut parent: Option<Node<'t>>,
        keep: &[usize],
    ) -> (Node<'t>, usize, Step<'a>) {
        let config = &self.lang.config;
        let mut unwrapped = 0;
        let step = loop {
            if let Some(&h) = self.holes.get(&node.id()) {
                break Step::Hole(h);
            } else if self.own_names.contains(&node.id()) {
                break Step::OwnName;
            } else if node.is_missing() {
                break Step::Missing;
            } else if self.rules.is_comment(node) {
                break Step::Skip;
            }
            match self.rules.decide(node, parent) {
                Decision::Source => break Step::Source,
                Decision::Drop => break Step::Skip,
                Decision::Unwrap(child) => {
                    parent = Some(node);
                    node = child;
                    unwrapped += 1;
                }
                Decision::Keep(alias) => {
                    if config.identifiers.iter().any(|k| k == node.kind()) {
                        break Step::Identifier;
                    } else if !node.is_named()
                        && node.child_count() == 0
                        && self.rules.drops_token(node.kind())
                        && !keep.contains(&node.id())
                    {
                        break Step::Skip;
                    }
                    break Step::Node(alias.unwrap_or(node.kind()));
                }
            }
        };
        (node, unwrapped, step)
    }

    fn is_verbatim(&self, node: Node) -> bool {
        self.lang.config.verbatim.iter().any(|k| k == node.kind())
    }

    /// Writes the normalised form to `sink`, iteratively so that depth costs no stack.
    fn walk(&self, idents: Idents, sink: &mut impl Sink) {
        let mut state = State {
            idents,
            holes_written: BTreeSet::new(),
            identifiers: BTreeMap::new(),
        };
        for (i, &top) in self.def.nodes.iter().enumerate() {
            if i > 0 {
                sink.put(" ");
            }
            let mut cursor = top.walk();
            // The open nodes, from the outermost.
            let mut frames: Vec<Frame> = Vec::new();
            let mut descend = self.visit(&mut cursor, None, &[], false, &mut state, sink);
            loop {
                if let Some((node, unwrapped)) = descend {
                    // `visit` has moved the cursor down to `node`.
                    frames.push(Frame {
                        node,
                        from: node.start_byte(),
                        verbatim: self.is_verbatim(node),
                        levels: unwrapped + 1,
                        keep: self.rules.kept_tokens(node),
                    });
                    // `visit` descends only into a node with children.
                    cursor.goto_first_child();
                } else {
                    while !frames.is_empty() {
                        if cursor.goto_next_sibling() {
                            break;
                        }
                        let Some(frame) = frames.pop() else { break };
                        cursor.goto_parent();
                        self.write_gap(frame.from, frame.node.end_byte(), frame.verbatim, sink);
                        sink.put(")");
                        for _ in 1..frame.levels {
                            cursor.goto_parent();
                        }
                    }
                }
                let Some(frame) = frames.last_mut() else {
                    break;
                };
                let node = cursor.node();
                self.write_gap(frame.from, node.start_byte(), frame.verbatim, sink);
                frame.from = node.end_byte().max(frame.from);
                descend = self.visit(
                    &mut cursor,
                    Some(frame.node),
                    &frame.keep,
                    true,
                    &mut state,
                    sink,
                );
            }
        }
    }

    /// Writes the source between `from` and `to` that no child node covers, as a
    /// space and `~` and a JSON string. Such text comes from tokens the grammar hides,
    /// such as the literal parts of a string. Unless `verbatim`, text that is only
    /// whitespace is layout and is not written.
    fn write_gap(&self, from: usize, to: usize, verbatim: bool, sink: &mut impl Sink) {
        let Some(gap) = self.source.get(from..to) else {
            return;
        };
        if gap.is_empty() || (!verbatim && gap.iter().all(u8::is_ascii_whitespace)) {
            return;
        }
        sink.put(" ~\"");
        sink.put_leaf(&normalize_line_endings(gap));
        sink.put("\"");
    }

    /// Writes the cursor's node, preceded by a space if `spaced` and anything is
    /// written. When the walk should descend, returns the node whose children it has
    /// opened, with the cursor moved down to it, and how many nodes were unwrapped to
    /// reach it.
    fn visit(
        &self,
        cursor: &mut TreeCursor<'t>,
        parent: Option<Node<'t>>,
        keep: &[usize],
        spaced: bool,
        state: &mut State<'a>,
        sink: &mut impl Sink,
    ) -> Option<(Node<'t>, usize)> {
        let space = if spaced { " " } else { "" };
        let (node, unwrapped, step) = self.step(cursor.node(), parent, keep);
        match step {
            Step::Skip => {}
            Step::Hole(h) => {
                if state.holes_written.insert(h) {
                    sink.put(space);
                    sink.put("$hole");
                }
            }
            Step::OwnName => {
                sink.put(space);
                sink.put("$self");
            }
            Step::Missing => {
                sink.put(space);
                sink.put("$missing");
            }
            Step::Identifier if state.idents == Idents::Indexed => {
                let next = state.identifiers.len() + 1;
                let n = *state
                    .identifiers
                    .entry(&self.source[node.byte_range()])
                    .or_insert(next);
                sink.put(space);
                sink.put(&format!("${n}"));
            }
            Step::Source => {
                sink.put(space);
                sink.put("(");
                put_kind(node, node.kind(), sink);
                sink.put(" ~\"");
                sink.put_leaf(&normalize_line_endings(&self.source[node.byte_range()]));
                sink.put("\")");
            }
            Step::Identifier => {
                sink.put(space);
                self.write_node(node, node.kind(), sink);
            }
            Step::Node(kind) => {
                sink.put(space);
                if node.child_count() > 0
                    && unwrapped > 0
                    && !self.descend_unwrapped(cursor, node, unwrapped)
                {
                    // Cannot happen while `Unwrap` picks the one named child that is
                    // not a comment; if it did, the node is written as it is.
                    let node = cursor.node();
                    return self
                        .write_node(node, node.kind(), sink)
                        .then_some((node, 0));
                }
                if self.write_node(node, kind, sink) {
                    return Some((node, unwrapped));
                }
            }
        }
        None
    }

    /// Moves `cursor` down `levels` unwrapped nodes, at each level to the one named
    /// child that is not a comment, and returns whether it reached `target`. If not,
    /// the cursor is left where it started.
    fn descend_unwrapped(
        &self,
        cursor: &mut TreeCursor<'t>,
        target: Node<'t>,
        levels: usize,
    ) -> bool {
        let start = cursor.node().id();
        let mut down = 0;
        let reached = 'walk: {
            for _ in 0..levels {
                if !cursor.goto_first_child() {
                    break 'walk false;
                }
                down += 1;
                while !cursor.node().is_named() || self.rules.is_comment(cursor.node()) {
                    if !cursor.goto_next_sibling() {
                        break 'walk false;
                    }
                }
            }
            cursor.node().id() == target.id()
        };
        if !reached {
            for _ in 0..down {
                cursor.goto_parent();
            }
            debug_assert_eq!(cursor.node().id(), start);
        }
        reached
    }

    /// Writes a node under `kind` by the plain rules and `LeafText`; returns whether
    /// it opened a list of children.
    fn write_node(&self, node: Node, kind: &str, sink: &mut impl Sink) -> bool {
        if node.child_count() > 0 {
            sink.put("(");
            put_kind(node, kind, sink);
            true
        } else if node.is_named() {
            sink.put("(");
            sink.put(kind);
            let text = normalize_line_endings(&self.source[node.byte_range()]);
            let text = self.rules.leaf_text(node.kind(), text);
            if !text.is_empty() {
                sink.put(" =\"");
                sink.put_leaf(&text);
                sink.put("\"");
            }
            sink.put(")");
            false
        } else {
            sink.put(&json_string(kind));
            false
        }
    }
}

/// A named node's kind bare; an anonymous one's as a JSON string.
fn put_kind(node: Node, kind: &str, sink: &mut impl Sink) {
    if node.is_named() {
        sink.put(kind);
    } else {
        sink.put(&json_string(kind));
    }
}

/// What one walk accumulates.
struct State<'s> {
    idents: Idents,
    holes_written: BTreeSet<u32>,
    /// Identifier text to its number, under [`Idents::Indexed`].
    identifiers: BTreeMap<&'s [u8], usize>,
}

/// `\r\n` and a lone `\r` become `\n`.
fn normalize_line_endings(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut iter = bytes.iter().peekable();
    while let Some(&b) = iter.next() {
        if b == b'\r' {
            iter.next_if_eq(&&b'\n');
            out.push(b'\n');
        } else {
            out.push(b);
        }
    }
    out
}

fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    escape_into(&mut out, s);
    out.push('"');
    out
}

/// Appends `s` escaped as the inside of a JSON string.
fn escape_into(out: &mut String, s: &str) {
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c < ' ' || c == '\u{7f}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Idents, normalized_text};
    use crate::extract::analyze;
    use crate::registry::{Language, by_name, for_test};

    const TAGS: &str = r#"
(class_definition name: (identifier) @name) @definition.class
(function_definition name: (identifier) @name) @definition.function
"#;

    /// A language on the Python grammar with the given `keep_name` and `merge_adjacent`.
    fn lang(keep_name: &str, merge_adjacent: &str) -> Language {
        let config = format!(
            r#"name = "synthetic"
files = []
ignore = []
normalization_version = 1
identifiers = ["identifier"]
comments = ["comment"]
containers = ["class"]
transparent = ["module", "block", "decorated_definition", "expression_statement"]
widen_to = ["decorated_definition"]
merge_adjacent = {merge_adjacent}
keep_name = {keep_name}
"#
        );
        for_test("synthetic", "python", &config, TAGS)
    }

    /// A language on the Python grammar with no rules but these.
    fn with_rules(rules: &str) -> Language {
        let config = format!(
            r#"name = "synthetic"
files = []
ignore = []
normalization_version = 1
identifiers = ["identifier"]
comments = ["comment"]
containers = ["class"]
transparent = ["module", "block", "decorated_definition", "expression_statement"]
widen_to = ["decorated_definition"]
merge_adjacent = []
keep_name = []
{rules}"#
        );
        for_test("synthetic", "python", &config, TAGS)
    }

    /// The module's text under `rules`.
    fn module(rules: &str, src: &str) -> String {
        text(&with_rules(rules), src, 0, Idents::Keep)
    }

    fn text(lang: &Language, src: &str, index: usize, idents: Idents) -> String {
        normalized_text(lang, src.as_bytes(), index, idents).unwrap()
    }

    #[test]
    fn keep_name_keeps_the_own_name_as_an_identifier() {
        let l = lang(r#"["function"]"#, "[]");
        let src = "def f(a):\n    return a\n";
        let t = text(&l, src, 1, Idents::Keep);
        assert!(
            t.contains("(identifier =\"f\")") && !t.contains("$self"),
            "{t}"
        );
        // Under Indexed it is numbered like any identifier, first.
        let t = text(&l, src, 1, Idents::Indexed);
        assert!(t.contains("\"def\" $1 (parameters \"(\" $2"), "{t}");
        let other = lang("[]", "[]");
        assert!(text(&other, src, 1, Idents::Keep).contains("\"def\" $self "));
    }

    #[test]
    fn a_merged_definition_is_its_nodes_joined_and_one_hole() {
        let l = lang("[]", r#"["function"]"#);
        let src = "def f(a): pass\n# between\ndef f(b): pass\n";
        assert_eq!(analyze(&l, src.as_bytes()).defs.len(), 2);
        let one = |p: &str| {
            format!(
                "(function_definition \"def\" $self (parameters \"(\" (identifier =\"{p}\") \")\") \":\" (block (pass_statement \"pass\")))"
            )
        };
        assert_eq!(
            text(&l, src, 1, Idents::Keep),
            format!("{} {}", one("a"), one("b"))
        );
        assert_eq!(text(&l, src, 0, Idents::Keep), "(module $hole)");
    }

    #[test]
    fn invalid_index_is_none() {
        let l = lang("[]", "[]");
        assert_eq!(normalized_text(&l, b"X = 1\n", 1, Idents::Keep), None);
    }

    fn py() -> &'static Language {
        by_name("python").unwrap()
    }

    fn shape(src: &str) -> crate::hash::Hash {
        analyze(py(), src.as_bytes()).defs[1].shape
    }

    #[test]
    fn hidden_text_inside_a_node_is_kept() {
        // A string with an escape sequence: its literal parts are hidden tokens.
        assert_ne!(shape("X = 'hello\\n'\n"), shape("X = 'bye\\n'\n"));
        assert_ne!(shape("X = 'a \\n'\n"), shape("X = 'a\\n'\n"));
        let t = text(py(), "X = 'hi\\n'\n", 1, Idents::Keep);
        assert!(
            t.contains("(string_content ~\"hi\" (escape_sequence"),
            "{t}"
        );
    }

    #[test]
    fn source_text_cannot_forge_structure_or_placeholders() {
        let t = text(py(), "X = '$hole \") ('\n", 1, Idents::Keep);
        assert!(
            t.contains(r#"(string_content ="$hole \") (")"#),
            "quotes inside leaf text are escaped: {t}"
        );
        assert_ne!(shape("X = '$self'\n"), shape("X = X\n"));
        assert_ne!(shape("X = 'a\\\\'\n"), shape("X = 'a\\''\n"));
    }

    #[test]
    fn line_endings_in_leaves_are_normalised_but_escapes_are_not() {
        assert_eq!(shape("X = '''a\rb'''\n"), shape("X = '''a\nb'''\n"));
        assert_ne!(shape("X = '''a\\rb'''\n"), shape("X = '''a\nb'''\n"));
    }

    #[test]
    fn verbatim_comes_from_the_config() {
        // Without `verbatim`, whitespace-only uncovered text is layout.
        let l = lang("[]", "[]");
        let t = text(&l, "X = ' \\n'\n", 0, Idents::Keep);
        assert!(t.contains("(string_content (escape_sequence"), "{t}");
        // Python lists `string_content`: the same text is kept exactly.
        let t = text(py(), "X = ' \\n'\n", 1, Idents::Keep);
        assert!(t.contains("(string_content ~\" \" (escape_sequence"), "{t}");
    }

    #[test]
    fn whitespace_in_a_format_specifier_is_kept() {
        assert_ne!(shape("X = f'{x:{w} }'\n"), shape("X = f'{x:{w}}'\n"));
    }

    #[test]
    fn a_named_leaf_marks_its_text_and_a_token_does_not() {
        assert_eq!(
            module("", "pass\nx\n"),
            r#"(module (pass_statement "pass") (expression_statement (identifier ="x")))"#
        );
    }

    #[test]
    fn a_missing_node_is_a_placeholder() {
        let l = with_rules("");
        let t = text(&l, "def f(:\n    pass\n", 1, Idents::Keep);
        assert!(t.contains(r#"(parameters "(" $missing)"#), "{t}");
        assert_ne!(t, text(&l, "def f():\n    pass\n", 1, Idents::Keep));
    }

    #[test]
    fn uncovered_text_is_kept_before_between_and_after_children() {
        let t = text(py(), "X = 'a\\\nb'\n", 1, Idents::Keep);
        assert!(
            t.contains(r#"(string_content ~"a" (escape_sequence ="\\\n") ~"b")"#),
            "{t}"
        );
    }

    const DROP_COMMA: &str = r#"
[[rules]]
kind = "drop_token"
tokens = [","]
"#;

    #[test]
    fn drop_token_skips_only_those_tokens() {
        let t = module(DROP_COMMA, "f(a, b)\n");
        assert!(
            t.contains(r#"(argument_list "(" (identifier ="a") (identifier ="b") ")")"#),
            "{t}"
        );
    }

    #[test]
    fn keep_lone_trailing_keeps_a_token_that_ends_a_one_item_list() {
        let rules = format!(
            r#"{DROP_COMMA}
[[rules]]
kind = "keep_lone_trailing"
token = ","
parents = ["subscript", "case_clause"]
"#
        );
        let t = module(&rules, "x[a,]\n");
        assert!(t.contains(r#"(identifier ="a") "," "]""#), "{t}");
        // Not when it is one of several, or an item follows it.
        assert!(!module(&rules, "x[a, b,]\n").contains(r#"",""#));
        assert!(!module(&rules, "x[a, b]\n").contains(r#"",""#));
        // Nor outside the listed parents.
        assert!(!module(&rules, "f(a,)\n").contains(r#"",""#));
        // A node in another field ends the list: a guard after a pattern.
        let src = "match x:\n    case a, if b:\n        pass\n";
        assert!(module(&rules, src).contains(r#""," (if_clause"#));
        let src = "match x:\n    case a, b:\n        pass\n";
        assert!(!module(&rules, src).contains(r#"",""#));
    }

    #[test]
    fn drop_node_needs_every_condition() {
        let only = r#"
[[rules]]
kind = "drop_node"
node = "expression_statement"
only_child = "string"
"#;
        assert_eq!(module(only, "'a'  # c\n"), "(module)");
        assert_ne!(module(only, "'a' + b\n"), "(module)");
        let unless = format!("{only}unless_descendant = \"interpolation\"\n");
        assert_eq!(module(&unless, "'a'\n"), "(module)");
        assert_ne!(module(&unless, "f'{a}'\n"), "(module)");
        let empty = r#"
[[rules]]
kind = "drop_node"
node = "argument_list"
empty = true
"#;
        assert!(!module(empty, "f()\n").contains("argument_list"));
        assert!(module(empty, "f(a)\n").contains("argument_list"));
        assert!(!module(empty, "f(  # c\n)\n").contains("argument_list"));
        let parent = format!("{empty}parent = \"class_definition\"\n");
        assert!(module(&parent, "f()\n").contains("argument_list"));
        let l = with_rules(&parent);
        let t = text(&l, "class C(): pass\n", 1, Idents::Keep);
        assert!(!t.contains("argument_list"), "{t}");
    }

    const UNWRAP: &str = r#"
[[rules]]
kind = "unwrap"
node = "parenthesized_expression"
"#;

    #[test]
    fn unwrap_writes_the_sole_child_repeatedly() {
        assert_eq!(module(UNWRAP, "((a  # c\n))\n"), module(UNWRAP, "a\n"));
        assert_eq!(
            module(UNWRAP, "((a + b)).c\n"),
            r#"(module (expression_statement (attribute (binary_operator (identifier ="a") "+" (identifier ="b")) "." (identifier ="c"))))"#
        );
        // The walk carries on correctly after an unwrapped node with children.
        assert_eq!(
            module(UNWRAP, "f(((a + b)), c)\n"),
            module(UNWRAP, "f(a + b, c)\n")
        );
        // The child is still subject to every other decision.
        let l = with_rules(UNWRAP);
        let t = text(&l, "def f(): return ((a))\n", 1, Idents::Indexed);
        assert!(t.contains(r#""return" $1)"#), "{t}");
    }

    #[test]
    fn unwrap_conditions_are_honoured() {
        let unless = format!("{UNWRAP}unless_child = [\"named_expression\"]\n");
        assert!(module(&unless, "x = (y := 1)\n").contains("parenthesized_expression"));
        assert!(!module(&unless, "x = (y)\n").contains("parenthesized_expression"));
        let token = r#"
[[rules]]
kind = "unwrap"
node = "tuple_pattern"
unless_token = ","
"#;
        assert!(!module(token, "(a) = b\n").contains("tuple_pattern"));
        assert!(module(token, "(a,) = b\n").contains("tuple_pattern"));
        let parent = format!("{UNWRAP}parent = \"if_statement\"\n");
        assert!(!module(&parent, "if (a): pass\n").contains("parenthesized_expression"));
        assert!(module(&parent, "x = (a)\n").contains("parenthesized_expression"));
    }

    #[test]
    fn alias_renames_the_kind() {
        let rules = r#"
[[rules]]
kind = "alias"
node = "tuple"
as = "expression_list"
"#;
        assert_eq!(
            module(rules, "(a, b)\n"),
            r#"(module (expression_statement (expression_list "(" (identifier ="a") "," (identifier ="b") ")")))"#
        );
    }

    #[test]
    fn leaf_text_transforms_only_its_leaves() {
        let rules = r#"
[[rules]]
kind = "leaf_text"
node = "string_start"
remove_chars = "'\""
lowercase = true

[[rules]]
kind = "leaf_text"
node = "string_end"
clear = true
"#;
        assert_eq!(
            module(rules, "RB'''A'''\n"),
            r#"(module (expression_statement (string (string_start ="rb") (string_content ="A") (string_end))))"#
        );
    }

    #[test]
    fn source_writes_the_exact_text_when_the_token_is_there() {
        let rules = r#"
[[rules]]
kind = "source"
node = "interpolation"
with_token = "="
"#;
        let t = module(rules, "f'{ a = }'\n");
        assert!(t.contains(r#"(interpolation ~"{ a = }")"#), "{t}");
        let t = module(rules, "f'{a == b}'\n");
        assert!(
            t.contains(r#"(interpolation "{" (comparison_operator"#),
            "{t}"
        );
    }

    #[test]
    fn deep_unwrapping_does_not_overflow_the_stack() {
        let src = format!("X = {}1{}\n", "(".repeat(20_000), ")".repeat(20_000));
        let handle = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || text(py(), &src, 1, Idents::Keep))
            .unwrap();
        assert_eq!(
            handle.join().unwrap(),
            r#"(assignment $self "=" (integer ="1"))"#
        );
    }

    #[test]
    #[should_panic(expected = "the grammar has no node kind \"parenthesised_expression\"")]
    fn a_rule_naming_an_unknown_kind_is_rejected() {
        with_rules("[[rules]]\nkind = \"unwrap\"\nnode = \"parenthesised_expression\"\n");
    }

    #[test]
    fn unknown_rule_fields_are_rejected() {
        let bad = "[[rules]]\nkind = \"unwrap\"\nnode = \"tuple\"\nbogus = 1\n";
        let config = format!(
            "name = \"x\"\nfiles = []\nignore = []\nnormalization_version = 1\nidentifiers = []\ncomments = []\ncontainers = []\ntransparent = []\nwiden_to = []\nmerge_adjacent = []\nkeep_name = []\n{bad}"
        );
        assert!(toml::from_str::<crate::LanguageConfig>(&config).is_err());
        let good = config.replace("bogus = 1\n", "");
        assert!(toml::from_str::<crate::LanguageConfig>(&good).is_ok());
    }

    #[test]
    fn source_matches_a_named_child_too() {
        let rules = r#"
[[rules]]
kind = "source"
node = "interpolation"
with_child = "named_expression"
"#;
        let t = module(rules, "f'{x:= 1}'\n");
        assert!(t.contains(r#"(interpolation ~"{x:= 1}")"#), "{t}");
        let t = module(rules, "f'{(x := 1)}'\n");
        assert!(
            t.contains(r#"(interpolation "{" (parenthesized_expression"#),
            "{t}"
        );
    }

    #[test]
    #[should_panic(expected = "needs with_token or with_child")]
    fn a_source_rule_needs_a_condition() {
        with_rules("[[rules]]\nkind = \"source\"\nnode = \"interpolation\"\n");
    }

    #[test]
    fn a_failed_unwrap_descent_stops_and_leaves_the_cursor() {
        use crate::extract::{extract, parse};
        let l = with_rules(UNWRAP);
        let src = b"((a))\n";
        let tree = parse(&l, src);
        let extraction = extract(&l, src, &tree);
        let walker = super::Walker::new(&l, src, &extraction, 0).unwrap();
        let outer = tree.root_node().child(0).unwrap().child(0).unwrap();
        assert_eq!(outer.kind(), "parenthesized_expression");
        let a = outer.named_child(0).unwrap().named_child(0).unwrap();
        let mut cursor = outer.walk();
        // Too few levels, too many, and a target that is not on the way: all refused.
        assert!(!walker.descend_unwrapped(&mut cursor, a, 1));
        assert!(!walker.descend_unwrapped(&mut cursor, a, 3));
        assert!(!walker.descend_unwrapped(&mut cursor, outer, 2));
        assert_eq!(cursor.node().id(), outer.id());
        assert!(walker.descend_unwrapped(&mut cursor, a, 2));
        assert_eq!(cursor.node().id(), a.id());
    }
}
