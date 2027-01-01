//! A working folder whose every save is recorded, and what a test asks of its record.
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use sorcerer_leyline_lang::adapters::testing;
use sorcerer_leyline_record::{
    Author, Before, Cause, Change, ChangeId, HandedIn, KeptStep, LocalRecord, Note, RecordError,
    Recorded, Step, StepId, Stored, ViewId,
};

use super::person;

pub const VIEW: ViewId = ViewId([1; 16]);

/// An id that no other change of the tests has: those of another process have its number.
pub fn new_id() -> ChangeId {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let of_the_process = u64::from(std::process::id());
    ChangeId((u128::from(of_the_process) << 64 | u128::from(count)).to_be_bytes())
}

pub struct Folder {
    pub record: LocalRecord,
    /// What the files hold: what a next change of theirs begins from.
    pub files: BTreeMap<String, Vec<u8>>,
    pub at_unix_ms: i64,
    /// The change that was handed in last.
    pub last: Option<Change>,
}

/// What a file held, for one who knows that there was none when it is `None`.
pub fn held(before: Option<Vec<u8>>) -> Before {
    before.map_or(Before::NoFile, Before::Held)
}

impl Folder {
    pub fn open(dir: &Path) -> Folder {
        Folder::of_view(dir, VIEW)
    }

    pub fn of_view(dir: &Path, view: ViewId) -> Folder {
        Folder {
            record: LocalRecord::open(&dir.join("record.db"), view).unwrap(),
            files: BTreeMap::new(),
            at_unix_ms: 1_000,
            last: None,
        }
    }

    /// Puts a file in the folder, and says nothing of it to the record.
    pub fn there_is(&mut self, path: &str, text: &str) {
        self.files.insert(path.to_string(), text.into());
    }

    pub fn change(&mut self, files: &[(&str, Option<&str>)], by: &Author, why: Cause) -> Recorded {
        let files = files.iter().map(|(path, after)| {
            let after = after.map(|text| text.as_bytes().to_vec());
            let before = match &after {
                Some(after) => self.files.insert(path.to_string(), after.clone()),
                None => self.files.remove(*path),
            };
            HandedIn {
                path: path.to_string(),
                before: held(before),
                after,
            }
        });
        let change = Change {
            id: new_id(),
            files: files.collect(),
            author: by.clone(),
            at_unix_ms: self.at_unix_ms,
            cause: why,
        };
        self.at_unix_ms += 1_000;
        self.last = Some(change.clone());
        self.record
            .record_change(testing::grammars(), &change)
            .unwrap()
    }

    /// One file's change just as it is handed in, whatever the folder holds.
    pub fn hand_in(
        &mut self,
        (path, before, after): (&str, Before, Option<&str>),
        by: &Author,
        cause: Cause,
    ) -> Result<Recorded, RecordError> {
        let change = Change {
            id: new_id(),
            files: vec![HandedIn {
                path: path.to_string(),
                before,
                after: after.map(|text| text.as_bytes().to_vec()),
            }],
            author: by.clone(),
            at_unix_ms: self.at_unix_ms,
            cause,
        };
        self.at_unix_ms += 1_000;
        self.record.record_change(testing::grammars(), &change)
    }

    /// Ann saves these files at once.
    pub fn save_all(&mut self, files: &[(&str, Option<&str>)]) -> Recorded {
        self.change(files, &person("Ann"), Cause::Saved)
    }

    pub fn save(&mut self, path: &str, text: &str) -> Recorded {
        self.save_all(&[(path, Some(text))])
    }

    pub fn at(&self, path: &str, name: &str) -> KeptStep {
        self.record
            .definition_at(path, name)
            .unwrap()
            .unwrap_or_else(|| panic!("nothing at {path}:{name}"))
    }

    pub fn has(&self, path: &str, name: &str) -> bool {
        self.record.definition_at(path, name).unwrap().is_some()
    }

    /// `path:name` of each step, sorted.
    pub fn places(&self, steps: &[StepId], among: &[(&str, &str)]) -> Vec<String> {
        let mut places: Vec<String> = among
            .iter()
            .filter(|(path, name)| steps.contains(&self.at(path, name).id))
            .map(|(path, name)| format!("{path}:{name}"))
            .collect();
        places.sort();
        places
    }

    /// The names of the authors of a step, the earliest first, with the causes.
    pub fn who(&self, step: &KeptStep) -> Vec<(String, Cause)> {
        let who = |note: &Note| {
            let author = self.record.author(&note.author).unwrap().unwrap();
            let name = match author {
                Author::Person(person) => person.name,
                Author::Agent { name, .. } => name,
                Author::Unknown => "nobody".to_string(),
            };
            (name, note.cause.clone())
        };
        step.notes.iter().map(who).collect()
    }

    /// The text of a definition as the record gives it.
    pub fn text(&self, step: &Step) -> String {
        let text = step.text.expect("it is not gone");
        match self.record.text(&text).unwrap() {
            Stored::Bytes(bytes) => String::from_utf8(bytes).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    /// The texts of a definition through its history, the newest first; `gone` where it was.
    pub fn told(&self, path: &str, name: &str) -> Vec<String> {
        let definition = self.at(path, name).definition;
        let steps = self.record.history(&definition, usize::MAX).unwrap();
        let text = |kept: &KeptStep| match kept.step.text {
            Some(_) => self.text(&kept.step),
            None => "gone".to_string(),
        };
        steps.iter().map(text).collect()
    }
}
