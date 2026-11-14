//! Matching a language's normalisation rules ([`Rule`]) against nodes. The walker in
//! `normalize` asks; this module answers, and never writes anything itself.

use tree_sitter::Node;

use crate::config::{LanguageConfig, Rule};

/// What the node rules decide for one node that is not a comment.
pub(crate) enum Decision<'t, 'r> {
    /// Write the node's exact source text and do not descend (`Source`).
    Source,
    /// Write nothing (`DropNode`).
    Drop,
    /// Write this child in the node's place (`Unwrap`).
    Unwrap(Node<'t>),
    /// Write the node, under this kind when an `Alias` gives one.
    Keep(Option<&'r str>),
}

/// The rules of one language.
pub(crate) struct Rules<'r> {
    config: &'r LanguageConfig,
}

impl<'r> Rules<'r> {
    pub(crate) fn new(config: &'r LanguageConfig) -> Self {
        Rules { config }
    }

    fn rules(&self) -> &'r [Rule] {
        &self.config.rules
    }

    pub(crate) fn is_comment(&self, node: Node) -> bool {
        self.config.comments.iter().any(|k| k == node.kind())
    }

    /// `Source`, `DropNode`, `Unwrap` and `Alias`, in that order, for a node that is
    /// not a comment. `parent` is the node's parent when the caller knows it; when it
    /// is None and a rule needs it, it is looked up.
    pub(crate) fn decide<'t>(&self, node: Node<'t>, parent: Option<Node<'t>>) -> Decision<'t, 'r> {
        let kind = node.kind();
        let parent_is = |want: &str| {
            parent
                .or_else(|| node.parent())
                .is_some_and(|p| p.kind() == want)
        };
        for rule in self.rules() {
            if let Rule::Source {
                node: k,
                with_token,
            } = rule
                && k == kind
                && self.has_token(node, with_token)
            {
                return Decision::Source;
            }
        }
        for rule in self.rules() {
            if let Rule::DropNode {
                node: k,
                only_child,
                unless_descendant,
                empty,
                parent,
            } = rule
                && k == kind
            {
                let (count, first) = self.named_children(node);
                let holds = (!empty || count == 0)
                    && only_child
                        .as_ref()
                        .is_none_or(|c| count == 1 && first.is_some_and(|f| f.kind() == c))
                    && unless_descendant
                        .as_ref()
                        .is_none_or(|d| !has_descendant(node, d))
                    && parent.as_ref().is_none_or(|p| parent_is(p));
                if holds {
                    return Decision::Drop;
                }
            }
        }
        for rule in self.rules() {
            if let Rule::Unwrap {
                node: k,
                unless_child,
                unless_token,
                parent,
            } = rule
                && k == kind
                && let (1, Some(child)) = self.named_children(node)
                && !unless_child.iter().any(|u| u == child.kind())
                && unless_token
                    .as_ref()
                    .is_none_or(|t| !self.has_token(node, t))
                && parent.as_ref().is_none_or(|p| parent_is(p))
            {
                return Decision::Unwrap(child);
            }
        }
        let alias = self.rules().iter().find_map(|rule| match rule {
            Rule::Alias { node: k, as_kind } if k == kind => Some(as_kind.as_str()),
            _ => None,
        });
        Decision::Keep(alias)
    }

    /// Whether `DropToken` skips an anonymous token of this kind.
    pub(crate) fn drops_token(&self, kind: &str) -> bool {
        self.rules().iter().any(|rule| match rule {
            Rule::DropToken { tokens } => tokens.iter().any(|t| t == kind),
            _ => false,
        })
    }

    /// The ids of `node`'s children that `KeepLoneTrailing` keeps.
    pub(crate) fn kept_tokens(&self, node: Node) -> Vec<usize> {
        let mut kept = Vec::new();
        for rule in self.rules() {
            let Rule::KeepLoneTrailing { token, parents } = rule else {
                continue;
            };
            if !parents.iter().any(|p| p == node.kind()) {
                continue;
            }
            // The children that are not comments, with their field names.
            let mut children = Vec::new();
            let mut cursor = node.walk();
            if cursor.goto_first_child() {
                loop {
                    let child = cursor.node();
                    if !self.is_comment(child) {
                        children.push((child, cursor.field_name()));
                    }
                    if !cursor.goto_next_sibling() {
                        break;
                    }
                }
            }
            let is_token = |c: &Node| !c.is_named() && c.kind() == token;
            let mut hits = children
                .iter()
                .enumerate()
                .filter(|(_, (c, _))| is_token(c));
            if let (Some((i, (tok, _))), None) = (hits.next(), hits.next()) {
                let before = i.checked_sub(1).map(|j| children[j].1);
                let ends = match children.get(i + 1) {
                    None => true,
                    Some((next, field)) => !next.is_named() || Some(*field) != before,
                };
                if ends {
                    kept.push(tok.id());
                }
            }
        }
        kept
    }

    /// `text` after every `LeafText` rule for a leaf of this kind.
    pub(crate) fn leaf_text(&self, kind: &str, mut text: Vec<u8>) -> Vec<u8> {
        for rule in self.rules() {
            let Rule::LeafText {
                node,
                remove_chars,
                lowercase,
                clear,
            } = rule
            else {
                continue;
            };
            if node != kind {
                continue;
            }
            if *clear {
                text.clear();
            }
            if !remove_chars.is_empty() {
                text = remove(&text, remove_chars);
            }
            if *lowercase {
                text.make_ascii_lowercase();
            }
        }
        text
    }

    /// How many named children `node` has, comments aside (2 means two or more), and
    /// the first of them.
    fn named_children<'t>(&self, node: Node<'t>) -> (usize, Option<Node<'t>>) {
        let mut cursor = node.walk();
        let mut count = 0;
        let mut first = None;
        if cursor.goto_first_child() {
            loop {
                let child = cursor.node();
                if child.is_named() && !self.is_comment(child) {
                    count += 1;
                    first = first.or(Some(child));
                    if count == 2 {
                        break;
                    }
                }
                if !cursor.goto_next_sibling() {
                    break;
                }
            }
        }
        (count, first)
    }

    /// Whether `node` has a direct anonymous child of kind `token`.
    fn has_token(&self, node: Node, token: &str) -> bool {
        let mut cursor = node.walk();
        node.children(&mut cursor)
            .any(|c| !c.is_named() && c.kind() == token)
    }
}

/// Whether any node strictly inside `node` is of this kind; iterative.
fn has_descendant(node: Node, kind: &str) -> bool {
    let mut cursor = node.walk();
    if !cursor.goto_first_child() {
        return false;
    }
    loop {
        if cursor.node().kind() == kind {
            return true;
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() || cursor.node().id() == node.id() {
                return false;
            }
        }
    }
}

/// `text` without any of the characters in `chars`; bytes that are not UTF-8 stay.
fn remove(text: &[u8], chars: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    for chunk in text.utf8_chunks() {
        for ch in chunk.valid().chars() {
            if !chars.contains(ch) {
                let mut buf = [0; 4];
                out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
            }
        }
        out.extend_from_slice(chunk.invalid());
    }
    out
}
