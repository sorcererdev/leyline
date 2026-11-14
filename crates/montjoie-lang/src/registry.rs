//! The only file that names a language.

use std::sync::OnceLock;

use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::config::LanguageConfig;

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

fn build(name: &'static str, entry: &Entry) -> Language {
    let config: LanguageConfig = toml::from_str(entry.config_toml)
        .unwrap_or_else(|e| panic!("languages/{name}/language.toml: {e}"));
    assert_eq!(
        config.name, name,
        "languages/{name}/language.toml: name does not match its registry entry"
    );
    let grammar = (entry.grammar)();
    let tags = tree_sitter::Query::new(&grammar, entry.tags_scm)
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

/// All languages, sorted by name.
pub fn all() -> &'static [Language] {
    static ALL: OnceLock<Vec<Language>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut languages: Vec<Language> = ENTRIES.iter().map(|(n, e)| build(n, e)).collect();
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
