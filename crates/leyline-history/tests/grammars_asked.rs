//! What the use cases ask of the grammars port: the languages of the files they really
//! parse, and nothing for a blob whose definitions the store already holds; and a
//! grammar that cannot be had is an error of the use case, never fewer definitions.

use std::collections::BTreeSet;
use std::sync::Mutex;

use sorcerer_leyline_history::{
    CommitId, Error, Options, Repo, index_history, index_tree, semantic_diff,
};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Grammars, Language, NoGrammar, Ready};
use sorcerer_leyline_store::SqliteStore;
use sorcerer_leyline_testkit::TestRepo;

/// Hands every ask on to the tests' grammars, and keeps the name of each language asked.
#[derive(Default)]
struct Counting {
    asked: Mutex<Vec<&'static str>>,
}

impl Counting {
    fn asked(&self) -> Vec<&'static str> {
        self.asked.lock().unwrap().clone()
    }

    fn languages(&self) -> BTreeSet<&'static str> {
        self.asked().into_iter().collect()
    }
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

fn open_store(dir: &tempfile::TempDir) -> SqliteStore {
    let langs: Vec<(&str, u32, [u8; 32])> = sorcerer_leyline_lang::all()
        .iter()
        .map(|l| (l.name, l.config.normalization_version, l.data_fingerprint()))
        .collect();
    SqliteStore::open(&dir.path().join("store.db"), &langs).unwrap()
}

/// A repository of one language, and a file of no language: two commits, the second
/// changing one file and adding another.
fn one_language() -> (TestRepo, Repo, CommitId, CommitId) {
    let r = TestRepo::new();
    r.write("a.py", "def f():\n    return 1\n");
    r.write("notes.txt", "hello\n");
    let c1 = r.commit("one");
    r.write("a.py", "def f():\n    return 2\n");
    r.write("b.py", "def g():\n    return 3\n");
    let c2 = r.commit("two");
    let repo = Repo::discover(r.path()).unwrap();
    let (c1, c2) = (repo.resolve(&c1).unwrap(), repo.resolve(&c2).unwrap());
    (r, repo, c1, c2)
}

#[test]
fn indexing_a_history_of_one_language_asks_for_that_language_only() {
    let (_r, repo, _c1, c2) = one_language();
    let dir = tempfile::tempdir().unwrap();
    let mut store = open_store(&dir);
    let counting = Counting::default();
    index_history(&repo, &mut store, &counting, &[c2], &Options::default()).unwrap();
    assert_eq!(counting.languages(), BTreeSet::from(["python"]));
}

#[test]
fn a_diff_of_one_language_asks_for_that_language_only() {
    let (_r, repo, c1, c2) = one_language();
    let dir = tempfile::tempdir().unwrap();
    let mut store = open_store(&dir);
    let counting = Counting::default();
    semantic_diff(&repo, &mut store, &counting, &c1, &c2, &Options::default()).unwrap();
    assert_eq!(counting.languages(), BTreeSet::from(["python"]));
}

#[test]
fn a_blob_the_store_holds_asks_for_no_grammar() {
    let (_r, repo, c1, c2) = one_language();
    let dir = tempfile::tempdir().unwrap();
    let mut store = open_store(&dir);
    let first = Counting::default();
    index_tree(&repo, &mut store, &first, &c1, &Options::default()).unwrap();
    assert_eq!(first.languages(), BTreeSet::from(["python"]));

    // The root commit's one file is cached by the tree's index: its record asks nothing.
    let root = Counting::default();
    index_history(
        &repo,
        &mut store,
        &root,
        std::slice::from_ref(&c1),
        &Options::default(),
    )
    .unwrap();
    assert_eq!(root.asked(), Vec::<&str>::new());

    // Every blob of the second commit was parsed for its record: indexing its tree asks
    // nothing.
    index_history(
        &repo,
        &mut store,
        &Counting::default(),
        std::slice::from_ref(&c2),
        &Options::default(),
    )
    .unwrap();
    let again = Counting::default();
    let summary = index_tree(&repo, &mut store, &again, &c2, &Options::default()).unwrap();
    assert_eq!(summary.parsed, 0);
    assert_eq!(again.asked(), Vec::<&str>::new());
}

#[test]
fn a_grammar_that_cannot_be_had_is_an_error_of_the_use_case() {
    let (_r, repo, c1, c2) = one_language();
    let dir = tempfile::tempdir().unwrap();
    let mut store = open_store(&dir);
    let said = "the python grammar could not be had: refused for the test";

    let tree = index_tree(&repo, &mut store, &Refusing, &c1, &Options::default()).unwrap_err();
    assert!(matches!(tree, Error::NoGrammar(_)), "{tree:?}");
    assert_eq!(tree.to_string(), said);

    let history = index_history(
        &repo,
        &mut store,
        &Refusing,
        std::slice::from_ref(&c2),
        &Options::default(),
    )
    .unwrap_err();
    assert!(matches!(history, Error::NoGrammar(_)), "{history:?}");
    assert_eq!(history.to_string(), said);

    let diff =
        semantic_diff(&repo, &mut store, &Refusing, &c1, &c2, &Options::default()).unwrap_err();
    assert_eq!(diff.to_string(), said);
}
