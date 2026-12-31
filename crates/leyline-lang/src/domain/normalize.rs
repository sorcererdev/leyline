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
//!   occurrence of its text. An identifier is a leaf of a kind in `identifiers`; a node
//!   of such a kind that has children is written like any other node.
//! - Source inside a node with children that no child covers is written where it
//!   occurs as a space, `~` and a JSON string: it is the text of tokens the grammar
//!   hides, such as the literal parts of a string. Outside a node whose kind is in
//!   `verbatim`, such text that is only whitespace is layout and is dropped.
//! - Nodes whose kind is in `comments` are skipped.
//! - The language's [`Rule`](crate::domain::config::Rule)s then apply: a node may be skipped,
//!   written as its child, written under another kind, or written as `(` kind ` ~` and its exact
//!   source text as a JSON string `)`; some of its children may be written in the order of their
//!   own `shape` text; a token may be skipped; a leaf's text may be transformed (an empty result is
//!   written `(` kind `)`). Rules match the kind the grammar gives a node. Uncovered text is
//!   written in its place in source order, whichever child is written beside it.
//! - Leaf and source text has `\r\n` and a lone `\r` turned into `\n`. Bytes that are
//!   not UTF-8 are written as U+FFFD in the text, but the hasher gets the raw bytes.
//! - A definition of several nodes is their texts joined by a space.
//! - A node attached to a definition (see [`LanguageConfig::attach`]) is one of its
//!   nodes, written in source order among them; the enclosing definition writes
//!   nothing for it, and writes its one `$hole` at the definition's first node that
//!   is not attached. When such a node is a named leaf written by the plain rules,
//!   the name it gives (the text its pattern's first capture group matched) is the
//!   definition's own name: unless the definition's kind is in `keep_name`, it is
//!   written `(` kind ` =` json ` $self =` json `)`, the two JSON strings being the
//!   text before and after the name (each through `LeafText`, both written even when
//!   empty), so `$self` is bare and a literal `$self` in the text stays quoted. It is
//!   `$self` under [`Idents::Indexed`] too. An attached node with children, and a node
//!   that does not attach, are written as any other.
//!
//! As a grammar, where `json` is a JSON string and `kind` a node kind:
//!
//! ```text
//! text        = item { " " item }                 one item per node of the definition
//! item        = node | leaf | token | source | placeholder
//! node        = "(" ( kind | json ) { " " ( item | gap ) } ")"
//! leaf        = "(" kind [ " =" json ] ")"
//!             | "(" kind " =" json " $self =" json ")"     an attached leaf
//! token       = json
//! source      = "(" ( kind | json ) " ~" json ")"
//! gap         = "~" json
//! placeholder = "$self" | "$hole" | "$missing" | "$" digits
//! ```
//!
//! Under a set of [`Renames`](crate::domain::renames::Renames), which only the `shape` text takes
//! (see `renames`), an identifier leaf is written with its replacement text, and a node of a
//! `qualified` kind whose name a module rename applies to is written `(` kind, then one leaf per
//! component of the new name, each of the first component's kind, with the separator token between
//! two (and any separator tokens the node had before its first component or after its last), then
//! `)`.
//!
//! The `meaning` text (see `names`) is the `shape` text with each identifier leaf
//! written as the caller says: as it is, as a leaf of other text, or as a mark `(` kind
//! ` @` json `)`, a form no source text is written as. Sort keys stay those of the
//! `shape` text.
//!
//! The frame (see [`LikenessText`]) is the `skeleton` text with each node of a kind the
//! language's `likeness.toml` lists as a literal written as a mark: `(` kind ` @`, then
//! each of its children of that literal's `keep` kinds preceded by a space, written as
//! the walk writes any node, then `)`. Nothing else of the literal is written, not even
//! text no child covers. The mark, `(` kind ` @`, is one item; no source text is written
//! as it, since an item never starts with `@`. The blank text is the frame with each
//! identifier the `skeleton` text numbers written as `$_`, a placeholder, one and the
//! same for all; the definition's own name stays `$self`. With no literal kinds the
//! frame is the `skeleton` text. Neither text is stored.
//!
//! [`LanguageConfig::attach`]: crate::domain::config::LanguageConfig::attach

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::rc::Rc;

use tree_sitter::Node;

use crate::budget::{Budget, Meter, OverBudget};
use crate::domain::config::Literal;
use crate::domain::extract::FileDefs;
use crate::domain::hash::{Flavor, Hash, hasher};
use crate::domain::names::Written;
use crate::domain::parsed::{DefIds, Likeness, parse_file};
use crate::domain::ready::Ready;
use crate::domain::renames::Renamer;
use crate::domain::rules::{Decision, Rules};
use crate::domain::similarity::run_hashes;

/// How identifiers other than the definition's own name are written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Idents {
    /// As their text: the `shape` text.
    Keep,
    /// As `$1`, `$2`, ... by first occurrence: the `skeleton` text.
    Indexed,
}

/// Which of the two texts `dupes` reads a definition by; see the module's documentation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LikenessText {
    /// The `skeleton` text with each literal written as a mark naming its kind.
    Frame,
    /// The frame with every identifier written as one and the same mark.
    Blank,
}

/// The text of definition `index`, or None if out of range. For tests and for reading.
pub fn likeness_text(
    lang: &Ready,
    source: &[u8],
    index: usize,
    which: LikenessText,
) -> Option<String> {
    match parse_file(lang, source, Budget::unlimited()) {
        Ok(parsed) => match parsed.likeness_text(index, which) {
            Ok(text) => text,
            Err(OverBudget) => unreachable!("an unlimited budget is never exceeded"),
        },
        Err(OverBudget) => unreachable!("an unlimited budget is never exceeded"),
    }
}

/// The text that is hashed for definition `index` of this file, or None if out of range.
pub fn normalized_text(
    lang: &Ready,
    source: &[u8],
    index: usize,
    idents: Idents,
) -> Option<String> {
    match parse_file(lang, source, Budget::unlimited()) {
        Ok(parsed) => match parsed.normalized_text(index, idents) {
            Ok(text) => text,
            Err(OverBudget) => unreachable!("an unlimited budget is never exceeded"),
        },
        Err(OverBudget) => unreachable!("an unlimited budget is never exceeded"),
    }
}

/// Where the normalised form goes: a `String` to read, or a hasher.
trait Sink {
    /// Structure: parentheses, spaces, kinds, placeholders, quoted kinds.
    fn put(&mut self, s: &str);
    /// The body of a leaf's JSON string, from its source bytes with line endings
    /// already normalised.
    fn put_leaf(&mut self, bytes: &[u8]);
    /// One item begins: a token, a leaf, a placeholder, a source node or uncovered
    /// text. What is put until [`Sink::item_end`] is the item, with any spaces before it.
    fn item(&mut self) {}
    /// The item begun has been written.
    fn item_end(&mut self) {}
    /// Under [`Idents::Indexed`], an identifier with this source text has been given
    /// the next number.
    fn identifier(&mut self, _text: &[u8]) {}
    /// A node of the text begins: what is put until the matching
    /// [`Sink::close_node`] is it, with any space before it.
    fn open_node(&mut self) {}
    /// The node begun last has been written.
    fn close_node(&mut self) {}
    /// The hole of a left-out member was met, and nothing was written for it.
    fn left_out(&mut self) {}
    /// Under [`Idents::Indexed`], an identifier has been written: each occurrence.
    fn identifier_written(&mut self) {}
    /// A literal's mark has been written.
    fn value_written(&mut self) {}
    /// Whether the sink wants no more: the walk then stops early.
    fn is_full(&self) -> bool {
        false
    }
}

