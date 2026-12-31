//! A language ready to parse: a language's data with its grammar, and what is compiled
//! from the two. It is had through the port ([`Grammars`](crate::Grammars)), or made for
//! a test by [`for_test`](crate::for_test).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::domain::attach::{self, AttachRule};
use crate::domain::config::LikenessConfig;
use crate::domain::registry::Language;
use crate::domain::rules::check_config;

/// A language with its grammar: what parsing a file of it needs. Its data is had through
/// [`Ready::language`].
// When the grammar crates go, `Ready` derefs to its `Language`.
pub struct Ready {
    language: &'static Language,
    /// What is made from the data and the grammar; shared by the copies a language made
    /// for a test is linked with (see [`Ready::unregistered`]).
    compiled: Arc<Compiled>,
}

/// What is compiled from a language's data for its grammar.
struct Compiled {
    grammar: tree_sitter::Language,
    tags: tree_sitter::Query,
    attach: Vec<AttachRule>,
    likeness: LikenessConfig,
    /// Each query asked of [`Ready::query`], by its text, compiled once.
    queries: Mutex<Vec<(String, Arc<tree_sitter::Query>)>>,
    /// How many queries [`Ready::query`] has compiled.
    count: AtomicUsize,
}

impl Ready {
    /// The language's data.
    pub fn language(&self) -> &'static Language {
        self.language
    }

    /// `language` with `grammar`. Checks the language's files against the grammar: the
    /// tags query compiles, the config's node kinds exist, the attach rules compile, the
    /// likeness file is valid and its node kinds exist. A file that fails is a bug of
    /// the build, and a panic naming the file.
    pub(crate) fn make(language: &'static Language, grammar: tree_sitter::Language) -> Ready {
        let name = language.name;
        let tags = tree_sitter::Query::new(&grammar, language.tags_scm())
            .unwrap_or_else(|e| panic!("languages/{name}/tags.scm: {e}"));
        check_config(name, &grammar, &tags, &language.config);
        let attach = attach::compile(name, &grammar, &language.config);
        let likeness = language
            .likeness_toml()
            .map(|text| parse_likeness(name, &grammar, text))
            .unwrap_or_default();
        let compiled = Compiled {
            grammar,
            tags,
            attach,
            likeness,
            queries: Mutex::new(Vec::new()),
            count: AtomicUsize::new(0),
        };
        Ready {
            language,
            compiled: Arc::new(compiled),
        }
    }

    /// `language`, registered nowhere, made ready with `grammar`: for tests. The
    /// language is kept for the process. While a language can still be turned back into
    /// a language ready, the language is linked to a copy of the answer that shares all
    /// of it, so that code which takes the answer as data and then parses parses with
    /// this one, never with a registered language of the same name.
    pub(crate) fn unregistered(language: Language, grammar: tree_sitter::Language) -> Ready {
        let language: &'static Language = Box::leak(Box::new(language));
        let ready = Ready::make(language, grammar);
        #[cfg(not(feature = "strict"))]
        {
            let copy = Ready {
                language,
                compiled: Arc::clone(&ready.compiled),
            };
            language.link_made_for_test(Box::leak(Box::new(copy)));
        }
        ready
    }

    /// For tests of the generic machinery: this language with the given
    /// `likeness.toml`, registered nowhere. Panics, as making a language ready does, if
    /// the text is not a valid one.
    #[doc(hidden)]
    pub fn with_likeness(self, likeness_toml: &str) -> Ready {
        let language = self.language.with_likeness_toml(likeness_toml);
        Ready::unregistered(language, self.compiled.grammar.clone())
    }

    /// What a literal is: the data of `likeness.toml`, empty when the language has none.
    pub(crate) fn likeness(&self) -> &LikenessConfig {
        &self.compiled.likeness
    }

    /// The tree-sitter grammar.
    pub(crate) fn grammar(&self) -> &tree_sitter::Language {
        &self.compiled.grammar
    }

    /// Whether `query` compiles for this language's grammar; the error says why not.
    pub fn check_query(&self, query: &str) -> Result<(), String> {
        tree_sitter::Query::new(&self.compiled.grammar, query)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// `query`, compiled for this language's grammar: once for the run, then the same
    /// compiled query for every file and every call. A query that does not compile is a
    /// bug of whoever wrote it, and a panic ([`Ready::check_query`] tells beforehand).
    pub(crate) fn query(&self, query: &str) -> Arc<tree_sitter::Query> {
        let compiled = &self.compiled;
        let mut queries = compiled.queries.lock().unwrap_or_else(|p| p.into_inner());
        if let Some((_, found)) = queries.iter().find(|(text, _)| text == query) {
            return Arc::clone(found);
        }
        let found = tree_sitter::Query::new(&compiled.grammar, query)
            .unwrap_or_else(|e| panic!("{}: query does not compile: {e}", self.language.name));
        compiled.count.fetch_add(1, Ordering::Relaxed);
        let found = Arc::new(found);
        queries.push((query.to_string(), Arc::clone(&found)));
        found
    }

    /// How many queries [`Ready::query`] has compiled for this language so far: one per
    /// text asked, however many files it is asked of.
    #[doc(hidden)]
    pub fn queries_compiled(&self) -> usize {
        self.compiled.count.load(Ordering::Relaxed)
    }

    /// The compiled tags query.
    pub(crate) fn tags(&self) -> &tree_sitter::Query {
        &self.compiled.tags
    }

    /// The compiled `attach` entries of the config.
    pub(crate) fn attach_rules(&self) -> &[AttachRule] {
        &self.compiled.attach
    }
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

#[cfg(test)]
mod tests {
    use crate::adapters::testing;
    use crate::domain::registry::{TEST_GRAMMAR, for_test};

    const CONFIG: &str = "name = \"synthetic\"\nfiles = [\"*.syn\"]\nignore = []\n\
                          normalization_version = 1\nidentifiers = [\"identifier\"]\n\
                          comments = [\"comment\"]\ncontainers = []\n\
                          transparent = [\"module\"]\nwiden_to = []\nmerge_adjacent = []\n\
                          keep_name = []\n";
    const TAGS: &str = "(function_definition name: (identifier) @name) @definition.function";

    #[test]
    #[should_panic(expected = "languages/synthetic/tags.scm")]
    fn a_tags_query_that_does_not_compile_names_its_file() {
        for_test(
            "synthetic",
            testing::ready(TEST_GRAMMAR),
            CONFIG,
            "(no_such_node) @definition.function",
        );
    }

    #[test]
    #[should_panic(expected = "languages/synthetic/language.toml: identifiers")]
    fn a_node_kind_the_grammar_lacks_names_its_file() {
        let config = CONFIG.replace("[\"identifier\"]", "[\"identifer\"]");
        for_test("synthetic", testing::ready(TEST_GRAMMAR), &config, TAGS);
    }

    #[test]
    #[should_panic(expected = "languages/synthetic/likeness.toml")]
    fn a_likeness_file_that_names_no_node_kind_names_its_file() {
        let made = for_test("synthetic", testing::ready(TEST_GRAMMAR), CONFIG, TAGS);
        let _ = made.with_likeness("[[literals]]\nnode = 'strin'\n");
    }

    /// A language made for a test, taken as data and turned back, is the same language
    /// ready: its compiled parts are those it was made with.
    #[cfg(not(feature = "strict"))]
    #[test]
    fn a_language_made_for_a_test_turns_back_into_itself() {
        let made = for_test("synthetic", testing::ready(TEST_GRAMMAR), CONFIG, TAGS);
        let data: &crate::Language = made.language();
        let back: &super::Ready = data;
        assert!(std::sync::Arc::ptr_eq(&made.compiled, &back.compiled));
        assert!(std::ptr::eq(made.language, back.language));
        let registered = testing::ready(TEST_GRAMMAR);
        assert!(!std::sync::Arc::ptr_eq(
            &made.compiled,
            &registered.compiled
        ));
    }
}
