//! Records and steps for the tests.
use std::path::Path;

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_lang::{FileParts, TextId, analyze, one_part, parts};
use sorcerer_leyline_record::{
    Author, Cause, Cut, HeldText, KeptStep, Note, NotedStep, Parent, Parents, Person, Place,
    Record, SqliteRecord, Step,
};

pub fn open(dir: &Path) -> SqliteRecord {
    SqliteRecord::open(&dir.join("record.db")).unwrap()
}

pub fn person(name: &str) -> Author {
    Author::Person(Person {
        name: name.to_string(),
        email: format!("{name}@example.com"),
    })
}

/// A Python file in parts.
pub fn cut(source: &[u8]) -> FileParts {
    parts(&analyze(testing::ready("python"), source), source).unwrap()
}

/// A save by Ann.
pub fn note(at_unix_ms: i64) -> Note {
    Note {
        author: person("Ann").id(),
        at_unix_ms,
        cause: Cause::Saved,
        cut: Cut {
            language: "python".to_string(),
            kind: "function".to_string(),
            rules: [7; 32],
        },
        scores: Vec::new(),
    }
}

pub fn place(path: &str, name: &str) -> Place {
    Place {
        path: path.to_string(),
        name: name.to_string(),
    }
}

/// A step at `shop.py:ring`, whose text is `text`.
pub fn step(text: &str, parents: Parents) -> Step {
    Step {
        text: Some(TextId::of(text.as_bytes())),
        parents,
        place: place("shop.py", "ring"),
    }
}

pub fn parents(of: &[Parent]) -> Parents {
    Parents::of(of.to_vec()).unwrap()
}

/// Puts a step that Ann saved, with its text.
pub fn put(record: &mut SqliteRecord, text: &str, step: &Step) -> KeptStep {
    put_noted(record, text, step, note(1_000))
}

/// Puts a step with its text and a note by Ann or Bob, and gives back what the record has.
pub fn put_noted(record: &mut SqliteRecord, text: &str, step: &Step, note: Note) -> KeptStep {
    record.put_authors(&[person("Ann"), person("Bob")]).unwrap();
    record
        .put_texts(&HeldText::of_file(&one_part(text.as_bytes())))
        .unwrap();
    let noted = NotedStep {
        step: step.clone(),
        note,
    };
    record.put_steps(&[noted]).unwrap();
    record.step(&step.id()).unwrap().unwrap()
}