/// A sink that forwards to `inner` and counts the items written.
struct Counter<S> {
    inner: S,
    items: u64,
}

impl<S: Sink> Sink for Counter<S> {
    fn put(&mut self, s: &str) {
        self.inner.put(s);
    }

    fn put_leaf(&mut self, bytes: &[u8]) {
        self.inner.put_leaf(bytes);
    }

    fn item(&mut self) {
        self.items += 1;
        self.inner.item();
    }

    fn item_end(&mut self) {
        self.inner.item_end();
    }

    fn is_full(&self) -> bool {
        self.inner.is_full()
    }
}

/// A sink that forwards to `inner` and counts the identifiers and literal marks written.
struct Tally<S> {
    inner: S,
    identifiers: u64,
    values: u64,
}

impl<S: Sink> Sink for Tally<S> {
    fn put(&mut self, s: &str) {
        self.inner.put(s);
    }

    fn put_leaf(&mut self, bytes: &[u8]) {
        self.inner.put_leaf(bytes);
    }

    fn identifier_written(&mut self) {
        self.identifiers += 1;
    }

    fn value_written(&mut self) {
        self.values += 1;
    }
}

/// A sink that forwards to `inner` all but the nodes left with no content once the
/// holes of left-out members are dropped: a node is dropped when it wrote no item, no
/// child of it was kept, and some hole in it was left out. The outermost nodes are always
/// written.
///
/// It streams: a node that has content, and so every node around it, is certain to be
/// kept, so its output is written at once. Only the innermost open nodes that have no
/// content yet are held back, each byte at most once, which keeps it linear in the size
/// of the text.
struct LeaveOut<S> {
    inner: S,
    /// The open nodes, outermost first.
    open: Vec<Held>,
    /// How many of the outermost open nodes are certain to be kept: their output so far
    /// has been written, and what they write next goes straight to `inner`.
    kept: usize,
}

thread_local! {
    static HELD_BYTES: Cell<u64> = const { Cell::new(0) };
}

/// For tests that check `shape_without` stays linear: the bytes [`LeaveOut`] has held
/// back (copied into a buffer) on this thread so far.
#[doc(hidden)]
pub fn held_bytes_on_this_thread() -> u64 {
    HELD_BYTES.with(Cell::get)
}

/// An open node not yet known to be kept: what it has written, and whether a hole in it
/// was left out.
#[derive(Default)]
struct Held {
    out: Vec<Out>,
    left_out: bool,
}

enum Out {
    Put(String),
    Leaf(Vec<u8>),
}

impl<S: Sink> LeaveOut<S> {
    fn new(inner: S) -> LeaveOut<S> {
        LeaveOut {
            inner,
            open: Vec::new(),
            kept: 0,
        }
    }

    fn write(inner: &mut S, out: Out) {
        match out {
            Out::Put(s) => inner.put(&s),
            Out::Leaf(b) => inner.put_leaf(&b),
        }
    }

    fn emit(&mut self, out: Out) {
        if self.kept == self.open.len() {
            Self::write(&mut self.inner, out);
            return;
        }
        let n = match &out {
            Out::Put(s) => s.len(),
            Out::Leaf(b) => b.len(),
        } as u64;
        HELD_BYTES.with(|c| c.set(c.get() + n));
        if let Some(held) = self.open.last_mut() {
            held.out.push(out);
        }
    }

    /// The open nodes up to and including the `upto`th (outermost is 0) are kept: what
    /// they held is written, outermost first.
    fn keep(&mut self, upto: usize) {
        while self.kept <= upto && self.kept < self.open.len() {
            let held = std::mem::take(&mut self.open[self.kept].out);
            for out in held {
                Self::write(&mut self.inner, out);
            }
            self.kept += 1;
        }
    }

    /// `inner`, with any node still open written.
    fn finish(mut self) -> S {
        while !self.open.is_empty() {
            self.close_node();
        }
        self.inner
    }
}

impl<S: Sink> Sink for LeaveOut<S> {
    fn put(&mut self, s: &str) {
        self.emit(Out::Put(s.to_string()));
    }

    fn put_leaf(&mut self, bytes: &[u8]) {
        self.emit(Out::Leaf(bytes.to_vec()));
    }

    fn item(&mut self) {
        if let Some(top) = self.open.len().checked_sub(1) {
            self.keep(top);
        }
    }

    fn open_node(&mut self) {
        self.open.push(Held::default());
        if self.open.len() == 1 {
            // The outermost nodes are always written.
            self.keep(0);
        }
    }

    fn close_node(&mut self) {
        let Some(held) = self.open.pop() else {
            return;
        };
        let depth = self.open.len();
        if self.kept > depth {
            // It was kept, and so was everything around it: all written already.
            self.kept = depth;
            return;
        }
        // It wrote no item: dropped when a hole in it was left out; otherwise kept,
        // which keeps its parent.
        if held.left_out {
            if let Some(parent) = self.open.last_mut() {
                parent.left_out = true;
            }
            return;
        }
        if let Some(parent) = depth.checked_sub(1) {
            self.keep(parent);
        }
        for out in held.out {
            Self::write(&mut self.inner, out);
        }
    }

    fn left_out(&mut self) {
        if let Some(held) = self.open.last_mut() {
            held.left_out = true;
        }
    }

    fn is_full(&self) -> bool {
        self.inner.is_full()
    }
}

/// A sink that keeps each item's text, as the `String` sink writes it, without the
/// space before it, and nothing else.
#[derive(Default)]
struct Items {
    items: Vec<String>,
    current: Option<String>,
}

impl Sink for Items {
    fn put(&mut self, s: &str) {
        if let Some(current) = &mut self.current {
            current.put(s);
        }
    }

    fn put_leaf(&mut self, bytes: &[u8]) {
        if let Some(current) = &mut self.current {
            current.put_leaf(bytes);
        }
    }

    fn item(&mut self) {
        self.current = Some(String::new());
    }

    fn item_end(&mut self) {
        if let Some(current) = self.current.take() {
            self.items.push(current.trim_start_matches(' ').to_string());
        }
    }
}

/// A sink that keeps the source text of each identifier as it is numbered, and
/// nothing else.
#[derive(Default)]
struct Numbered(Vec<Vec<u8>>);

impl Sink for Numbered {
    fn put(&mut self, _: &str) {}

    fn put_leaf(&mut self, _: &[u8]) {}

    fn identifier(&mut self, text: &[u8]) {
        self.0.push(text.to_vec());
    }
}

/// A sink that keeps nothing.
struct Discard;

impl Sink for Discard {
    fn put(&mut self, _: &str) {}

    fn put_leaf(&mut self, _: &[u8]) {}
}

/// How the `meaning` walk writes an identifier leaf, from its byte range in the file.
pub(crate) type Write<'w> = &'w mut dyn FnMut(Range<usize>) -> Written;

/// The longest sort key, in bytes. A key is the start of a child's `shape` text; two
/// children whose texts agree this far tie and keep their source order, which can only
/// make two texts differ, never make them equal.
const MAX_KEY_BYTES: usize = 4096;

