//! The only file that names a language.

use std::sync::OnceLock;

use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::attach::{self, AttachRule};
use crate::config::LanguageConfig;
use crate::rules::check_config;

pub struct Language {
    pub name: &'static str,
    pub config: LanguageConfig,
    grammar: tree_sitter::Language,
    tags: tree_sitter::Query,
    files: GlobSet,
    attach: Vec<AttachRule>,
}

impl Language {
    /// The tree-sitter grammar.
    pub(crate) fn grammar(&self) -> &tree_sitter::Language {
        &self.grammar
    }

    /// The compiled tags query.
    pub(crate) fn tags(&self) -> &tree_sitter::Query {
        &self.tags
    }

    /// The compiled `attach` entries of the config.
    pub(crate) fn attach_rules(&self) -> &[AttachRule] {
        &self.attach
    }
}

struct Entry {
    grammar: fn() -> tree_sitter::Language,
    config_toml: &'static str,
    tags_scm: &'static str,
}

const ENTRIES: &[(&str, Entry)] = &[
    (
        "haskell",
        Entry {
            grammar: || tree_sitter_haskell::LANGUAGE.into(),
            config_toml: include_str!("../../../languages/haskell/language.toml"),
            tags_scm: include_str!("../../../languages/haskell/tags.scm"),
        },
    ),
    (
        "python",
        Entry {
            grammar: || tree_sitter_python::LANGUAGE.into(),
            config_toml: include_str!("../../../languages/python/language.toml"),
            tags_scm: include_str!("../../../languages/python/tags.scm"),
        },
    ),
];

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
    let tags = tree_sitter::Query::new(&grammar, tags_scm)
        .unwrap_or_else(|e| panic!("languages/{name}/tags.scm: {e}"));
    check_config(name, &grammar, &tags, &config);
    let attach = attach::compile(name, &grammar, &config);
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
        attach,
    }
}

/// The registered language whose grammar and data the unit tests of the generic
/// machinery use.
#[cfg(test)]
pub(crate) const TEST_GRAMMAR: &str = "python";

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
