//! A change of some files as it is handed in, and what came of recording it.

use std::collections::BTreeSet;

use crate::domain::author::{Author, Person};
use crate::domain::ids::{ChangeId, Fields, StepId, ViewId};
use crate::domain::step::Cause;
use crate::error::RecordError;

/// What whoever made a change says that a file held when they began it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Before {
    /// These bytes.
    Held(Vec<u8>),
    /// There was no file.
    NoFile,
    /// It could not be read, or nobody looked. What is new is then noted as nobody's.
    NotKnown,
}

/// One file of a change.
///
/// Where the record has another text for the file than `before`, or none, that is first
/// noted as nobody's: so the author is said to have written only what is new in `after`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HandedIn {
    /// From the repository's root, with `/` between, as in [`Place`](super::step::Place).
    pub path: String,
    pub before: Before,
    /// `None` where there is no file any more. A file that could not be read is not to be
    /// handed in.
    pub after: Option<Vec<u8>>,
}

/// What one author did at one time. Files that changed together are one change: a function
/// moved from one of them to another is then followed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    pub id: ChangeId,
    pub files: Vec<HandedIn>,
    pub author: Author,
    /// When it was made, and not when it is handed in.
    pub at_unix_ms: i64,
    pub cause: Cause,
}

/// What recording a change made. All of it is empty when nothing was new, or the record had
/// the change already.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Recorded {
    /// The steps noted as the change's author's, each file's after one another.
    pub steps: Vec<StepId>,
    /// The steps noted as nobody's: what the change does not surely say its author wrote,
    /// and what other rules of a language made of a text that did not change.
    pub nobodys: Vec<StepId>,
    /// How often it was worked out again, since another writer came between.
    pub retried: u32,
}

/// A change that the record has: its id, and what the change with this id said.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct KeptChange {
    pub id: ChangeId,
    /// BLAKE3 of all that was handed in. A caller that gives one id to two changes is told
    /// so by it, and does not lose the second without a word.
    pub said: [u8; 32],
}

impl Change {
    pub(crate) fn kept(&self, view: &ViewId) -> KeptChange {
        let of = Fields::of("change")
            .fixed(&view.0)
            .fixed(&self.author.id().0);
        let bytes = |of: Fields, bytes: &[u8]| of.number(bytes.len()).fixed(bytes);
        let (cause, named) = self.cause.words();
        let of = of.fixed(&self.at_unix_ms.to_le_bytes()).string(cause);
        let of = bytes(of, named);
        let of = self.files.iter().fold(of, |of, file| {
            let of = of.string(&file.path);
            let of = match &file.before {
                Before::Held(held) => bytes(of.fixed(&[0]), held),
                Before::NoFile => of.fixed(&[1]),
                Before::NotKnown => of.fixed(&[2]),
            };
            match &file.after {
                Some(after) => bytes(of.fixed(&[0]), after),
                None => of.fixed(&[1]),
            }
        });
        KeptChange {
            id: self.id,
            said: of.id(),
        }
    }

    /// Refuses what is odd, since what is recorded is for good: a path that is not one from
    /// the root of a repository, or is there twice; an author with no name, or one who could
    /// not have made a change of this cause; a file that is gone, though nobody knows what
    /// was there.
    pub(crate) fn check(&self) -> Result<(), RecordError> {
        if !has_a_name(&self.author) {
            return Err(RecordError::NoName);
        }
        if !self.cause.fits(&self.author) {
            return Err(RecordError::BadCause(self.cause.clone()));
        }
        let mut seen = BTreeSet::new();
        for file in &self.files {
            if !is_from_the_root(&file.path) || !seen.insert(&file.path) {
                return Err(RecordError::BadPath(file.path.clone()));
            }
            if file.before == Before::NotKnown && file.after.is_none() {
                return Err(RecordError::GoneFromNotKnown(file.path.clone()));
            }
        }
        Ok(())
    }
}

fn has_a_name(author: &Author) -> bool {
    let is_named = |person: &Person| !person.name.trim().is_empty();
    match author {
        Author::Person(person) => is_named(person),
        Author::Agent {
            name, worked_for, ..
        } => !name.trim().is_empty() && is_named(worked_for),
        Author::Unknown => true,
    }
}

/// Whether a path is written as git writes one, on every system.
fn is_from_the_root(path: &str) -> bool {
    let is_a_name = |part: &str| !matches!(part, "" | "." | "..");
    let first = path.split('/').next().unwrap_or_default();
    let is_a_drive = first.len() == 2 && first.ends_with(':');
    path.split('/').all(is_a_name) && !path.contains(['\\', '\0']) && !is_a_drive
}
