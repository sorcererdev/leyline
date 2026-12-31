//! The record's errors. None of them asks for the record's file to be deleted: it cannot be
//! made again.

use std::io::ErrorKind;

use sorcerer_leyline_lang::domain::parts::TextId;
use sorcerer_leyline_lang::ports::grammars::NoGrammar;
use sorcerer_leyline_store::error::StoreError;

use crate::domain::ids::{AuthorId, ChangeId, StepId};
use crate::domain::step::Cause;

#[derive(thiserror::Error, Debug)]
pub enum RecordError {
    #[error("record I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The database engine's own error, as text, so that its types stay inside the
    /// modules that use it.
    #[error("record database error: {0}")]
    Sqlite(String),
    #[error("{0} is not a Leyline record, or cannot be read; it was not touched")]
    NotARecord(String),
    #[error(
        "{file} is a record of format {format}, and this Leyline knows formats up to \
         {known}; it was not touched: use a newer Leyline"
    )]
    Newer {
        file: String,
        format: u32,
        known: u32,
    },
    #[error("the record is damaged: {0}; keep the file")]
    Damaged(String),
    /// Which project a folder is of cannot be told. Git's own words are left out: they can hold
    /// a line of its configuration, and that a password.
    #[error("{0} has a Git repository that cannot be read; `git status` there may say why")]
    Git(String),
    /// As when the disk it is on is not there now.
    #[error("the Git repository that {0} is a working folder of is not there")]
    GitAway(String),
    /// A folder that would begin a new record each time it is opened gets none.
    #[error(
        "{folder} would not find its record again: its Git folder cannot be written ({why}), \
         and it has not both a first commit and a remote address to be known by"
    )]
    NoMark { folder: String, why: std::io::Error },
    /// The file beside a record that says of which project it is. While it cannot be read, no
    /// folder without a mark can be told from that project's.
    #[error(
        "{file} cannot be read: {why}. Its record is another file, beside it. Once {file} is taken \
         away, a project with Git is known by its mark again, and one without Git begins anew"
    )]
    BadList { file: String, why: String },
    #[error("the record has no text {}", .0.to_hex())]
    NoText(TextId),
    #[error("the record has no author {}", .0.to_hex())]
    NoAuthor(AuthorId),
    #[error("the record has no step {}", .0.to_hex())]
    NoStep(StepId),
    /// Bytes that were to be put under an id that is not theirs. Nothing was put.
    #[error("the bytes given for the text {} do not give its id", .0.to_hex())]
    OtherBytes(TextId),
    /// Nothing was put. Another process wrote for longer than this one waits: the same call
    /// can be made again.
    #[error("the record is in use by another process")]
    InUse,
    #[error("{0:?} is not one path from the root of a repository, or is given twice")]
    BadPath(String),
    #[error("the change {} is there with other contents: each change has an id of its own", .0.to_hex())]
    OtherChange(ChangeId),
    /// An author is told by a name for good.
    #[error("the author of a change has no name")]
    NoName,
    #[error("a change of this author cannot have the cause {0:?}")]
    BadCause(Cause),
    #[error("{0:?} is said to be gone by one who does not know what it held")]
    GoneFromNotKnown(String),
    #[error("a first step says its definition is gone")]
    GoneFromNothing,
    #[error("a note of the step {} has not one score for each guessed parent", .0.to_hex())]
    Scores(StepId),
    /// A line of a written-out record that cannot be read in. `number` is from 1.
    #[error("line {number}: {why}")]
    Line { number: usize, why: String },
    /// A written-out record whose lines are right one by one and not together.
    #[error("the lines do not make a record: {0}")]
    Lines(String),
    /// The grammar of a file's language, which was to be parsed, could not be had. Nothing
    /// was put.
    #[error(transparent)]
    NoGrammar(#[from] NoGrammar),
}

impl RecordError {
    /// Whether the very same call can be right later: another program was writing, the disk
    /// or the database failed, the repository is on a disk that is away, or a grammar could
    /// not be had. After any other error it is refused for good.
    pub fn helps_to_try_again(&self) -> bool {
        match self {
            RecordError::InUse
            | RecordError::Io(_)
            | RecordError::Sqlite(_)
            | RecordError::GitAway(_)
            // Where a grammar comes from can fail for a while, as a fetch does.
            | RecordError::NoGrammar(_) => true,
            // The disk may be full now, and a right is not given by waiting.
            RecordError::NoMark { why, .. } => !matches!(
                why.kind(),
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
            ),
            RecordError::NotARecord(_)
            | RecordError::Newer { .. }
            | RecordError::Damaged(_)
            | RecordError::Git(_)
            | RecordError::BadList { .. }
            | RecordError::NoText(_)
            | RecordError::NoAuthor(_)
            | RecordError::NoStep(_)
            | RecordError::OtherBytes(_)
            | RecordError::BadPath(_)
            | RecordError::OtherChange(_)
            | RecordError::NoName
            | RecordError::BadCause(_)
            | RecordError::GoneFromNotKnown(_)
            | RecordError::GoneFromNothing
            | RecordError::Scores(_)
            | RecordError::Line { .. }
            | RecordError::Lines(_) => false,
        }
    }
}

impl From<StoreError> for RecordError {
    fn from(e: StoreError) -> RecordError {
        match e {
            StoreError::Io(e) => RecordError::Io(e),
            other => RecordError::Sqlite(other.to_string()),
        }
    }
}
