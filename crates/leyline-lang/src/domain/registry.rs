//! The only file that names a language.

use std::sync::OnceLock;

use globset::{Glob, GlobSet, GlobSetBuilder};

use crate::domain::config::{LanguageConfig, TestsConfig};
use crate::domain::ready::Ready;

/// A language's data: what its files in `languages/` say. It needs no grammar; a
/// language ready to parse ([`Ready`]) is had for it through the port
/// ([`Grammars`](crate::Grammars)).
pub struct Language {
    pub name: &'static str,
    pub config: LanguageConfig,
    files: GlobSet,
    data: [u8; 32],
    deps: Option<&'static str>,
    setup: Option<&'static str>,
    setup_files: &'static [(&'static str, &'static str)],
    test_paths: Vec<String>,
    /// The text of `tags.scm`.
    tags_scm: String,
    /// The text of `likeness.toml`, if the language has one.
    likeness_toml: Option<String>,
    /// For a language made by [`for_test`] or [`Ready::with_likeness`], the language
    /// ready that was made with it, so that code which takes it as data and then parses
    /// with it parses with that one. Empty for a registered language.
    #[cfg(not(feature = "strict"))]
    made_for_test: OnceLock<&'static Ready>,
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

    /// The text of `tags.scm`, compiled when the language is made ready.
    pub(crate) fn tags_scm(&self) -> &str {
        &self.tags_scm
    }

    /// The text of `likeness.toml`, checked when the language is made ready.
    pub(crate) fn likeness_toml(&self) -> Option<&str> {
        self.likeness_toml.as_deref()
    }

    /// This language's data with another `likeness.toml`, registered nowhere.
    pub(crate) fn with_likeness_toml(&self, likeness_toml: &str) -> Language {
        Language {
            name: self.name,
            config: self.config.clone(),
            files: self.files.clone(),
            data: self.data,
            deps: self.deps,
            setup: self.setup,
            setup_files: self.setup_files,
            test_paths: self.test_paths.clone(),
            tags_scm: self.tags_scm.clone(),
            likeness_toml: Some(likeness_toml.to_string()),
            #[cfg(not(feature = "strict"))]
            made_for_test: OnceLock::new(),
        }
    }

    /// The language ready that was made with this language by [`for_test`] or
    /// [`Ready::with_likeness`]; None for a registered language.
    #[cfg(not(feature = "strict"))]
    pub(crate) fn made_for_test(&self) -> Option<&'static Ready> {
        self.made_for_test.get().copied()
    }

    /// Records the language ready made with this language, once.
    #[cfg(not(feature = "strict"))]
    pub(crate) fn link_made_for_test(&self, ready: &'static Ready) {
        assert!(
            self.made_for_test.set(ready).is_ok(),
            "{}: a language made for a test is made ready once",
            self.name
        );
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

/// The grammar compiled into the program for the registered language `name`, if any:
/// what the compiled-in adapter makes a language ready with.
pub(crate) fn compiled_grammar(name: &str) -> Option<tree_sitter::Language> {
    ENTRIES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, e)| (e.grammar)())
}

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

/// The `tests.toml` of language `name`; panics if it is not valid.
fn parse_tests(name: &str, text: &str) -> TestsConfig {
    toml::from_str(text).unwrap_or_else(|e| panic!("languages/{name}/tests.toml: {e}"))
}

/// The data of language `name`, from its files; panics, naming the file, if one is not
/// valid. What needs the grammar is checked when the language is made ready.
fn build(name: &'static str, files: Files) -> Language {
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
    let mut files = GlobSetBuilder::new();
    for pattern in &config.files {
        let glob = Glob::new(pattern)
            .unwrap_or_else(|e| panic!("languages/{name}/language.toml: files: {e}"));
        files.add(glob);
    }
    let files = files
        .build()
        .unwrap_or_else(|e| panic!("languages/{name}/language.toml: files: {e}"));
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
        files,
        data: data.finalize().into(),
        deps,
        setup,
        setup_files,
        test_paths,
        tags_scm: tags_scm.to_string(),
        likeness_toml: likeness_toml.map(str::to_string),
        #[cfg(not(feature = "strict"))]
        made_for_test: OnceLock::new(),
    }
}

/// The registered language whose grammar and data the unit tests of the generic
/// machinery use.
#[cfg(test)]
pub(crate) const TEST_GRAMMAR: &str = "python";

/// A language that is not registered, for tests of the generic machinery, in this
/// crate and in the others, made ready at once: the grammar of `grammar_of` with its own
/// config and tags query, and no `likeness.toml` or `tests.toml` (see
/// [`Ready::with_likeness`]). Nothing finds it by name or by path; a test hands it to
/// the functions that take a language. Panics, as making a language ready does, if a
/// file is not valid.
#[doc(hidden)]
pub fn for_test(
    name: &'static str,
    grammar_of: &Ready,
    config_toml: &str,
    tags_scm: &str,
) -> Ready {
    let files = Files {
        config_toml,
        tags_scm,
        deps: None,
        setup: None,
        setup_files: &[],
        likeness_toml: None,
        tests_toml: None,
    };
    Ready::unregistered(build(name, files), grammar_of.grammar().clone())
}

/// All languages' data, sorted by name. No grammar is asked for.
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
                build(n, files)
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
    use crate::adapters::testing;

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
        let grammar = testing::ready(TEST_GRAMMAR);
        let lang = |ignore: &str, tags: &str| for_test("synthetic", grammar, &config(ignore), tags);
        let base = lang("[]", TAGS).language().data_fingerprint();
        assert_eq!(base, lang("[]", TAGS).language().data_fingerprint());
        assert_ne!(
            base,
            lang("[\"vendor\"]", TAGS).language().data_fingerprint()
        );
        let commented = format!("; a comment\n{TAGS}");
        assert_ne!(base, lang("[]", &commented).language().data_fingerprint());
        // A byte moved from one file's end to the other's start is another fingerprint.
        let (a, b) = (
            for_test("synthetic", grammar, &format!("{}\n", config("[]")), TAGS),
            for_test("synthetic", grammar, &config("[]"), &format!("\n{TAGS}")),
        );
        assert_ne!(
            a.language().data_fingerprint(),
            b.language().data_fingerprint()
        );
        // The registered languages differ from each other.
        let registered: Vec<[u8; 32]> = all().iter().map(|l| l.data_fingerprint()).collect();
        assert_ne!(registered[0], registered[1]);
    }
}
