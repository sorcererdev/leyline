//! What the use cases ask of the grammars port: the language of the files they really
//! parse, and nothing when a kept table answers without a parse; and a grammar that
//! cannot be had is an error of the use case, never a half without definitions.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use sorcerer_leyline_deps::testing::{At, FakeIndex};
use sorcerer_leyline_deps::{
    Ask, DepsConfig, Found, Kept, Unavailable, deps_at, edited_tree, find_in, places_at,
};
use sorcerer_leyline_history::{CommitId, Error, Options, Repo};
use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Grammars, Language, NoGrammar, Ready};
use sorcerer_leyline_store::SqliteDepsStore;
use sorcerer_leyline_testkit::{TestRepo, fake_indexer, helper_program};

use common::python;

const A: &str = "def target():\n    return 1\n";
const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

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

/// A repository of one language and a file of no language, its commit, the fake indexer
/// that indexes it and the helper program, in `tools`.
struct Setup {
    _r: TestRepo,
    repo: Repo,
    commit: CommitId,
    _tools: tempfile::TempDir,
    program: std::path::PathBuf,
    node: std::path::PathBuf,
}

fn setup() -> Setup {
    let r = TestRepo::new();
    r.write("a.py", A)
        .write("b.py", B)
        .write("notes.txt", "hello\n")
        .write(".fake-index.pyi", "k\n");
    let hex = r.commit("ab");
    let repo = Repo::discover(r.path()).unwrap();
    let commit = repo.resolve(&hex).unwrap();
    let tools = tempfile::tempdir().unwrap();
    let index = FakeIndex::new(python(), &[("a.py", A), ("b.py", B)])
        .refer(At("b.py", "target", 2), "a.py:target")
        .scip();
    let program = fake_indexer(tools.path(), &[("k", index)]);
    let node = helper_program(tools.path());
    Setup {
        _r: r,
        repo,
        commit,
        _tools: tools,
        program,
        node,
    }
}

fn env_for(program: &Path, node: &Path) -> impl Fn(&str) -> Option<OsString> + use<> {
    let (program, node) = (program.as_os_str().to_owned(), node.as_os_str().to_owned());
    move |name: &str| match name {
        "LEYLINE_SCIP_PYTHON" => Some(program.clone()),
        "LEYLINE_NODE" => Some(node.clone()),
        _ => None,
    }
}

fn deps_file(dir: &Path) -> SqliteDepsStore {
    SqliteDepsStore::open(&SqliteDepsStore::path_beside(&dir.join("store.db"))).unwrap()
}

/// Runs `call` with an `Ask` that runs the fake indexer of `s`.
fn with_ask<T>(s: &Setup, call: impl FnOnce(&Ask) -> T) -> T {
    let env = env_for(&s.program, &s.node);
    let find =
        |config: &DepsConfig| -> Result<Found, Unavailable> { find_in(config, None, &env, None) };
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(60),
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    call(&ask)
}

#[test]
fn the_half_of_one_language_asks_for_that_language_only() {
    let s = setup();
    let dir = tempfile::tempdir().unwrap();
    let counting = Counting::default();
    let half = with_ask(&s, |ask| {
        deps_at(
            &s.repo,
            &mut deps_file(dir.path()),
            dir.path(),
            &counting,
            &s.commit,
            python(),
            &Options::default(),
            ask,
        )
    })
    .unwrap()
    .unwrap();
    assert!(!half.files.is_empty());
    assert_eq!(counting.languages(), BTreeSet::from(["python"]));
}

#[test]
fn an_edited_tree_of_one_language_asks_for_that_language_only() {
    let s = setup();
    let dir = tempfile::tempdir().unwrap();
    let counting = Counting::default();
    let edits: BTreeMap<String, Vec<u8>> = [(
        "a.py".to_string(),
        b"def target():\n    return 2\n".to_vec(),
    )]
    .into();
    with_ask(&s, |ask| {
        edited_tree(
            &s.repo,
            dir.path(),
            &counting,
            &s.commit,
            python(),
            &Options::default(),
            ask,
            &edits,
            &[],
        )
    })
    .unwrap()
    .unwrap();
    assert_eq!(counting.languages(), BTreeSet::from(["python"]));
}

/// The table derived asks for the language; the table kept, read back, asks nothing.
#[test]
fn a_kept_table_asks_for_no_grammar() {
    let s = setup();
    let dir = tempfile::tempdir().unwrap();
    let places = |grammars: &Counting| {
        with_ask(&s, |ask| {
            places_at(
                &s.repo,
                &mut deps_file(dir.path()),
                dir.path(),
                grammars,
                &s.commit,
                python(),
                &Options::default(),
                ask,
                false,
            )
        })
        .unwrap()
        .unwrap()
    };
    let first = Counting::default();
    assert_eq!(places(&first).kept, Kept::Derived);
    assert_eq!(first.languages(), BTreeSet::from(["python"]));
    let again = Counting::default();
    assert_eq!(places(&again).kept, Kept::Read);
    assert_eq!(again.asked(), Vec::<&str>::new());
}

#[test]
fn a_grammar_that_cannot_be_had_is_an_error_of_the_use_case() {
    let s = setup();
    let dir = tempfile::tempdir().unwrap();
    let expected = "the python grammar could not be had: refused for the test";
    let half = with_ask(&s, |ask| {
        deps_at(
            &s.repo,
            &mut deps_file(dir.path()),
            dir.path(),
            &Refusing,
            &s.commit,
            python(),
            &Options::default(),
            ask,
        )
    });
    match half {
        Err(e @ Error::NoGrammar(_)) => assert_eq!(e.to_string(), expected),
        other => panic!("{other:?}"),
    }
    let table = with_ask(&s, |ask| {
        places_at(
            &s.repo,
            &mut deps_file(dir.path()),
            dir.path(),
            &Refusing,
            &s.commit,
            python(),
            &Options::default(),
            ask,
            true,
        )
    });
    match table {
        Err(e @ Error::NoGrammar(_)) => assert_eq!(e.to_string(), expected),
        other => panic!("{other:?}"),
    }
}