/// A sort key: a `String` sink that fills up at [`MAX_KEY_BYTES`].
struct Key(String);

impl Key {
    fn cut(&mut self) {
        if self.0.len() > MAX_KEY_BYTES {
            let mut end = MAX_KEY_BYTES;
            while !self.0.is_char_boundary(end) {
                end -= 1;
            }
            self.0.truncate(end);
        }
    }
}

impl Sink for Key {
    fn put(&mut self, s: &str) {
        if !self.is_full() {
            self.0.put(s);
            self.cut();
        }
    }

    fn put_leaf(&mut self, bytes: &[u8]) {
        if !self.is_full() {
            self.0.put_leaf(bytes);
            self.cut();
        }
    }

    fn is_full(&self) -> bool {
        self.0.len() >= MAX_KEY_BYTES
    }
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
    /// A node of a kind the walk leaves out, as it does the hole of a left-out member.
    LeftOut,
    /// One of the definition's own name nodes.
    OwnName,
    /// A node the parser invented to recover from an error.
    Missing,
    /// An identifier: a leaf of an identifier kind, written as `$n` under
    /// [`Idents::Indexed`].
    Identifier,
    /// Write the node as its kind and its exact source text.
    Source,
    /// Write the node from this kind, its children and its text.
    Node(&'r str),
}

/// How many sort keys may be computed one inside another. A node that `SortChildren`
/// matches, met while this many keys are being computed around it, keeps its children
/// in source order, so that nesting costs no unbounded stack. Keys are memoised, so a
/// key computed at a deeper nesting, where such a node kept source order, may be reused
/// at a shallower one. Both are deterministic and can only make two texts differ,
/// never make them equal. Time and memory are bounded by [`MAX_KEY_BYTES`].
const MAX_SORT_NESTING: usize = 32;

/// A node the walk has opened: its children are being written.
struct Frame<'t> {
    node: Node<'t>,
    /// Its children, in source order.
    children: Vec<Node<'t>>,
    /// Indices into `children`: `children[order[i]]` is written in the place of
    /// `children[i]`. Source order unless `SortChildren` reorders some.
    order: Vec<usize>,
    /// How many children have been written.
    next: usize,
    /// How far its children cover it.
    from: usize,
    /// Whether its kind is in `verbatim`.
    verbatim: bool,
    /// Ids of its children that `KeepLoneTrailing` keeps.
    keep: Vec<usize>,
    /// Whether it is a literal written as a mark: only its kept children are written,
    /// and no text between them.
    literal: bool,
}

/// A file's definitions, as a walker needs them.
#[derive(Clone, Copy)]
pub(crate) struct File<'a> {
    pub lang: &'a Ready,
    pub source: &'a [u8],
    pub defs: &'a FileDefs,
    /// The node ids of each definition, index for index with `defs.defs`.
    pub ids: &'a [DefIds],
}

/// The walk over one definition's nodes. Each walk it makes is metered against the
/// file's budget; once that is exceeded, every walk stops and no result is given.
pub(crate) struct Walker<'a, 't: 'a> {
    lang: &'a Ready,
    rules: Rules<'a>,
    source: &'a [u8],
    /// The definition's nodes.
    tops: Vec<Node<'t>>,
    /// The renames the `shape` text, and so every sort key, is written under.
    renamer: Option<Renamer<'a>>,
    /// Node ids of the definition's own name, when they become `$self`.
    own_names: BTreeSet<usize>,
    /// The definition's attached nodes, by id, with the byte range of the name each
    /// gives, when it becomes `$self`.
    own_spans: BTreeMap<usize, Range<usize>>,
    /// Node ids of the nested definitions to the index of their definition.
    holes: BTreeMap<usize, u32>,
    /// Ids of the nodes attached to the nested definitions, which are written as
    /// nothing: each nested definition's hole is at its first node not attached.
    attached: BTreeSet<usize>,
    /// The members whose holes are left out, by definition index: empty but for
    /// [`Walker::shape_without`].
    without: RefCell<BTreeSet<u32>>,
    /// The kinds of the nodes left out, with all they hold: empty but for the
    /// `meaning` walk, which leaves out the nodes that bind names.
    left_out_kinds: RefCell<Vec<String>>,
    /// Node ids to their sort keys, each computed once.
    keys: RefCell<BTreeMap<usize, Rc<str>>>,
    /// Counts the nodes walked against the file's budget.
    meter: &'a Meter,
    /// Set once the budget is found exceeded: every walk then stops, and what it
    /// wrote, sort keys included, is not to be used.
    over_budget: Cell<bool>,
}

impl<'a, 't> Walker<'a, 't> {
    /// The walker of definition `index` of `file`, whose nodes are `tops`, under
    /// `renamer` if given; None if `index` is out of range.
    pub(crate) fn new(
        file: File<'a>,
        index: usize,
        tops: Vec<Node<'t>>,
        renamer: Option<Renamer<'a>>,
        meter: &'a Meter,
    ) -> Option<Self> {
        let File {
            lang,
            source,
            defs,
            ids,
        } = file;
        let kind = &defs.defs.get(index)?.kind;
        let def = ids.get(index)?;
        let (own_names, own_spans) = if lang.language().config.keep_name.contains(kind) {
            (BTreeSet::new(), BTreeMap::new())
        } else {
            (def.names.iter().copied().collect(), def.attached.clone())
        };
        let holes = def
            .holes
            .iter()
            .flat_map(|&h| {
                let nested = &ids[h as usize];
                nested
                    .nodes
                    .iter()
                    .filter(|n| !nested.attached.contains_key(&n.id))
                    .map(move |n| (n.id, h))
            })
            .collect();
        let attached = def
            .holes
            .iter()
            .flat_map(|&h| ids[h as usize].attached.keys().copied())
            .collect();
        Some(Walker {
            lang,
            rules: Rules::new(&lang.language().config),
            source,
            tops,
            renamer,
            own_names,
            own_spans,
            holes,
            attached,
            without: RefCell::new(BTreeSet::new()),
            left_out_kinds: RefCell::new(Vec::new()),
            keys: RefCell::new(BTreeMap::new()),
            meter,
            over_budget: Cell::new(false),
        })
    }

    /// Counts one step of a walk; whether the walk must stop because the budget is
    /// exceeded.
    fn stopped(&self) -> bool {
        if !self.over_budget.get() && self.meter.tick().is_err() {
            self.over_budget.set(true);
        }
        self.over_budget.get()
    }

