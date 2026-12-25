//! Matching a language's normalisation rules ([`Rule`]) against nodes. The walker in
//! `normalize` asks; this module answers, and never writes anything itself.

use tree_sitter::Node;

use crate::domain::config::{LanguageConfig, Rule};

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
                with_child,
            } = rule
                && k == kind
                && (with_token.as_ref().is_some_and(|t| self.has_token(node, t))
                    || with_child
                        .as_ref()
                        .is_some_and(|c| has_named_child(node, c)))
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

    /// Whether `DropToken` skips an anonymous token of this kind, a child of `parent`
    /// when the caller knows it.
    pub(crate) fn drops_token(&self, token: Node, parent: Option<Node>) -> bool {
        self.rules().iter().any(|rule| match rule {
            Rule::DropToken { tokens, parents } => {
                tokens.iter().any(|t| t == token.kind())
                    && (parents.is_empty()
                        || parent
                            .or_else(|| token.parent())
                            .is_some_and(|p| parents.iter().any(|k| k == p.kind())))
            }
            _ => false,
        })
    }

    /// Whether any rule applies to nodes or tokens of this kind, under any condition.
    pub(crate) fn names_kind(&self, kind: &str) -> bool {
        self.rules().iter().any(|rule| match rule {
            Rule::DropToken { tokens, .. } => tokens.iter().any(|t| t == kind),
            Rule::KeepLoneTrailing { token, .. } => token == kind,
            Rule::SortChildren { node, children, .. } => {
                node == kind || children.iter().any(|c| c == kind)
            }
            Rule::DropNode { node, .. }
            | Rule::Unwrap { node, .. }
            | Rule::Alias { node, .. }
            | Rule::LeafText { node, .. }
            | Rule::Source { node, .. } => node == kind,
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

    /// The child kinds of the first `SortChildren` rule that matches `node`, whose
    /// parent is `parent` when the caller knows it.
    pub(crate) fn sorted_kinds<'t>(
        &self,
        node: Node<'t>,
        parent: Option<Node<'t>>,
    ) -> Option<&'r [String]> {
        self.rules().iter().find_map(|rule| match rule {
            Rule::SortChildren {
                node: k,
                children,
                parent: want,
            } if k == node.kind()
                && want.as_ref().is_none_or(|w| {
                    parent
                        .or_else(|| node.parent())
                        .is_some_and(|p| p.kind() == w)
                }) =>
            {
                Some(children.as_slice())
            }
            _ => None,
        })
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

/// Whether `node` has a direct named child of this kind.
fn has_named_child(node: Node, kind: &str) -> bool {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).any(|c| c.kind() == kind)
}

/// Panics if a field of the config names a node kind the grammar does not have, or a
/// definition kind the tags query does not capture, so that a typo or a name left behind
/// by a grammar's renaming fails loudly at start-up instead of silently matching nothing.
pub(crate) fn check_config(
    name: &str,
    grammar: &tree_sitter::Language,
    tags: &tree_sitter::Query,
    config: &LanguageConfig,
) {
    for (field, kinds) in [
        ("identifiers", &config.identifiers),
        ("comments", &config.comments),
        ("transparent", &config.transparent),
        ("widen_to", &config.widen_to),
        ("verbatim", &config.verbatim),
        ("qualified", &config.qualified),
    ] {
        for kind in kinds {
            check_node_kind(name, field, grammar, kind);
        }
    }
    let captured: Vec<&str> = tags
        .capture_names()
        .iter()
        .filter_map(|c| c.strip_prefix("definition."))
        .collect();
    for (field, kinds) in [
        ("containers", &config.containers),
        ("top_level_only", &config.top_level_only),
        ("merge_adjacent", &config.merge_adjacent),
        ("keep_name", &config.keep_name),
    ] {
        for kind in kinds {
            assert!(
                captured.contains(&kind.as_str()),
                "languages/{name}/language.toml: {field}: tags.scm captures no definition.{kind}"
            );
        }
    }
    check_join_next(name, grammar, config);
    for kind in &config.lead_comments {
        assert!(
            config.comments.contains(kind),
            "languages/{name}/language.toml: lead_comments: {kind:?} is not one of comments"
        );
    }
    check_module_path(name, grammar, config);
    assert!(
        config.name_prefixes.iter().all(|p| !p.is_empty()),
        "languages/{name}/language.toml: name_prefixes: a prefix is empty"
    );
    check_rules(name, grammar, &config.rules);
}

/// Panics if a `join_next` kind is not a node kind of the grammar, or is transparent or
/// a comment kind, as an `attach` kind is checked, or is not a named kind.
fn check_join_next(name: &str, grammar: &tree_sitter::Language, config: &LanguageConfig) {
    for kind in &config.join_next {
        check_node_kind(name, "join_next", grammar, kind);
        // The walk that joins sees named nodes only, so an anonymous token would never join.
        assert!(
            grammar.id_for_node_kind(kind, true) != 0,
            "languages/{name}/language.toml: join_next: {kind:?} is not a named node kind"
        );
        // A transparent node can hold definitions, which must stay members of the
        // container, not become part of another definition.
        assert!(
            !config.transparent.contains(kind),
            "languages/{name}/language.toml: join_next: {kind:?} is transparent"
        );
        // Comments are passed over on the way to the definition, so one would never join.
        assert!(
            !config.comments.contains(kind),
            "languages/{name}/language.toml: join_next: {kind:?} is a comment"
        );
    }
}

/// Panics if `qualified` is given without `module_path`, whose separator is the token
/// between a qualified name's components, or if the separator is empty or, when
/// `qualified` is given, not a token of the grammar.
fn check_module_path(name: &str, grammar: &tree_sitter::Language, config: &LanguageConfig) {
    let Some(module_path) = &config.module_path else {
        assert!(
            config.qualified.is_empty(),
            "languages/{name}/language.toml: qualified: needs module_path, whose separator \
             joins the components"
        );
        return;
    };
    assert!(
        !module_path.separator.is_empty(),
        "languages/{name}/language.toml: module_path: the separator is empty"
    );
    if !config.qualified.is_empty() {
        check_node_kind(name, "module_path", grammar, &module_path.separator);
    }
}

/// Panics unless the grammar has a node kind, named or anonymous, of this name.
pub(crate) fn check_node_kind(
    name: &str,
    field: &str,
    grammar: &tree_sitter::Language,
    kind: &str,
) {
    let known =
        grammar.id_for_node_kind(kind, true) != 0 || grammar.id_for_node_kind(kind, false) != 0;
    assert!(
        known,
        "languages/{name}/language.toml: {field}: the grammar has no node kind {kind:?}"
    );
}

/// Panics if a rule names a node kind the grammar does not have.
fn check_rules(name: &str, grammar: &tree_sitter::Language, rules: &[Rule]) {
    let check = |kind: &str| check_node_kind(name, "rules", grammar, kind);
    for rule in rules {
        match rule {
            Rule::DropToken { tokens, parents } => {
                tokens.iter().for_each(|t| check(t));
                parents.iter().for_each(|p| check(p));
            }
            Rule::KeepLoneTrailing { token, parents } => {
                check(token);
                parents.iter().for_each(|p| check(p));
            }
            Rule::DropNode {
                node,
                only_child,
                unless_descendant,
                parent,
                ..
            } => {
                check(node);
                [only_child, unless_descendant, parent]
                    .into_iter()
                    .flatten()
                    .for_each(|k| check(k));
            }
            Rule::Unwrap {
                node,
                unless_child,
                unless_token,
                parent,
            } => {
                check(node);
                unless_child.iter().for_each(|k| check(k));
                [unless_token, parent]
                    .into_iter()
                    .flatten()
                    .for_each(|k| check(k));
            }
            Rule::SortChildren {
                node,
                children,
                parent,
            } => {
                check(node);
                assert!(
                    !children.is_empty(),
                    "languages/{name}/language.toml: rules: a sort_children rule for {node:?} needs children"
                );
                children.iter().for_each(|k| check(k));
                parent.iter().for_each(|k| check(k));
            }
            Rule::Alias { node, .. } | Rule::LeafText { node, .. } => check(node),
            Rule::Source {
                node,
                with_token,
                with_child,
            } => {
                check(node);
                assert!(
                    with_token.is_some() || with_child.is_some(),
                    "languages/{name}/language.toml: rules: a source rule for {node:?} needs with_token or with_child"
                );
                [with_token, with_child]
                    .into_iter()
                    .flatten()
                    .for_each(|k| check(k));
            }
        }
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
