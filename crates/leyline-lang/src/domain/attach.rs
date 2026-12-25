//! Nodes that join the definition they name ([`LanguageConfig::attach`]): which nodes
//! can, and the name each one gives. Where they join is decided in `extract`.

use std::collections::HashMap;
use std::ops::Range;

use regex::bytes::Regex;
use tree_sitter::Node;

use crate::domain::config::LanguageConfig;
use crate::domain::rules::check_node_kind;

/// One compiled `attach` entry.
pub(crate) struct AttachRule {
    kind: String,
    pattern: Regex,
}

/// The `attach` entries of a language, compiled. Panics, naming the field, if one names
/// a node kind the grammar does not have, a transparent kind or a comment kind, or has
/// a pattern that does not compile or has no capture group.
pub(crate) fn compile(
    name: &str,
    grammar: &tree_sitter::Language,
    config: &LanguageConfig,
) -> Vec<AttachRule> {
    let field = format!("languages/{name}/language.toml: attach");
    config
        .attach
        .iter()
        .map(|a| {
            check_node_kind(name, "attach", grammar, &a.node);
            // A transparent node can hold definitions, which must stay members of
            // the container, not become part of another definition.
            assert!(
                !config.transparent.contains(&a.node),
                "{field}: {:?} is transparent",
                a.node
            );
            // Comments are passed over when looking for adjacent nodes, so one would
            // never attach.
            assert!(
                !config.comments.contains(&a.node),
                "{field}: {:?} is a comment",
                a.node
            );
            let pattern =
                Regex::new(&a.name).unwrap_or_else(|e| panic!("{field}: {:?}: {e}", a.name));
            assert!(
                pattern.captures_len() > 1,
                "{field}: the pattern {:?} has no capture group",
                a.name
            );
            AttachRule {
                kind: a.node.clone(),
                pattern,
            }
        })
        .collect()
}

/// The names that attachable nodes give, each computed once per node. A node's pattern
/// is matched against its text, which the `regex` crate does in time linear in it.
pub(crate) struct Attachables<'a> {
    rules: &'a [AttachRule],
    name_trim: &'a str,
    source: &'a [u8],
    /// Node id to the name it gives, if any, with its byte range (see `lookup`).
    names: HashMap<usize, Option<(String, Range<usize>)>>,
}

impl<'a> Attachables<'a> {
    pub(crate) fn new(rules: &'a [AttachRule], name_trim: &'a str, source: &'a [u8]) -> Self {
        Attachables {
            rules,
            name_trim,
            source,
            names: HashMap::new(),
        }
    }

    /// Whether the language attaches any nodes at all.
    pub(crate) fn any(&self) -> bool {
        !self.rules.is_empty()
    }

    /// The name `node` gives, after `name_trim`: the first capture group of the first
    /// rule for its kind whose pattern matches its text; and that group's byte range
    /// in the source, before trimming.
    fn lookup(&mut self, node: Node) -> Option<&(String, Range<usize>)> {
        if !self.rules.iter().any(|r| r.kind == node.kind()) {
            return None;
        }
        let (rules, trim, source) = (self.rules, self.name_trim, self.source);
        self.names
            .entry(node.id())
            .or_insert_with(|| {
                let text = source.get(node.byte_range())?;
                rules
                    .iter()
                    .filter(|r| r.kind == node.kind())
                    .find_map(|r| {
                        let group = r.pattern.captures(text)?.get(1)?;
                        let name = String::from_utf8_lossy(group.as_bytes());
                        let name = name.trim_matches(|ch| trim.contains(ch)).to_string();
                        let at = node.start_byte();
                        Some((name, at + group.start()..at + group.end()))
                    })
            })
            .as_ref()
    }

    /// Whether `node` is attachable and names `name`.
    pub(crate) fn names(&mut self, node: Node, name: &str) -> bool {
        self.lookup(node).is_some_and(|(n, _)| n == name)
    }

    /// The byte range in the source of the name an attachable node gives, untrimmed;
    /// empty if it gives none.
    pub(crate) fn span(&mut self, node: Node) -> Range<usize> {
        self.lookup(node).map_or(0..0, |(_, span)| span.clone())
    }
}