    /// The decision for one node. Every per-node rule belongs here. Returns the node
    /// to write, which `Unwrap` rules may have replaced by a descendant, its parent
    /// (the last node unwrapped, if any), and what to do with it. `parent` is the
    /// node's parent when known; `keep` the ids of tokens that `DropToken` spares.
    fn step(
        &self,
        mut node: Node<'t>,
        mut parent: Option<Node<'t>>,
        keep: &[usize],
    ) -> (Node<'t>, Option<Node<'t>>, Step<'a>) {
        let config = &self.lang.language().config;
        let step = loop {
            if let Some(&h) = self.holes.get(&node.id()) {
                break Step::Hole(h);
            } else if self.attached.contains(&node.id()) {
                break Step::Skip;
            } else if self
                .left_out_kinds
                .borrow()
                .iter()
                .any(|k| k == node.kind())
            {
                break Step::LeftOut;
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
                }
                Decision::Keep(alias) => {
                    // An identifier kind is an identifier only as a leaf; a node of that
                    // kind with children (the grammar may give an operator token
                    // children) is written as any other node, children and all.
                    if node.child_count() == 0
                        && config.identifiers.iter().any(|k| k == node.kind())
                    {
                        break Step::Identifier;
                    } else if !node.is_named()
                        && node.child_count() == 0
                        && self.rules.drops_token(node, parent)
                        && !keep.contains(&node.id())
                    {
                        break Step::Skip;
                    }
                    break Step::Node(alias.unwrap_or(node.kind()));
                }
            }
        };
        (node, parent, step)
    }

    fn is_verbatim(&self, node: Node) -> bool {
        self.lang
            .language()
            .config
            .verbatim
            .iter()
            .any(|k| k == node.kind())
    }

    /// Writes the normalised form to `sink`.
    fn walk(&self, idents: Idents, sink: &mut impl Sink) {
        self.walk_nodes(&self.tops, None, &[], idents, None, None, 0, sink);
    }

    /// Writes the `shape` text to `sink` with each identifier leaf written as `write`
    /// says; sort keys stay those of the `shape` text.
    fn walk_writing(&self, write: Write, sink: &mut impl Sink) {
        self.walk_nodes(
            &self.tops,
            None,
            &[],
            Idents::Keep,
            Some(write),
            None,
            0,
            sink,
        );
    }

    /// Writes the frame or the blank text to `sink`; sort keys stay those of the
    /// `shape` text.
    fn walk_likeness(&self, which: LikenessText, sink: &mut impl Sink) {
        let tops = &self.tops;
        self.walk_nodes(tops, None, &[], Idents::Indexed, None, Some(which), 0, sink);
    }

    /// The literal kind of `node`, if the language lists its kind.
    fn literal(&self, node: Node) -> Option<&'a Literal> {
        self.lang
            .likeness()
            .literals
            .iter()
            .find(|l| l.node == node.kind())
    }

    /// The nodes of the definition.
    pub(crate) fn tops(&self) -> &[Node<'t>] {
        &self.tops
    }

    /// Whether the budget was exceeded in some walk of this walker.
    fn spent(&self) -> Result<(), OverBudget> {
        if self.over_budget.get() {
            Err(OverBudget)
        } else {
            Ok(())
        }
    }

    /// The normalised text.
    pub(crate) fn text(&self, idents: Idents) -> Result<String, OverBudget> {
        let mut text = String::new();
        self.walk(idents, &mut text);
        self.spent().map(|()| text)
    }

    /// The `shape` and `skeleton` hashes, and the number of items in the `shape` text.
    pub(crate) fn hashes(&self) -> Result<(Hash, Hash, u32), OverBudget> {
        let config = &self.lang.language().config;
        let mut shape = Counter {
            inner: hasher(&config.name, config.normalization_version, Flavor::Shape),
            items: 0,
        };
        self.walk(Idents::Keep, &mut shape);
        let mut skeleton = hasher(&config.name, config.normalization_version, Flavor::Skeleton);
        self.walk(Idents::Indexed, &mut skeleton);
        self.spent()?;
        let size = u32::try_from(shape.items).unwrap_or(u32::MAX);
        Ok((
            shape.inner.finalize().into(),
            skeleton.finalize().into(),
            size,
        ))
    }

    /// The `shape` hash, under the walker's renames.
    pub(crate) fn shape(&self) -> Result<Hash, OverBudget> {
        let config = &self.lang.language().config;
        let mut shape = hasher(&config.name, config.normalization_version, Flavor::Shape);
        self.walk(Idents::Keep, &mut shape);
        self.spent().map(|()| shape.finalize().into())
    }

    /// The `shape` hash under the walker's renames, with the holes of the members in
    /// `without` (definition indexes) left out, and so every node left with no content.
    /// With `without` empty it is [`Walker::shape`].
    pub(crate) fn shape_without(&self, without: &BTreeSet<u32>) -> Result<Hash, OverBudget> {
        let config = &self.lang.language().config;
        let mut sink = LeaveOut::new(hasher(
            &config.name,
            config.normalization_version,
            Flavor::Shape,
        ));
        *self.without.borrow_mut() = without.clone();
        self.walk(Idents::Keep, &mut sink);
        self.without.borrow_mut().clear();
        let shape = sink.finish();
        self.spent().map(|()| shape.finalize().into())
    }

    /// The source text of each identifier the `skeleton` text numbers, in number order.
    pub(crate) fn identifiers(&self) -> Result<Vec<Vec<u8>>, OverBudget> {
        let mut numbered = Numbered::default();
        self.walk(Idents::Indexed, &mut numbered);
        self.spent().map(|()| numbered.0)
    }

    /// The `meaning` text: the `shape` text with every member's hole and every node of
    /// a kind in `binds` left out, and so every node left with no content, and each
    /// identifier leaf written as `write` says. A container's `meaning` covers its shell
    /// alone: its members, their number and their order do not reach it; nor does any
    /// import statement.
    pub(crate) fn meaning_text(
        &self,
        binds: &[String],
        write: Write,
    ) -> Result<String, OverBudget> {
        let text = self.walk_without_members(binds, write, String::new());
        self.spent().map(|()| text)
    }

    /// The `meaning` hash: the header, `version` in decimal and a zero byte, the
    /// `meaning` text, then each item of `trailer` after a zero byte.
    pub(crate) fn meaning_hash(
        &self,
        version: u32,
        binds: &[String],
        write: Write,
        trailer: &[String],
    ) -> Result<Hash, OverBudget> {
        let config = &self.lang.language().config;
        let mut h = hasher(&config.name, config.normalization_version, Flavor::Meaning);
        h.update(version.to_string().as_bytes());
        h.update(&[0]);
        let mut h = self.walk_without_members(binds, write, h);
        for item in trailer {
            h.update(&[0]);
            h.update(item.as_bytes());
        }
        self.spent().map(|()| h.finalize().into())
    }

    /// [`Walker::walk_writing`] into `sink` with the holes of every member and the
    /// nodes of the kinds in `binds` left out, as [`Walker::shape_without`] leaves out
    /// some holes.
    fn walk_without_members<S: Sink>(&self, binds: &[String], write: Write, sink: S) -> S {
        let mut sink = LeaveOut::new(sink);
        *self.without.borrow_mut() = self.holes.values().copied().collect();
        *self.left_out_kinds.borrow_mut() = binds.to_vec();
        self.walk_writing(write, &mut sink);
        self.without.borrow_mut().clear();
        self.left_out_kinds.borrow_mut().clear();
        sink.finish()
    }

    /// The byte ranges of the identifier leaves the `shape` text writes as identifiers.
    pub(crate) fn written_leaves(&self) -> Result<BTreeSet<(usize, usize)>, OverBudget> {
        let mut written = BTreeSet::new();
        self.walk_writing(
            &mut |range| {
                written.insert((range.start, range.end));
                Written::Keep
            },
            &mut Discard,
        );
        self.spent().map(|()| written)
    }

    /// The items of the `shape` text, in order, each as the text writes it.
    pub(crate) fn items(&self) -> Result<Vec<String>, OverBudget> {
        let mut items = Items::default();
        self.walk(Idents::Keep, &mut items);
        self.spent().map(|()| items.items)
    }

    /// The frame or the blank text.
    pub(crate) fn likeness_text(&self, which: LikenessText) -> Result<String, OverBudget> {
        let mut text = String::new();
        self.walk_likeness(which, &mut text);
        self.spent().map(|()| text)
    }

    /// The frame's hash and counts, and the runs of `run` items of the blank text.
    pub(crate) fn likeness(&self, run: usize) -> Result<Likeness, OverBudget> {
        let config = &self.lang.language().config;
        let mut frame = Tally {
            inner: hasher(&config.name, config.normalization_version, Flavor::Frame),
            identifiers: 0,
            values: 0,
        };
        self.walk_likeness(LikenessText::Frame, &mut frame);
        let mut blank = Items::default();
        self.walk_likeness(LikenessText::Blank, &mut blank);
        self.spent()?;
        Ok(Likeness {
            frame: frame.inner.finalize().into(),
            runs: run_hashes(&blank.items, run),
            identifiers: u32::try_from(frame.identifiers).unwrap_or(u32::MAX),
            values: u32::try_from(frame.values).unwrap_or(u32::MAX),
        })
    }

    /// Writes `tops` joined by spaces, iteratively so that depth costs no stack.
    /// `parent` and `keep` are those of the node the tops are children of, if any;
    /// `nesting` is how many sort keys are being computed around this walk. With
    /// `write`, each identifier leaf is written as it says; with `likeness`, the walk
    /// writes that text.
    #[allow(clippy::too_many_arguments)]
    fn walk_nodes(
        &self,
        tops: &[Node<'t>],
        parent: Option<Node<'t>>,
        keep: &[usize],
        idents: Idents,
        write: Option<Write>,
        likeness: Option<LikenessText>,
        nesting: usize,
        sink: &mut impl Sink,
    ) {
        let mut state = State {
            idents,
            write,
            likeness,
            holes_written: BTreeSet::new(),
            identifiers: BTreeMap::new(),
        };
        for (i, &top) in tops.iter().enumerate() {
            if sink.is_full() {
                return;
            }
            if i > 0 {
                sink.put(" ");
            }
            // The open nodes, from the outermost.
            let mut frames: Vec<Frame> = Vec::new();
            let mut open = self.visit(top, parent, keep, false, &mut state, sink);
            loop {
                if sink.is_full() || self.stopped() {
                    return;
                }
                if let Some((node, parent)) = open.take() {
                    let literals = state.likeness.is_some();
                    frames.push(self.open(node, parent, nesting, literals));
                }
                let Some(frame) = frames.last_mut() else {
                    break;
                };
                let Some(&slot) = frame.children.get(frame.next) else {
                    if !frame.literal {
                        self.write_gap(frame.from, frame.node.end_byte(), frame.verbatim, sink);
                    }
                    sink.put(")");
                    sink.close_node();
                    frames.pop();
                    continue;
                };
                let child = frame.children[frame.order[frame.next]];
                frame.next += 1;
                if !frame.literal {
                    self.write_gap(frame.from, slot.start_byte(), frame.verbatim, sink);
                }
                frame.from = slot.end_byte().max(frame.from);
                open = self.visit(child, Some(frame.node), &frame.keep, true, &mut state, sink);
            }
        }
    }

    /// The frame of a node whose children are to be written; `parent` is its parent.
    /// With `literals`, a node of a literal kind has only its kept children.
    fn open(
        &self,
        node: Node<'t>,
        parent: Option<Node<'t>>,
        nesting: usize,
        literals: bool,
    ) -> Frame<'t> {
        let mut cursor = node.walk();
        let mut children: Vec<Node<'t>> = node.children(&mut cursor).collect();
        let keep = self.rules.kept_tokens(node);
        let literal = literals.then(|| self.literal(node)).flatten();
        let order = match literal {
            Some(literal) => {
                children.retain(|c| literal.keep.iter().any(|k| k == c.kind()));
                (0..children.len()).collect()
            }
            None => self.order(node, parent, &children, &keep, nesting),
        };
        Frame {
            node,
            children,
            order,
            next: 0,
            from: node.start_byte(),
            verbatim: self.is_verbatim(node),
            keep,
            literal: literal.is_some(),
        }
    }

    /// The order `node`'s children are written in: source order, except where a
    /// `SortChildren` rule matches. Then each run of children of the rule's kinds,
    /// broken only by a named child of another kind that is not a comment, is ordered
    /// by the children's `shape` text; every other child stays in its place.
    fn order(
        &self,
        node: Node<'t>,
        parent: Option<Node<'t>>,
        children: &[Node<'t>],
        keep: &[usize],
        nesting: usize,
    ) -> Vec<usize> {
        let mut order: Vec<usize> = (0..children.len()).collect();
        let Some(kinds) = self.rules.sorted_kinds(node, parent) else {
            return order;
        };
        if nesting >= MAX_SORT_NESTING {
            return order;
        }
        let mut run: Vec<usize> = Vec::new();
        for i in 0..=children.len() {
            match children.get(i) {
                Some(c) if kinds.iter().any(|k| k == c.kind()) => {
                    run.push(i);
                    continue;
                }
                Some(c) if !c.is_named() || self.rules.is_comment(*c) => continue,
                _ => {}
            }
            if run.len() > 1 {
                let mut keyed: Vec<(Rc<str>, usize)> = run
                    .iter()
                    .map(|&j| (self.key(children[j], node, keep, nesting), j))
                    .collect();
                keyed.sort();
                for (&slot, (_, j)) in run.iter().zip(keyed) {
                    order[slot] = j;
                }
            }
            run.clear();
        }
        order
    }

    /// The sort key of `node`, a child of `parent`: its `shape` text, cut at
    /// [`MAX_KEY_BYTES`].
    fn key(&self, node: Node<'t>, parent: Node<'t>, keep: &[usize], nesting: usize) -> Rc<str> {
        if let Some(key) = self.keys.borrow().get(&node.id()) {
            return Rc::clone(key);
        }
        let mut key = Key(String::new());
        self.walk_nodes(
            &[node],
            Some(parent),
            keep,
            Idents::Keep,
            None,
            None,
            nesting + 1,
            &mut key,
        );
        let key: Rc<str> = key.0.into();
        self.keys.borrow_mut().insert(node.id(), Rc::clone(&key));
        key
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
        sink.item();
        sink.put(" ~\"");
        sink.put_leaf(&normalize_line_endings(gap));
        sink.put("\"");
        sink.item_end();
    }

    /// Writes `node`, preceded by a space if `spaced` and anything is written. When
    /// the walk should descend, returns the node whose children it has opened, which
    /// `Unwrap` rules may have made a descendant of `node`, and that node's parent.
    fn visit(
        &self,
        node: Node<'t>,
        parent: Option<Node<'t>>,
        keep: &[usize],
        spaced: bool,
        state: &mut State<'a, '_>,
        sink: &mut impl Sink,
    ) -> Option<(Node<'t>, Option<Node<'t>>)> {
        let space = if spaced { " " } else { "" };
        let (node, parent, step) = self.step(node, parent, keep);
        match step {
            Step::Skip => {}
            Step::Hole(h) if self.without.borrow().contains(&h) => sink.left_out(),
            Step::LeftOut => sink.left_out(),
            Step::Hole(h) => {
                if state.holes_written.insert(h) {
                    sink.item();
                    sink.put(space);
                    sink.put("$hole");
                    sink.item_end();
                }
            }
            Step::OwnName => {
                sink.item();
                sink.put(space);
                sink.put("$self");
                sink.item_end();
            }
            Step::Missing => {
                sink.item();
                sink.put(space);
                sink.put("$missing");
                sink.item_end();
            }
            Step::Identifier if state.idents == Idents::Indexed => {
                self.write_indexed_identifier(node, space, state, sink);
            }
            Step::Source => {
                sink.item();
                sink.put(space);
                sink.put("(");
                put_kind(node, node.kind(), sink);
                sink.put(" ~\"");
                sink.put_leaf(&normalize_line_endings(&self.source[node.byte_range()]));
                sink.put("\")");
                sink.item_end();
            }
            Step::Identifier => self.write_identifier(node, space, state, sink),
            Step::Node(kind) => {
                sink.open_node();
                sink.put(space);
                let literal = state.likeness.and_then(|_| self.literal(node));
                if let Some(literal) = literal {
                    sink.item();
                    sink.put("(");
                    put_kind(node, kind, sink);
                    sink.put(" @");
                    sink.item_end();
                    sink.value_written();
                    let mut cursor = node.walk();
                    if node
                        .children(&mut cursor)
                        .any(|c| literal.keep.iter().any(|k| k == c.kind()))
                    {
                        // Its kept children are written, and it is closed, when its
                        // frame is.
                        return Some((node, parent));
                    }
                    sink.put(")");
                } else if let Some(span) = self.own_spans.get(&node.id())
                    && node.child_count() == 0
                    && node.is_named()
                {
                    self.write_named_leaf(node, kind, span, sink);
                } else if let Some(name) = self.renamed_module(node, state.idents) {
                    self.write_renamed_module(node, kind, &name, sink);
                } else if self.write_node(node, kind, sink) {
                    // Closed when its frame is.
                    return Some((node, parent));
                }
                sink.close_node();
            }
        }
        None
    }

    /// Writes an identifier as the number of its first appearance, `$1`, `$2`, ..., or
    /// `$_` when the likeness text is blanked; the first appearance is also reported.
    fn write_indexed_identifier(
        &self,
        node: Node<'t>,
        space: &str,
        state: &mut State<'a, '_>,
        sink: &mut impl Sink,
    ) {
        let text = &self.source[node.byte_range()];
        let next = state.identifiers.len() + 1;
        let n = *state.identifiers.entry(text).or_insert(next);
        if n == next {
            sink.identifier(text);
        }
        sink.identifier_written();
        sink.item();
        sink.put(space);
        if state.likeness == Some(LikenessText::Blank) {
            sink.put("$_");
        } else {
            sink.put(&format!("${n}"));
        }
        sink.item_end();
    }

    /// Writes an identifier as a leaf, renamed if the caller's `write` or the renamer says so.
    fn write_identifier(
        &self,
        node: Node<'t>,
        space: &str,
        state: &mut State<'a, '_>,
        sink: &mut impl Sink,
    ) {
        sink.put(space);
        let text = &self.source[node.byte_range()];
        let written = state.write.as_mut().map(|write| write(node.byte_range()));
        match written {
            Some(Written::Mark(mark)) => self.write_mark(node, &mark, sink),
            Some(Written::As(new)) if node.is_named() => {
                self.write_leaf(node.kind(), node.kind(), new.as_bytes(), sink);
            }
            Some(Written::As(_)) => {
                self.write_node(node, node.kind(), sink);
            }
            Some(Written::Keep) | None => match self.renamer.as_ref().and_then(|r| r.name(text)) {
                Some(new) if node.is_named() => {
                    self.write_leaf(node.kind(), node.kind(), new.as_bytes(), sink);
                }
                _ => {
                    self.write_node(node, node.kind(), sink);
                }
            },
        }
    }

    /// When `node` is of a `qualified` kind and a module rename applies to its name,
    /// that name renamed; only for the `shape` text. Its children, comments aside, must
    /// be identifier leaves with one separator token between two (any number before the
    /// first or after the last), and no text but whitespace outside them; and no rule may
    /// name the separator, so that each separator is written as the plain walk would
    /// write it. Otherwise it is written as usual, where `names` renames apply to its
    /// leaves.
    fn renamed_module(&self, node: Node<'t>, idents: Idents) -> Option<QualifiedName<'a>> {
        let renamer = self.renamer.as_ref()?;
        let config = &self.lang.language().config;
        if idents != Idents::Keep
            || node.child_count() == 0
            || !config.qualified.iter().any(|k| k == node.kind())
        {
            return None;
        }
        let sep = renamer.separator()?;
        if self.rules.names_kind(sep) {
            return None;
        }
        let keep = self.rules.kept_tokens(node);
        let mut components: Vec<&[u8]> = Vec::new();
        let mut kind = None;
        let (mut before, mut after) = (0, 0);
        let mut from = node.start_byte();
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            let gap = self
                .source
                .get(from..child.start_byte())
                .unwrap_or_default();
            if !gap.iter().all(u8::is_ascii_whitespace) {
                return None;
            }
            from = child.end_byte().max(from);
            let id = child.id();
            if self.holes.contains_key(&id)
                || self.attached.contains(&id)
                || self.own_names.contains(&id)
                || child.is_missing()
            {
                return None;
            }
            if self.rules.is_comment(child) {
                continue;
            }
            if child.child_count() == 0 && !child.is_named() && child.kind() == sep {
                let (_, _, step) = self.step(child, Some(node), &keep);
                if !matches!(step, Step::Node(k) if k == sep) {
                    return None;
                }
                if components.is_empty() {
                    before += 1;
                } else {
                    after += 1;
                }
                continue;
            }
            let identifier = child.child_count() == 0
                && child.is_named()
                && config.identifiers.iter().any(|k| k == child.kind())
                && matches!(self.rules.decide(child, Some(node)), Decision::Keep(_));
            // Exactly one separator between two components.
            if !identifier || (!components.is_empty() && after != 1) {
                return None;
            }
            after = 0;
            kind.get_or_insert(child.kind());
            components.push(&self.source[child.byte_range()]);
        }
        let gap = self.source.get(from..node.end_byte()).unwrap_or_default();
        if !gap.iter().all(u8::is_ascii_whitespace) {
            return None;
        }
        let components = renamer.module(&components)?;
        Some(QualifiedName {
            kind: kind?,
            components,
            sep,
            before,
            after,
        })
    }

    /// Writes a qualified node whose name a module rename applied to, under `kind`.
    fn write_renamed_module<S: Sink>(
        &self,
        node: Node,
        kind: &str,
        name: &QualifiedName,
        sink: &mut S,
    ) {
        let write_sep = |sink: &mut S| {
            sink.put(" ");
            sink.item();
            sink.put(&json_string(name.sep));
            sink.item_end();
        };
        sink.put("(");
        put_kind(node, kind, sink);
        for _ in 0..name.before {
            write_sep(sink);
        }
        for (i, component) in name.components.iter().enumerate() {
            if i > 0 {
                write_sep(sink);
            }
            sink.put(" ");
            self.write_leaf(name.kind, name.kind, component, sink);
        }
        for _ in 0..name.after {
            write_sep(sink);
        }
        sink.put(")");
    }

    /// Writes an attached leaf whose text holds the definition's own name at `span`:
    /// `(` kind ` =` the text before as a JSON string ` $self =` the text after as a
    /// JSON string `)`, each piece through `LeafText`, both written even when empty.
    fn write_named_leaf(&self, node: Node, kind: &str, span: &Range<usize>, sink: &mut impl Sink) {
        let range = node.byte_range();
        let start = span.start.clamp(range.start, range.end);
        let end = span.end.clamp(start, range.end);
        sink.item();
        sink.put("(");
        sink.put(kind);
        sink.put(" =\"");
        let before = normalize_line_endings(&self.source[range.start..start]);
        sink.put_leaf(&self.rules.leaf_text(node.kind(), before));
        sink.put("\" $self =\"");
        let after = normalize_line_endings(&self.source[end..range.end]);
        sink.put_leaf(&self.rules.leaf_text(node.kind(), after));
        sink.put("\")");
        sink.item_end();
    }

    /// Writes a node under `kind` by the plain rules and `LeafText`; returns whether
    /// it opened a list of children.
    fn write_node(&self, node: Node, kind: &str, sink: &mut impl Sink) -> bool {
        if node.child_count() > 0 {
            sink.put("(");
            put_kind(node, kind, sink);
            true
        } else if node.is_named() {
            self.write_leaf(kind, node.kind(), &self.source[node.byte_range()], sink);
            false
        } else {
            sink.item();
            sink.put(&json_string(kind));
            sink.item_end();
            false
        }
    }

    /// Writes an identifier leaf as a mark: `(` kind ` @` `mark` as a JSON string `)`,
    /// which no source text is written as.
    fn write_mark(&self, node: Node, mark: &str, sink: &mut impl Sink) {
        sink.item();
        sink.put("(");
        put_kind(node, node.kind(), sink);
        sink.put(" @\"");
        sink.put_leaf(mark.as_bytes());
        sink.put("\")");
        sink.item_end();
    }

    /// Writes a named leaf of the grammar's kind `raw_kind` under `kind`, with `text`
    /// through `LeafText`.
    fn write_leaf(&self, kind: &str, raw_kind: &str, text: &[u8], sink: &mut impl Sink) {
        sink.item();
        sink.put("(");
        sink.put(kind);
        let text = self.rules.leaf_text(raw_kind, normalize_line_endings(text));
        if !text.is_empty() {
            sink.put(" =\"");
            sink.put_leaf(&text);
            sink.put("\"");
        }
        sink.put(")");
        sink.item_end();
    }
}

