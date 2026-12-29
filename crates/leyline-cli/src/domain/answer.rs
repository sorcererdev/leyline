//! The answer every question command writes (design 6.3): one JSON shape, with what was
//! not settled when asked and what no answer covers. Its text is the command line's, in
//! `cli/status_line.rs`.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde::ser::{SerializeMap, Serializer};

use crate::domain::file_not_covered::FileNotCovered;
use crate::domain::folder_keys::FolderKeys;

/// What no answer covers, as every answer says it.
pub(crate) const NOT_COVERED: [&str; 2] = [
    "names not written (getattr, a value bound to another name by assignment)",
    "calls that reach an override at run time",
];

/// The note of an answer whose target is in a file the indexer was not shown; also the
/// last part of its status line.
pub(crate) const TARGET_NOT_COVERED: &str =
    "the target's file is not covered by the dependency half";

/// How many places and directories an answer lists unless `--all` is given.
pub(crate) const LIMIT: usize = 50;

/// The answer of a question. `answer` is what the question asks for: a list of
/// addresses, or an object. `I` is what the remainder lists: a place not settled, or for
/// `changes` and `origin` a step that rests on a guess.
#[derive(Serialize)]
pub(crate) struct Answer<T, I = Item> {
    pub(crate) question: &'static str,
    pub(crate) target: String,
    /// The full commit id.
    pub(crate) at: String,
    pub(crate) answer: T,
    pub(crate) complete: bool,
    pub(crate) remainder: Remainder<I>,
    pub(crate) elsewhere: Elsewhere,
    pub(crate) implied: Vec<String>,
    /// The path from the root the answer is cut to, when one was given.
    pub(crate) within: Option<String>,
    pub(crate) files_not_read: u32,
    pub(crate) files_not_covered: Vec<FileNotCovered>,
    pub(crate) not_covered: [&'static str; 2],
    pub(crate) notes: Vec<String>,
    /// A definition of the target is in a file the indexer was not shown: the status
    /// line says so. Set together with the note [`TARGET_NOT_COVERED`].
    #[serde(skip)]
    pub(crate) target_not_covered: bool,
    /// The history is shallow and the answer depends on how far back it goes: the
    /// status line says so.
    #[serde(skip)]
    pub(crate) shallow: bool,
    /// Only in an answer about the working folder: after every other key. An answer
    /// with a file held or not read is not complete.
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub(crate) folder: Option<FolderKeys>,
    /// Only in the answer of a dependency question about the working folder, after
    /// `broken`: the definitions edited since HEAD that the answer, from HEAD's half,
    /// cannot speak for, sorted. An answer with any is not complete.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) edited: Option<Vec<String>>,
    /// Only in the answer of a dependency question about the working folder, after
    /// `edited`: the paths of the files the indexer would be shown that no language
    /// claims and that differ from HEAD's (changed, new or gone), sorted. An answer with
    /// any is not complete.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) inputs_changed: Option<Vec<String>>,
}

impl<T, I> Answer<T, I> {
    /// The same answer with what the question asks for made `f` of it: the shape its JSON
    /// writes, say.
    pub(crate) fn map<U>(self, f: impl FnOnce(T) -> U) -> Answer<U, I> {
        Answer {
            question: self.question,
            target: self.target,
            at: self.at,
            answer: f(self.answer),
            complete: self.complete,
            remainder: self.remainder,
            elsewhere: self.elsewhere,
            implied: self.implied,
            within: self.within,
            files_not_read: self.files_not_read,
            files_not_covered: self.files_not_covered,
            not_covered: self.not_covered,
            notes: self.notes,
            target_not_covered: self.target_not_covered,
            shallow: self.shallow,
            folder: self.folder,
            edited: self.edited,
            inputs_changed: self.inputs_changed,
        }
    }
}

/// The places the engine did not settle, or the steps it guessed.
#[derive(Serialize)]
pub(crate) struct Remainder<I = Item> {
    /// All of them, however many are listed.
    pub(crate) count: u32,
    /// How many files the places listed are in.
    pub(crate) files: u32,
    /// How many places listed each directory holds, by the directory that holds the
    /// file (`.` at the root): largest first, then by name.
    pub(crate) by_directory: Counts,
    pub(crate) items: Vec<I>,
    /// How many places there were to list, before the limit.
    #[serde(skip)]
    pub(crate) listed: usize,
}

/// One place not settled.
#[derive(Serialize)]
pub(crate) struct Item {
    /// The address of the definition the place is in.
    #[serde(rename = "in")]
    pub(crate) in_def: String,
    pub(crate) line: u32,
    /// The name as written.
    pub(crate) text: String,
    pub(crate) why: &'static str,
}

impl Remainder {
    /// `count` places not settled, of which `places` are listed, each with the path of
    /// its file; at most [`LIMIT`] of them and of the directories unless `all`.
    pub(crate) fn new(count: u32, places: Vec<(Item, &str)>, all: bool) -> Remainder {
        let files: BTreeSet<&str> = places.iter().map(|(_, path)| *path).collect();
        let mut by_directory: BTreeMap<&str, u32> = BTreeMap::new();
        for (_, path) in &places {
            let directory = path.rsplit_once('/').map_or(".", |(d, _)| d);
            *by_directory.entry(directory).or_default() += 1;
        }
        let mut by_directory: Vec<(String, u32)> = by_directory
            .into_iter()
            .map(|(d, n)| (d.to_string(), n))
            .collect();
        // Stable: equal counts stay in name order.
        by_directory.sort_by(|(_, a), (_, b)| b.cmp(a));
        let listed = places.len();
        let mut items: Vec<Item> = places.into_iter().map(|(item, _)| item).collect();
        if !all {
            items.truncate(LIMIT);
            by_directory.truncate(LIMIT);
        }
        Remainder {
            count,
            files: files.len() as u32,
            by_directory: Counts(by_directory),
            items,
            listed,
        }
    }
}

impl<I> Remainder<I> {
    /// Every one of `items`, in no file: the remainder of a history question.
    pub(crate) fn whole(items: Vec<I>) -> Remainder<I> {
        Remainder {
            count: items.len() as u32,
            files: 0,
            by_directory: Counts(Vec::new()),
            listed: items.len(),
            items,
        }
    }
}

/// What the places that were settled to something else resolved to.
#[derive(Serialize)]
pub(crate) struct Elsewhere {
    pub(crate) count: u32,
    /// By address, `local` and `outside`.
    pub(crate) by: Counts,
}

impl Elsewhere {
    pub(crate) fn none() -> Elsewhere {
        Elsewhere {
            count: 0,
            by: Counts(Vec::new()),
        }
    }
}

/// Counts by name, written as a JSON object in this order.
pub(crate) struct Counts(pub(crate) Vec<(String, u32)>);

impl Serialize for Counts {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, n) in &self.0 {
            map.serialize_entry(key, n)?;
        }
        map.end()
    }
}
