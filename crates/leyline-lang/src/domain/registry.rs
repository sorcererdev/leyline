//! The only file that names a language.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::domain::attach::{self, AttachRule};
use crate::domain::config::{LanguageConfig, LikenessConfig, TestsConfig};
use crate::domain::rules::check_config;

pub struct Language {
    pub name: &'static str,
    pub config: LanguageConfig,
    grammar: tree_sitter::Language,
    tags: tree_sitter::Query,
    files: GlobSet,
    attach: Vec<AttachRule>,
    data: [u8; 32],
    deps: Option<&'static str>,
    setup: Option<&'static str>,
    setup_files: &'static [(&'static str, &'static str)],
    likeness: LikenessConfig,
    test_paths: Vec<String>,
    /// Each query asked of [`Language::query`], by its text, compiled once.
    queries: Mutex<Vec<(String, Arc<tree_sitter::Query>)>>,
    /// How many queries [`Language::query`] has compiled.
    compiled: AtomicUsize,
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

    /// The text of the language's `setup.toml`, if it has one: how `leyline setup`
    /// installs its indexer. Not part of [`Language::data_fingerprint`], nor of the key
    /// of any cached index.
    pub fn setup_toml(&self) -> Option<&'static str> {
        self.setup
    }

    /// The text of a file of the language's `setup/` directory, by its name: what
    /// `setup.toml`'s `files` name. Not part of [`Language::data_fingerprint`].
    pub fn setup_file(&self, name: &str) -> Option<&'static str> {
        self.setup_files
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, text)| *text)
    }

    /// The patterns of `tests.toml`; empty when the language has none. They are in
    /// gitignore syntax: a path one of them matches is test code. Not part of
    /// [`Language::data_fingerprint`].
    pub fn test_paths(&self) -> &[String] {
        &self.test_paths
    }

    /// For tests of the generic machinery: this language with the given
    /// `likeness.toml`. Panics, as loading does, if the text is not a valid one.
    #[doc(hidden)]
    pub fn with_likeness(mut self, likeness_toml: &str) -> Language {
        self.likeness = parse_likeness(self.name, &self.grammar, likeness_toml);
        self
    }

    /// What a literal is: the data of `likeness.toml`, empty when the language has none.
    pub(crate) fn likeness(&self) -> &LikenessConfig {
        &self.likeness
    }

    /// The tree-sitter grammar.
    pub(crate) fn grammar(&self) -> &tree_sitter::Language {
        &self.grammar
    }

    /// Whether `query` compiles for this language's grammar; the error says why not.
    pub fn check_query(&self, query: &str) -> Result<(), String> {
        tree_sitter::Query::new(&self.grammar, query)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// `query`, compiled for this language's grammar: once for the run, then the same
    /// compiled query for every file and every call. A query that does not compile is a
    /// bug of whoever wrote it, and a panic ([`Language::check_query`] tells beforehand).
    pub(crate) fn query(&self, query: &str) -> Arc<tree_sitter::Query> {
        let mut queries = self.queries.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((_, compiled)) = queries.iter().find(|(text, _)| text == query) {
            return Arc::clone(compiled);
        }
        let compiled = tree_sitter::Query::new(&self.grammar, query)
            .unwrap_or_else(|e| panic!("{}: query does not compile: {e}", self.name));
        self.compiled.fetch_add(1, Ordering::Relaxed);
        let compiled = Arc::new(compiled);
        queries.push((query.to_string(), Arc::clone(&compiled)));
        compiled
    }

    /// How many queries [`Language::query`] has compiled for this language so far: one
    /// per text asked, however many files it is asked of.
    #[doc(hidden)]
    pub fn queries_compiled(&self) -> usize {
        self.compiled.load(Ordering::Relaxed)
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
    setup_toml: Option<&'static str>,
    setup_files: &'static [(&'static str, &'static str)],
    likeness_toml: Option<&'static str>,
    tests_toml: Option<&'static str>,
}

const ENTRIES: &[(&str, Entry)] = &[
    (
        "haskell",
        Entry {
            grammar: || tree_sitter_haskell::LANGUAGE.into(),
            config_toml: include_str!("../../../../languages/haskell/language.toml"),
            tags_scm: include_str!("../../../../languages/haskell/tags.scm"),
            deps_toml: None,
            setup_toml: None,
            setup_files: &[],
            likeness_toml: Some(include_str!("../../../../languages/haskell/likeness.toml")),
            tests_toml: Some(include_str!("../../../../languages/haskell/tests.toml")),
        },
    ),
    (
        "javascript",
        Entry {
            grammar: || tree_sitter_javascript::LANGUAGE.into(),
            config_toml: include_str!("../../../../languages/javascript/language.toml"),
            tags_scm: include_str!("../../../../languages/javascript/tags.scm"),
            deps_toml: None,
            setup_toml: None,
            setup_files: &[],
            likeness_toml: Some(include_str!(
                "../../../../languages/javascript/likeness.toml"
            )),
            tests_toml: Some(include_str!("../../../../languages/javascript/tests.toml")),
        },
    ),
    (
        "json",
        Entry {
            grammar: || tree_sitter_json::LANGUAGE.into(),
            config_toml: include_str!("../../../../languages/json/language.toml"),
            tags_scm: include_str!("../../../../languages/json/tags.scm"),
            deps_toml: None,
            setup_toml: None,
            setup_files: &[],
            likeness_toml: None,
            tests_toml: None,
        },
    ),
    // Markdown's block grammar: sections and their headings. Its inline grammar is
    // not used.
    (
        "markdown",
        Entry {
            grammar: || tree_sitter_md::LANGUAGE.into(),
            config_toml: include_str!("../../../../languages/markdown/language.toml"),
            tags_scm: include_str!("../../../../languages/markdown/tags.scm"),
            deps_toml: None,
            setup_toml: None,
            setup_files: &[],
            likeness_toml: None,
            tests_toml: None,
        },
    ),
    (
        "python",
        Entry {
            grammar: || tree_sitter_python::LANGUAGE.into(),
            config_toml: include_str!("../../../../languages/python/language.toml"),
            tags_scm: include_str!("../../../../languages/python/tags.scm"),
            deps_toml: Some(include_str!("../../../../languages/python/deps.toml")),
            setup_toml: Some(include_str!("../../../../languages/python/setup.toml")),
            setup_files: &[
                (
                    "package.json",
                    include_str!("../../../../languages/python/setup/package.json"),
                ),
                (
                    "package-lock.json",
                    include_str!("../../../../languages/python/setup/package-lock.json"),
                ),
            ],
            likeness_toml: Some(include_str!("../../../../languages/python/likeness.toml")),
            tests_toml: Some(include_str!("../../../../languages/python/tests.toml")),
        },
    ),
    (
        "rust",
        Entry {
            grammar: || tree_sitter_rust::LANGUAGE.into(),
            config_toml: include_str!("../../../../languages/rust/language.toml"),
            tags_scm: include_str!("../../../../languages/rust/tags.scm"),
            deps_toml: None,
            setup_toml: None,
            setup_files: &[],
            likeness_toml: Some(include_str!("../../../../languages/rust/likeness.toml")),
            tests_toml: Some(include_str!("../../../../languages/rust/tests.toml")),
        },
    ),
    (
        "toml",
        Entry {
            grammar: || tree_sitter_toml_ng::LANGUAGE.into(),
            config_toml: include_str!("../../../../languages/toml/language.toml"),
            tags_scm: include_str!("../../../../languages/toml/tags.scm"),
            deps_toml: None,
            setup_toml: None,
            setup_files: &[],
            likeness_toml: None,
            tests_toml: None,
        },
    ),
    // TypeScript with JSX: another grammar, so another language, with TypeScript's tags
    // query, likeness and test paths (the two grammars have the same node kinds).
    (
        "tsx",
        Entry {
            grammar: || tree_sitter_typescript::LANGUAGE_TSX.into(),
            config_toml: include_str!("../../../../languages/tsx/language.toml"),
            tags_scm: include_str!("../../../../languages/typescript/tags.scm"),
            deps_toml: None,
            setup_toml: None,
            setup_files: &[],
            likeness_toml: Some(include_str!(
                "../../../../languages/typescript/likeness.toml"
            )),
            tests_toml: Some(include_str!("../../../../languages/typescript/tests.toml")),
        },
    ),
    (
        "typescript",
        Entry {
            grammar: || tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            config_toml: include_str!("../../../../languages/typescript/language.toml"),
            tags_scm: include_str!("../../../../languages/typescript/tags.scm"),
            deps_toml: None,
            setup_toml: None,
            setup_files: &[],
            likeness_toml: Some(include_str!(
                "../../../../languages/typescript/likeness.toml"
            )),
            tests_toml: Some(include_str!("../../../../languages/typescript/tests.toml")),
        },
    ),
];

/// The data files of one language, as they were read.
struct Files<'a> {
    config_toml: &'a str,
    tags_scm: &'a str,
    deps: Option<&'static str>,
    setup: Option<&'static str>,
    setup_files: &'static [(&'static str, &'static str)],
    likeness_toml: Option<&'a str>,
    tests_toml: Option<&'a str>,
}

