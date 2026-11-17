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
    data: [u8; 32],
    deps: Option<&'static str>,
}

impl Language {
    /// BLAKE3 of the language's data files as they were read: `language.toml`, then
    /// `tags.scm`, each after its length in bytes. Whatever the data decides (hashes,
    /// which files are the language's, what is a definition) can change only when
    /// this does.
    pub fn data_fingerprint(&self) -> [u8; 32] {
        self.data
    }

    /// The text of the language's `deps.toml`, if it has one: what the dependency half
    /// knows about the language. Not part of [`Language::data_fingerprint`].
    pub fn deps_toml(&self) -> Option<&'static str> {
        self.deps
    }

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
    deps_toml: Option<&'static str>,
}

const ENTRIES: &[(&str, Entry)] = &[
    (
        "haskell",
        Entry {
            grammar: || tree_sitter_haskell::LANGUAGE.into(),
            config_toml: include_str!("../../../languages/haskell/language.toml"),
            tags_scm: include_str!("../../../languages/haskell/tags.scm"),
            deps_toml: None,
        },
    ),
    (
        "python",
        Entry {
            grammar: || tree_sitter_python::LANGUAGE.into(),
            config_toml: include_str!("../../../languages/python/language.toml"),
            tags_scm: include_str!("../../../languages/python/tags.scm"),
            deps_toml: Some(include_str!("../../../languages/python/deps.toml")),
        },
    ),
];

fn build(
    name: &'static str,
    grammar: tree_sitter::Language,
    config_toml: &str,
    tags_scm: &str,
    deps: Option<&'static str>,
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
    let mut data = blake3::Hasher::new();
    for file in [config_toml, tags_scm] {
        data.update(&(file.len() as u64).to_le_bytes());
        data.update(file.as_bytes());
    }
    Language {
        name,
        config,
        grammar,
        tags,
        files,
        attach,
        data: data.finalize().into(),
        deps,
    }
}

/// The registered language whose grammar and data the unit tests of the generic
/// machinery use.
#[cfg(test)]
pub(crate) const TEST_GRAMMAR: &str = "python";

/// A language that is not registered, for tests of the generic machinery, in this
/// crate and in the others: the grammar of the registered language `grammar_of` with
/// its own config and tags query. Nothing finds it by name or by path; a test hands it
/// to the functions that take a language.
#[doc(hidden)]
pub fn for_test(
    name: &'static str,
    grammar_of: &str,
    config_toml: &str,
    tags_scm: &str,
) -> Language {
    let grammar = by_name(grammar_of)
        .unwrap_or_else(|| panic!("no registered language {grammar_of}"))
        .grammar()
        .clone();
    build(name, grammar, config_toml, tags_scm, None)
}

/// All languages, sorted by name.
pub fn all() -> &'static [Language] {
    static ALL: OnceLock<Vec<Language>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut languages: Vec<Language> = ENTRIES
            .iter()
            .map(|(n, e)| build(n, (e.grammar)(), e.config_toml, e.tags_scm, e.deps_toml))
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

#[cfg(test)]
mod tests {
    use super::{TEST_GRAMMAR, all, for_test};

    const TAGS: &str = "(function_definition name: (identifier) @name) @definition.function";

    fn config(ignore: &str) -> String {
        format!(
            "name = \"synthetic\"\nfiles = [\"*.syn\"]\nignore = {ignore}\n\
             normalization_version = 1\nidentifiers = [\"identifier\"]\n\
             comments = [\"comment\"]\ncontainers = []\ntransparent = [\"module\"]\n\
             widen_to = []\nmerge_adjacent = []\nkeep_name = []\n"
        )
    }

    /// The data fingerprint moves with any byte of either data file, also where no
    /// hash of a definition could: here a directory to leave out, and a comment in the
    /// tags query.
    #[test]
    fn the_data_fingerprint_covers_both_files() {
        let lang =
            |ignore: &str, tags: &str| for_test("synthetic", TEST_GRAMMAR, &config(ignore), tags);
        let base = lang("[]", TAGS).data_fingerprint();
        assert_eq!(base, lang("[]", TAGS).data_fingerprint());
        assert_ne!(base, lang("[\"vendor\"]", TAGS).data_fingerprint());
        let commented = format!("; a comment\n{TAGS}");
        assert_ne!(base, lang("[]", &commented).data_fingerprint());
        // A byte moved from one file's end to the other's start is another fingerprint.
        let (a, b) = (
            for_test(
                "synthetic",
                TEST_GRAMMAR,
                &format!("{}\n", config("[]")),
                TAGS,
            ),
            for_test(
                "synthetic",
                TEST_GRAMMAR,
                &config("[]"),
                &format!("\n{TAGS}"),
            ),
        );
        assert_ne!(a.data_fingerprint(), b.data_fingerprint());
        // The registered languages differ from each other.
        let registered: Vec<[u8; 32]> = all().iter().map(|l| l.data_fingerprint()).collect();
        assert_ne!(registered[0], registered[1]);
    }
}
