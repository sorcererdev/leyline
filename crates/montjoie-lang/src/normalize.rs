//! The normalised text of a definition, which is what its hashes are computed from.
//!
//! - A node with children is `(`, its kind, each kept child preceded by a space, `)`.
//!   An anonymous node with children has its kind written as a JSON string.
//! - A named node with no children is `(`, its kind, a space, its text as a JSON
//!   string, `)`; when its text is empty, `(` kind `)`.
//! - An anonymous token is its kind as a JSON string.
//! - Placeholders are bare: `$self` for the definition's own name nodes (unless its
//!   kind is in `keep_name`), `$hole` once for each nested addressable definition, and
//!   with [`Idents::Indexed`] `$1`, `$2`, ... for each identifier, numbered by the first
//!   occurrence of its text.
//! - Source inside a node with children that no child covers is written where it
//!   occurs as a space, `~` and a JSON string: it is the text of tokens the grammar
//!   hides, such as the literal parts of a string. Outside a node whose kind is in
//!   `verbatim`, such text that is only whitespace is layout and is dropped.
//! - Nodes whose kind is in `comments` are skipped.
//! - Leaf text has `\r\n` and a lone `\r` turned into `\n`. Bytes that are not UTF-8
//!   are written as U+FFFD in the text, but the hasher gets the raw bytes.
//! - A definition of several sibling nodes is their texts joined by a space.

use std::collections::{BTreeMap, BTreeSet};

use tree_sitter::Node;

use crate::extract::{DefNodes, Extraction, extract, parse};
use crate::hash::{Flavor, Hash, hasher};
use crate::registry::Language;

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
enum Step {
    /// Write nothing and do not descend.
    Skip,
    /// The node belongs to the nested definition at this index.
    Hole(u32),
    /// One of the definition's own name nodes.
    OwnName,
    /// An identifier, written as `$n` under [`Idents::Indexed`].
    Identifier,
    /// Write the node from its kind, children and text.
    Node,
}

/// The walk over one definition's nodes.
struct Walker<'a, 't> {
    lang: &'a Language,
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
            source,
            def,
            own_names,
            holes,
        })
    }

    /// The decision for one node. Every per-node rule belongs here.
    fn step(&self, node: Node) -> Step {
        let config = &self.lang.config;
        if let Some(&h) = self.holes.get(&node.id()) {
            Step::Hole(h)
        } else if self.own_names.contains(&node.id()) {
            Step::OwnName
        } else if config.comments.iter().any(|k| k == node.kind()) {
            Step::Skip
        } else if config.identifiers.iter().any(|k| k == node.kind()) {
            Step::Identifier
        } else {
            Step::Node
        }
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
            // For each open node, from the outermost: how far its children cover it,
            // and whether its kind is in `verbatim`.
            let mut covered: Vec<(usize, bool)> = Vec::new();
            let mut descend = self.visit(top, false, &mut state, sink);
            loop {
                if descend {
                    // `visit` descends only into a node with children.
                    let node = cursor.node();
                    covered.push((node.start_byte(), self.is_verbatim(node)));
                    cursor.goto_first_child();
                } else {
                    while let Some(&(from, verbatim)) = covered.last() {
                        if cursor.goto_next_sibling() {
                            break;
                        }
                        cursor.goto_parent();
                        covered.pop();
                        self.write_gap(from, cursor.node().end_byte(), verbatim, sink);
                        sink.put(")");
                    }
                    if covered.is_empty() {
                        break;
                    }
                }
                let node = cursor.node();
                if let Some((from, verbatim)) = covered.last_mut() {
                    self.write_gap(*from, node.start_byte(), *verbatim, sink);
                    *from = node.end_byte().max(*from);
                }
                descend = self.visit(node, true, &mut state, sink);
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

    /// Writes `node`, preceded by a space if `spaced` and anything is written. Returns
    /// whether the walk should descend into its children, which it has opened.
    fn visit(&self, node: Node, spaced: bool, state: &mut State<'a>, sink: &mut impl Sink) -> bool {
        let space = if spaced { " " } else { "" };
        match self.step(node) {
            Step::Skip => false,
            Step::Hole(h) => {
                if state.holes_written.insert(h) {
                    sink.put(space);
                    sink.put("$hole");
                }
                false
            }
            Step::OwnName => {
                sink.put(space);
                sink.put("$self");
                false
            }
            Step::Identifier if state.idents == Idents::Indexed => {
                let next = state.identifiers.len() + 1;
                let n = *state
                    .identifiers
                    .entry(&self.source[node.byte_range()])
                    .or_insert(next);
                sink.put(space);
                sink.put(&format!("${n}"));
                false
            }
            Step::Identifier | Step::Node => {
                sink.put(space);
                self.write_node(node, sink)
            }
        }
    }

    /// Writes a node by the plain rules; returns whether it opened a list of children.
    fn write_node(&self, node: Node, sink: &mut impl Sink) -> bool {
        if node.child_count() > 0 {
            sink.put("(");
            if node.is_named() {
                sink.put(node.kind());
            } else {
                sink.put(&json_string(node.kind()));
            }
            true
        } else if node.is_named() {
            sink.put("(");
            sink.put(node.kind());
            let text = normalize_line_endings(&self.source[node.byte_range()]);
            if !text.is_empty() {
                sink.put(" \"");
                sink.put_leaf(&text);
                sink.put("\"");
            }
            sink.put(")");
            false
        } else {
            sink.put(&json_string(node.kind()));
            false
        }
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

    fn text(lang: &Language, src: &str, index: usize, idents: Idents) -> String {
        normalized_text(lang, src.as_bytes(), index, idents).unwrap()
    }

    #[test]
    fn keep_name_keeps_the_own_name_as_an_identifier() {
        let l = lang(r#"["function"]"#, "[]");
        let src = "def f(a):\n    return a\n";
        let t = text(&l, src, 1, Idents::Keep);
        assert!(
            t.contains("(identifier \"f\")") && !t.contains("$self"),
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
                "(function_definition \"def\" $self (parameters \"(\" (identifier \"{p}\") \")\") \":\" (block (pass_statement \"pass\")))"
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
            t.contains(r#"(string_content "$hole \") (")"#),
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
}
