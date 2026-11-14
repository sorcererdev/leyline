//! The only file that names a language.

use std::sync::OnceLock;

use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::config::{LanguageConfig, Rule};

pub struct Language {
    pub name: &'static str,
    pub config: LanguageConfig,
    grammar: tree_sitter::Language,
    tags: tree_sitter::Query,
    files: GlobSet,
}

impl Language {
    /// The tree-sitter grammar.
    pub fn grammar(&self) -> &tree_sitter::Language {
        &self.grammar
    }

    /// The compiled tags query.
    pub fn tags(&self) -> &tree_sitter::Query {
        &self.tags
    }
}

struct Entry {
    grammar: fn() -> tree_sitter::Language,
    config_toml: &'static str,
    tags_scm: &'static str,
}

const ENTRIES: &[(&str, Entry)] = &[(
    "python",
    Entry {
        grammar: || tree_sitter_python::LANGUAGE.into(),
        config_toml: include_str!("../../../languages/python/language.toml"),
        tags_scm: include_str!("../../../languages/python/tags.scm"),
    },
)];

fn build(
    name: &'static str,
    grammar: tree_sitter::Language,
    config_toml: &str,
    tags_scm: &str,
) -> Language {
    let config: LanguageConfig = toml::from_str(config_toml)
        .unwrap_or_else(|e| panic!("languages/{name}/language.toml: {e}"));
    assert_eq!(
        config.name, name,
        "languages/{name}/language.toml: name does not match its registry entry"
    );
    check_rules(name, &grammar, &config.rules);
    let tags = tree_sitter::Query::new(&grammar, tags_scm)
        .unwrap_or_else(|e| panic!("languages/{name}/tags.scm: {e}"));
    let mut files = GlobSetBuilder::new();
    for pattern in &config.files {
        let glob = Glob::new(pattern)
            .unwrap_or_else(|e| panic!("languages/{name}/language.toml: files: {e}"));
        files.add(glob);
    }
    let files = files
        .build()
        .unwrap_or_else(|e| panic!("languages/{name}/language.toml: files: {e}"));
    Language {
        name,
        config,
        grammar,
        tags,
        files,
    }
}

/// Panics if a rule names a node kind the grammar does not have, so that a rule left
/// behind by a grammar's renaming fails loudly instead of silently matching nothing.
fn check_rules(name: &str, grammar: &tree_sitter::Language, rules: &[Rule]) {
    let check = |kind: &str| {
        let known =
            grammar.id_for_node_kind(kind, true) != 0 || grammar.id_for_node_kind(kind, false) != 0;
        assert!(
            known,
            "languages/{name}/language.toml: rules: the grammar has no node kind {kind:?}"
        );
    };
    for rule in rules {
        match rule {
            Rule::DropToken { tokens } => tokens.iter().for_each(|t| check(t)),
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
            Rule::Alias { node, .. } | Rule::LeafText { node, .. } => check(node),
            Rule::Source { node, with_token } => {
                check(node);
                check(with_token);
            }
        }
    }
}

/// A language that is not registered, for tests of the generic machinery: the
/// grammar of the registered language `grammar_of` with its own config and tags query.
#[cfg(test)]
pub(crate) fn for_test(
    name: &'static str,
    grammar_of: &str,
    config_toml: &str,
    tags_scm: &str,
) -> Language {
    let grammar = by_name(grammar_of)
        .unwrap_or_else(|| panic!("no registered language {grammar_of}"))
        .grammar()
        .clone();
    build(name, grammar, config_toml, tags_scm)
}

/// All languages, sorted by name.
pub fn all() -> &'static [Language] {
    static ALL: OnceLock<Vec<Language>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut languages: Vec<Language> = ENTRIES
            .iter()
            .map(|(n, e)| build(n, (e.grammar)(), e.config_toml, e.tags_scm))
            .collect();
        languages.sort_by_key(|l| l.name);
        languages
    })
}

pub fn by_name(name: &str) -> Option<&'static Language> {
    all().iter().find(|l| l.name == name)
}

/// The language of a `/`-separated relative path, if any.
pub fn for_path(path: &str) -> Option<&'static Language> {
    all().iter().find(|l| {
        l.files.is_match(path)
            && !path
                .split('/')
                .any(|c| l.config.ignore.iter().any(|i| i == c))
    })
}
