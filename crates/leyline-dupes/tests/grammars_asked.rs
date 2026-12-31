//! What gathering a revision's definitions asks of the grammars port: the language of
//! the files it parses and no other; and a grammar that cannot be had is an error of
//! the use case, never fewer definitions.

use std::collections::BTreeSet;
use std::sync::Mutex;

use sorcerer_leyline_dupes::{ALIKE_RUN, GatherError, definitions};
use sorcerer_leyline_history::{CommitId, Options, Repo, index_history};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Grammars, Language, NoGrammar, Ready};
use sorcerer_leyline_store::SqliteStore;
use sorcerer_leyline_testkit::TestRepo;

/// Hands every ask on to the tests' grammars, and keeps the name of each language asked.
#[derive(Default)]
struct Counting {
    asked: Mutex<Vec<&'static str>>,
}

impl Grammars for Counting {
    fn ready(&self, language: &'static Language) -> Result<&'static Ready, NoGrammar> {
        self.asked.lock().unwrap().push(language.name);
        testing::grammars().ready(language)
    }
}

/// Gives no grammar at all.
struct Refusing;

impl Grammars for Refusing {
    fn ready(&self, language: &'static Language) -> Result<&'static Ready, NoGrammar> {
        Err(NoGrammar {
            language: language.name,
            why: "refused for the test".to_string(),
        })
    }
}

/// A repository of one language and a file of no language, its history indexed with the
/// tests' grammars, and the commit at `HEAD`.
fn one_language(dir: &tempfile::TempDir) -> (TestRepo, Repo, SqliteStore, CommitId) {
    let r = TestRepo::new();
    r.write("a.py", "def f(x):\n    return x + 1\n");
    r.write("b.py", "def g(y):\n    return y * 2\n");
    r.write("notes.txt", "hello\n");
    r.commit("c");
    let languages: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    let mut store = SqliteStore::open(&dir.path().join("s.db"), &languages).unwrap();
    let repo = Repo::discover(r.path()).unwrap();
    let head = repo.resolve("HEAD").unwrap();
    index_history(
        &repo,
        &mut store,
        testing::grammars(),
        std::slice::from_ref(&head),
        &Options::default(),
    )
    .unwrap();
    (r, repo, store, head)
}

#[test]
fn the_definitions_of_one_language_ask_for_that_language_only() {
    let dir = tempfile::tempdir().unwrap();
    let (_r, repo, store, head) = one_language(&dir);
    let counting = Counting::default();
    let defs = definitions(
        &repo,
        &store,
        &counting,
        &head,
        &Options::default(),
        ALIKE_RUN,
    )
    .unwrap();
    assert!(!defs.is_empty());
    let asked = counting.asked.lock().unwrap().clone();
    assert_eq!(asked, ["python"], "asked once, for the one language");
    let languages: BTreeSet<&str> = asked.into_iter().collect();
    assert_eq!(languages, BTreeSet::from(["python"]));
}

#[test]
fn a_grammar_that_cannot_be_had_is_an_error_of_the_use_case() {
    let dir = tempfile::tempdir().unwrap();
    let (_r, repo, store, head) = one_language(&dir);
    let err = definitions(
        &repo,
        &store,
        &Refusing,
        &head,
        &Options::default(),
        ALIKE_RUN,
    )
    .unwrap_err();
    assert!(matches!(err, GatherError::NoGrammar(_)), "{err:?}");
    assert_eq!(
        err.to_string(),
        "the python grammar could not be had: refused for the test"
    );
}
