//! What recording a change asks of the grammars port: the languages of the files it really
//! parses, and nothing for a file it keeps whole without parsing; and a grammar that cannot
//! be had is an error of the use case, never a file kept whole.

use std::collections::BTreeSet;
use std::sync::Mutex;

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{Grammars, Language, NoGrammar, Ready};
use sorcerer_leyline_record::{
    Author, Before, Cause, Change, ChangeId, HandedIn, LocalRecord, Person, RecordError, ViewId,
    definitions_in,
};

const VIEW: ViewId = ViewId([1; 16]);

/// Hands every ask on to the tests' grammars, and keeps the name of each language asked.
#[derive(Default)]
struct Counting {
    asked: Mutex<Vec<&'static str>>,
}

impl Counting {
    fn languages(&self) -> BTreeSet<&'static str> {
        self.asked.lock().unwrap().iter().copied().collect()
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

fn open(dir: &tempfile::TempDir) -> LocalRecord {
    LocalRecord::open(&dir.path().join("record.db"), VIEW).unwrap()
}

/// A change by Ann of these files, each from `before` to `after`.
fn change(id: u8, files: &[(&str, Option<&str>, Option<&str>)]) -> Change {
    let text = |text: Option<&str>| text.map(|text| text.as_bytes().to_vec());
    let files = files.iter().map(|&(path, before, after)| HandedIn {
        path: path.to_string(),
        before: text(before).map_or(Before::NoFile, Before::Held),
        after: text(after),
    });
    Change {
        id: ChangeId([id; 16]),
        files: files.collect(),
        author: Author::Person(Person {
            name: "Ann".to_string(),
            email: "ann@example.com".to_string(),
        }),
        at_unix_ms: 1_000 * i64::from(id),
        cause: Cause::Saved,
    }
}

const ONE: &str = "def f():\n    return 1\n";
const TWO: &str = "def f():\n    return 2\n";
const OTHER: &str = "def g():\n    return 3\n";

#[test]
fn a_change_of_one_language_asks_for_that_language_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(&dir);
    let counting = Counting::default();
    let first = change(
        1,
        &[
            ("a.py", None, Some(ONE)),
            ("notes.txt", None, Some("hello\n")),
        ],
    );
    record.record_change(&counting, &first).unwrap();
    assert_eq!(counting.languages(), BTreeSet::from(["python"]));
    // The second change parses the last text of `a.py` too, to match against.
    let counting = Counting::default();
    let second = change(
        2,
        &[("a.py", Some(ONE), Some(TWO)), ("b.py", None, Some(OTHER))],
    );
    let made = record.record_change(&counting, &second).unwrap();
    assert!(!made.steps.is_empty());
    assert_eq!(counting.languages(), BTreeSet::from(["python"]));
    let counting = Counting::default();
    definitions_in(&counting, "a.py", TWO.as_bytes()).unwrap();
    assert_eq!(counting.languages(), BTreeSet::from(["python"]));
}

#[test]
fn a_change_of_no_code_asks_for_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(&dir);
    let counting = Counting::default();
    let notes = change(
        1,
        &[
            ("notes.txt", None, Some("hello\n")),
            ("b.txt", None, Some("b\n")),
        ],
    );
    record.record_change(&counting, &notes).unwrap();
    let again = change(2, &[("notes.txt", Some("hello\n"), Some("bye\n"))]);
    record.record_change(&counting, &again).unwrap();
    definitions_in(&counting, "notes.txt", b"bye\n").unwrap();
    // A file of a language that is too big to parse is kept whole without a grammar.
    let big = format!("x = 1\n{}", "#".repeat(1_048_576));
    let big = change(3, &[("big.py", None, Some(&big))]);
    record.record_change(&counting, &big).unwrap();
    assert_eq!(counting.languages(), BTreeSet::new());
}

#[test]
fn a_grammar_that_cannot_be_had_is_an_error_of_the_use_case() {
    let dir = tempfile::tempdir().unwrap();
    let mut record = open(&dir);
    let said = "the python grammar could not be had: refused for the test";
    let first = change(
        1,
        &[
            ("a.py", None, Some(ONE)),
            ("notes.txt", None, Some("hello\n")),
        ],
    );
    let refused = record.record_change(&Refusing, &first);
    assert!(
        matches!(refused, Err(RecordError::NoGrammar(_))),
        "{refused:?}"
    );
    let refused = refused.unwrap_err();
    assert_eq!(refused.to_string(), said);
    // The present answer of a public contract, pinned: whether it is right is open.
    assert!(refused.helps_to_try_again());
    // Whole or not at all: nothing of the change is there, and it can be handed in again.
    assert_eq!(record.definition_at("notes.txt", "").unwrap(), None);
    assert_eq!(record.definition_at("a.py", "").unwrap(), None);
    record.record_change(testing::grammars(), &first).unwrap();
    assert!(record.definition_at("a.py", "f").unwrap().is_some());
    // The new text of `a.py` is parsed, and the last one to match against: the first ask,
    // the new text's, is refused, and the change is an error.
    let second = change(2, &[("a.py", Some(ONE), Some(TWO))]);
    let refused = record.record_change(&Refusing, &second);
    assert_eq!(refused.unwrap_err().to_string(), said);
    let refused = definitions_in(&Refusing, "a.py", TWO.as_bytes());
    assert!(
        matches!(refused, Err(RecordError::NoGrammar(_))),
        "{refused:?}"
    );
    assert_eq!(refused.unwrap_err().to_string(), said);
}