/// The `likeness.toml` of language `name`; panics if it is not valid or names a node
/// kind the grammar does not have.
fn parse_likeness(name: &str, grammar: &tree_sitter::Language, text: &str) -> LikenessConfig {
    let likeness: LikenessConfig =
        toml::from_str(text).unwrap_or_else(|e| panic!("languages/{name}/likeness.toml: {e}"));
    for literal in &likeness.literals {
        for kind in std::iter::once(&literal.node).chain(&literal.keep) {
            let known = grammar.id_for_node_kind(kind, true) != 0
                || grammar.id_for_node_kind(kind, false) != 0;
            assert!(
                known,
                "languages/{name}/likeness.toml: literals: the grammar has no node kind {kind:?}"
            );
        }
    }
    likeness
}

/// The `tests.toml` of language `name`; panics if it is not valid.
fn parse_tests(name: &str, text: &str) -> TestsConfig {
    toml::from_str(text).unwrap_or_else(|e| panic!("languages/{name}/tests.toml: {e}"))
}

fn build(name: &'static str, grammar: tree_sitter::Language, files: Files) -> Language {
    let Files {
        config_toml,
        tags_scm,
        deps,
        setup,
        setup_files,
        likeness_toml,
        tests_toml,
    } = files;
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
    let likeness = likeness_toml
        .map(|text| parse_likeness(name, &grammar, text))
        .unwrap_or_default();
    let test_paths = tests_toml
        .map(|text| parse_tests(name, text).paths)
        .unwrap_or_default();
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
        setup,
        setup_files,
        likeness,
        test_paths,
        queries: Mutex::new(Vec::new()),
        compiled: AtomicUsize::new(0),
    }
}

/// The registered language whose grammar and data the unit tests of the generic
/// machinery use.
#[cfg(test)]
pub(crate) const TEST_GRAMMAR: &str = "python";

/// A language that is not registered, for tests of the generic machinery, in this
/// crate and in the others: the grammar of the registered language `grammar_of` with
/// its own config and tags query, and no `likeness.toml` or `tests.toml` (see
/// [`Language::with_likeness`]). Nothing finds it by name or by path; a test hands it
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
    let files = Files {
        config_toml,
        tags_scm,
        deps: None,
        setup: None,
        setup_files: &[],
        likeness_toml: None,
        tests_toml: None,
    };
    build(name, grammar, files)
}

/// All languages, sorted by name.
pub fn all() -> &'static [Language] {
    static ALL: OnceLock<Vec<Language>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut languages: Vec<Language> = ENTRIES
            .iter()
            .map(|(n, e)| {
                let files = Files {
                    config_toml: e.config_toml,
                    tags_scm: e.tags_scm,
                    deps: e.deps_toml,
                    setup: e.setup_toml,
                    setup_files: e.setup_files,
                    likeness_toml: e.likeness_toml,
                    tests_toml: e.tests_toml,
                };
                build(n, (e.grammar)(), files)
            })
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