/// A qualified name a module rename applied to.
struct QualifiedName<'a> {
    /// The kind of its first component, which every component is written as.
    kind: &'a str,
    components: Vec<Vec<u8>>,
    /// The separator token.
    sep: &'a str,
    /// How many separator tokens the node had before its first component, and after
    /// its last.
    before: usize,
    after: usize,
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
struct State<'s, 'w> {
    idents: Idents,
    /// How the `meaning` walk writes each identifier leaf.
    write: Option<Write<'w>>,
    /// The frame or the blank text, when the walk writes one.
    likeness: Option<LikenessText>,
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
    use crate::adapters::testing;
    use crate::domain::extract::analyze;
    use crate::domain::ready::Ready;
    use crate::domain::registry::{TEST_GRAMMAR, for_test};

    const TAGS: &str = r#"
(class_definition name: (identifier) @name) @definition.class
(function_definition name: (identifier) @name) @definition.function
"#;

    /// A language on the test grammar with the given `keep_name` and `merge_adjacent`.
    fn lang(keep_name: &str, merge_adjacent: &str) -> Ready {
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
        for_test("synthetic", testing::ready(TEST_GRAMMAR), &config, TAGS)
    }

    /// A language on the test grammar with no rules but these.
    fn with_rules(rules: &str) -> Ready {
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
        for_test("synthetic", testing::ready(TEST_GRAMMAR), &config, TAGS)
    }

