//! The marks of a repository: `leyline/record` in the Git folder that its worktrees share.
//!
//! Each line names a record, and the folder that was marked with it: its identity, or `-`, and
//! the mark of its path. A copy of the folder has its lines too, and they do not count there.
//! A line is never changed or taken out: a record that was deleted, or is in another folder of
//! records or on another machine, is found again where it is.

use std::path::Path;

use super::files::{append_line, read_if_there};
use super::place::Place;
use crate::domain::ids::RecordId;
use crate::error::RecordError;

pub(super) struct Marks(Vec<Mark>);

#[derive(PartialEq)]
struct Mark {
    record: RecordId,
    identity: Option<String>,
    path: String,
}

impl Marks {
    /// Those in the Git folder `git_dir`.
    pub fn in_folder(git_dir: &Path) -> Result<Marks, RecordError> {
        let bytes = read_if_there(&git_dir.join(FILE))?.unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        Ok(Marks(text.lines().filter_map(Mark::of_line).collect()))
    }

    /// The records that the folder at `place` itself was marked with, the newest first.
    pub fn of(&self, place: &Place) -> Vec<RecordId> {
        let own = self.newest_first().filter(|mark| mark.is_of(place));
        own.map(|mark| mark.record).collect()
    }

    /// All records that are named, also those that only a copy brought.
    pub fn records(&self) -> Vec<RecordId> {
        self.0.iter().map(|mark| mark.record).collect()
    }

    /// Marks the folder `git_dir`, which is at `place`, unless its newest mark of the record
    /// says the same. One that was moved is marked again, so that no copy that is put where
    /// it was counts as the one that is marked.
    pub fn add(&self, git_dir: &Path, record: &RecordId, place: &Place) -> std::io::Result<()> {
        let mark = Mark {
            record: *record,
            identity: place.identity.clone(),
            path: place.path.mark(),
        };
        if self.newest_first().any(|there| *there == mark) {
            return Ok(());
        }
        append_line(&git_dir.join(FILE), &mark.line())
    }

    /// Of each folder in each record only its last mark: the ones before say where it was.
    fn newest_first(&self) -> impl Iterator<Item = &Mark> {
        let is_last = |(at, mark): &(usize, &Mark)| {
            let mut later = self.0[at + 1..].iter();
            !later.any(|l| l.record == mark.record && l.identity == mark.identity)
        };
        let last = self.0.iter().enumerate().filter(is_last);
        last.map(|(_, mark)| mark).rev()
    }
}

const FILE: &str = "leyline/record";

impl Mark {
    fn is_of(&self, place: &Place) -> bool {
        let is_moved = self.identity.is_some() && self.identity == place.identity;
        is_moved || self.path == place.path.mark()
    }

    fn line(&self) -> String {
        let identity = self.identity.as_deref().unwrap_or("-");
        format!("{} {identity} {}", self.record.to_hex(), self.path)
    }

    /// `None` for a line that a crash cut off: the record was not begun then.
    fn of_line(line: &str) -> Option<Mark> {
        let [record, identity, path] = line.split(' ').collect::<Vec<_>>()[..] else {
            return None;
        };
        (path.len() == 32).then_some(Mark {
            record: RecordId::from_hex(record)?,
            identity: (identity != "-").then(|| identity.to_string()),
            path: path.to_string(),
        })
    }
}