    /// The module's text under `rules`.
    fn module(rules: &str, src: &str) -> String {
        text(&with_rules(rules), src, 0, Idents::Keep)
    }

    fn text(lang: &Ready, src: &str, index: usize, idents: Idents) -> String {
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
    fn an_identifier_kind_with_children_is_written_as_an_ordinary_node() {
        // `attribute` has children in the test grammar; listing it among the
        // identifiers must not open a form that is never closed or lose its children.
        let config = r#"name = "synthetic"
files = []
ignore = []
normalization_version = 1
identifiers = ["identifier", "attribute"]
comments = ["comment"]
containers = ["class"]
transparent = ["module", "block", "expression_statement"]
widen_to = []
merge_adjacent = []
keep_name = []
"#;
        let l = for_test("synthetic", testing::ready(TEST_GRAMMAR), config, TAGS);
        assert_eq!(
            text(&l, "a.b + c\n", 0, Idents::Keep),
            r#"(module (expression_statement (binary_operator (attribute (identifier ="a") "." (identifier ="b")) "+" (identifier ="c"))))"#
        );
        assert_eq!(
            text(&l, "a.b + c\n", 0, Idents::Indexed),
            r#"(module (expression_statement (binary_operator (attribute $1 "." $2) "+" $3)))"#
        );
        // The children count: a different attribute is a different text.
        assert_ne!(
            text(&l, "a.b + c\n", 0, Idents::Keep),
            text(&l, "a.d + c\n", 0, Idents::Keep)
        );
    }

    #[test]
    fn invalid_index_is_none() {
        let l = lang("[]", "[]");
        assert_eq!(normalized_text(&l, b"X = 1\n", 1, Idents::Keep), None);
    }

    fn py() -> &'static Ready {
        testing::ready(TEST_GRAMMAR)
    }

    fn shape(src: &str) -> crate::domain::hash::Hash {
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
        // The test grammar's language lists `string_content`: the same text is kept exactly.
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
    fn drop_token_parents_limit_where_a_token_is_dropped() {
        let rules = r#"
[[rules]]
kind = "drop_token"
tokens = [","]
parents = ["argument_list"]
"#;
        assert_eq!(module(rules, "f(a, b,)\n"), module(rules, "f(a, b)\n"));
        assert!(!module(rules, "f(a, b)\n").contains(r#"",""#));
        assert_ne!(
            module(rules, "x = [a, b,]\n"),
            module(rules, "x = [a, b]\n")
        );
        assert!(module(rules, "x = [a, b]\n").contains(r#"",""#));
        // Without parents, everywhere.
        assert_eq!(
            module(DROP_COMMA, "x = [a, b,]\n"),
            module(DROP_COMMA, "x = [a, b]\n")
        );
    }

    #[test]
    #[should_panic(expected = "the grammar has no node kind \"nope\"")]
    fn drop_token_parents_are_checked() {
        with_rules("[[rules]]\nkind = \"drop_token\"\ntokens = [\",\"]\nparents = [\"nope\"]\n");
    }

    const SORT_LIST: &str = r#"
[[rules]]
kind = "sort_children"
node = "list"
children = ["identifier", "list"]
"#;

    #[test]
    fn sort_children_orders_runs_and_leaves_the_rest_in_place() {
        let m = |src: &str| module(SORT_LIST, src);
        // Tokens stay in their places; the identifiers are written in order.
        assert_eq!(
            m("[b, a]\n"),
            r#"(module (expression_statement (list "[" (identifier ="a") "," (identifier ="b") "]")))"#
        );
        // Another named child ends a run: each side is sorted on its own.
        assert_eq!(m("[b, a, 1, d, c]\n"), m("[a, b, 1, c, d]\n"));
        assert_ne!(m("[b, 1, a]\n"), m("[a, 1, b]\n"));
        assert_ne!(m("[a, 1, b]\n"), m("[1, a, b]\n"));
        // A comment does not end a run.
        assert_eq!(m("[b, # x\n a]\n"), m("[a, b]\n"));
        // Nested sorted nodes are sorted by their own sorted text.
        assert_eq!(m("[[d, c], [b, a]]\n"), m("[[a, b], [c, d]]\n"));
        // Without the rule, order is kept.
        assert_ne!(module("", "[b, a]\n"), module("", "[a, b]\n"));
        // Only the kinds named are sorted.
        assert_ne!(m("[b(), a()]\n"), m("[a(), b()]\n"));
    }

    #[test]
    fn sort_children_numbers_identifiers_in_the_sorted_order() {
        let l = with_rules(SORT_LIST);
        let skeleton = |src: &str| text(&l, src, 0, Idents::Indexed);
        assert_eq!(skeleton("[b, a]\n"), skeleton("[a, b]\n"));
        assert_eq!(
            skeleton("[b, a]\n"),
            r#"(module (expression_statement (list "[" $1 "," $2 "]")))"#
        );
        // The hashes agree with the texts.
        let shape = |src: &str| analyze(&l, src.as_bytes()).defs[0].shape;
        assert_eq!(shape("[b, a]\n"), shape("[a, b]\n"));
        assert_ne!(shape("[b, a]\n"), shape("[a, c]\n"));
    }

    #[test]
    fn sort_children_parent_is_a_condition() {
        let rules = r#"
[[rules]]
kind = "sort_children"
node = "list"
children = ["identifier"]
parent = "argument_list"
"#;
        assert_eq!(module(rules, "f([b, a])\n"), module(rules, "f([a, b])\n"));
        assert_ne!(module(rules, "x = [b, a]\n"), module(rules, "x = [a, b]\n"));
    }

    #[test]
    fn deeply_nested_sorted_nodes_do_not_overflow() {
        let deep = |a: &str, b: &str| {
            let n = 2000;
            format!("{}[{a}, {b}]{}\n", "[".repeat(n), "]".repeat(n))
        };
        let t = module(SORT_LIST, &deep("b", "a"));
        assert!(t.contains(r#"(identifier ="a") "," (identifier ="b")"#));
        assert_eq!(t, module(SORT_LIST, &deep("b", "a")));
    }

    /// Runs `f` on a thread with a 512 KiB stack.
    fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(f)
            .unwrap()
            .join()
            .unwrap()
    }

    #[test]
    fn sort_keys_are_bounded_for_a_self_nesting_sorted_kind() {
        // Every list holds an identifier and the next list: each level sorts a run of
        // two, whose keys would otherwise be the whole text below it. 4,000 levels is
        // enough: without MAX_SORT_NESTING the key walks recurse and overflow the
        // 512 KiB stack (they do from 500 levels), and without MAX_KEY_BYTES this test
        // takes over ten times as long and six times the memory (O(depth^2)).
        let deep = |n: usize, a: &str| format!("{}{a}{}\n", "[x, ".repeat(n), "]".repeat(n));
        let t = on_small_stack(move || module(SORT_LIST, &deep(4_000, "a")));
        assert!(t.contains(r#"(list "[" (identifier ="a") "," (identifier ="x") "]")"#));
        let m = |src: &str| module(SORT_LIST, src);
        assert_eq!(m(&deep(2_000, "a")), m(&deep(2_000, "a")));
        assert_ne!(m(&deep(2_000, "a")), m(&deep(2_000, "b")));
    }

    #[test]
    fn sort_keys_cut_at_the_limit_tie_and_keep_source_order() {
        // Two identifiers that agree on their first 4,096 key bytes and differ after.
        let long = "a".repeat(5000);
        let (b, c) = (format!("{long}b"), format!("{long}c"));
        let m = |src: &str| module(SORT_LIST, src);
        assert_ne!(m(&format!("[{c}, {b}]\n")), m(&format!("[{b}, {c}]\n")));
        // Keys that differ within the limit still sort.
        assert_eq!(m("[c, b]\n"), m("[b, c]\n"));
    }

    #[test]
    #[should_panic(expected = "the grammar has no node kind \"nope\"")]
    fn sort_children_kinds_are_checked() {
        with_rules("[[rules]]\nkind = \"sort_children\"\nnode = \"list\"\nchildren = [\"nope\"]\n");
    }

    /// A language on the test grammar whose dotted names are qualified, with these rules.
    fn qualified(rules: &str) -> Ready {
        with_rules(&format!(
            "qualified = [\"dotted_name\"]\nmodule_path = {{ separator = \".\" }}\n{rules}"
        ))
    }

    /// The module's `shape` under renames of modules and names.
    fn module_shape_under(
        l: &Ready,
        src: &str,
        modules: &[(&str, &str)],
        names: &[(&str, &str)],
    ) -> crate::domain::hash::Hash {
        let renames = crate::domain::renames::Renames {
            names: names
                .iter()
                .map(|&(a, b)| (a.to_string(), b.to_string()))
                .collect(),
            modules: modules
                .iter()
                .map(|&(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        };
        let p = crate::domain::parsed::parse_file(
            l,
            src.as_bytes(),
            crate::budget::Budget::unlimited(),
        )
        .unwrap();
        p.shape_under(0, &renames).unwrap().unwrap()
    }

    #[test]
    fn a_module_rename_is_declined_when_a_rule_touches_the_separator() {
        let module_shape = |l: &Ready, src: &str| analyze(l, src.as_bytes()).defs[0].shape;
        let src = "import a.b\n";
        // With no rule on the separator, the rename is applied.
        let plain = qualified("");
        assert_eq!(
            module_shape_under(&plain, src, &[("a.b", "c.d")], &[]),
            module_shape(&plain, "import c.d\n")
        );
        for rules in [
            "[[rules]]\nkind = \"drop_token\"\ntokens = [\".\"]\n",
            "[[rules]]\nkind = \"alias\"\nnode = \".\"\nas = \"dot\"\n",
            "[[rules]]\nkind = \"drop_token\"\ntokens = [\".\"]\n\
             [[rules]]\nkind = \"keep_lone_trailing\"\ntoken = \".\"\nparents = [\"dotted_name\"]\n",
        ] {
            let l = qualified(rules);
            // Declined: the node is written as usual...
            assert_eq!(
                module_shape_under(&l, src, &[("a.b", "c.d")], &[]),
                module_shape(&l, src),
                "{rules}"
            );
            // ...where names still apply to its leaves.
            assert_eq!(
                module_shape_under(&l, src, &[("a.b", "c.d")], &[("b", "z")]),
                module_shape(&l, "import a.z\n"),
                "{rules}"
            );
            // Also when the name has one component and so no separator child.
            assert_eq!(
                module_shape_under(&l, "import a\n", &[("a", "c.d")], &[]),
                module_shape(&l, "import a\n"),
                "{rules}"
            );
        }
    }

    #[test]
    #[should_panic(expected = "needs children")]
    fn sort_children_needs_children() {
        with_rules("[[rules]]\nkind = \"sort_children\"\nnode = \"list\"\nchildren = []\n");
    }
}
