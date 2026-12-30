//! The record's errors. None of them asks for the file to be deleted: it cannot be made
//! again.

use sorcerer_leyline_lang::domain::parts::TextId;
use sorcerer_leyline_store::error::StoreError;

use crate::domain::ids::{AuthorId, StepId};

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
    #[error("the record has no text {}", .0.to_hex())]
    NoText(TextId),
    #[error("the record has no author {}", .0.to_hex())]
    NoAuthor(AuthorId),
    #[error("the record has no step {}", .0.to_hex())]
    NoStep(StepId),
    /// Bytes that were to be put under an id that is not theirs. Nothing was put.
    #[error("the bytes given for the text {} do not give its id", .0.to_hex())]
    OtherBytes(TextId),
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
}

impl From<StoreError> for RecordError {
    fn from(e: StoreError) -> RecordError {
        match e {
            StoreError::Io(e) => RecordError::Io(e),
            other => RecordError::Sqlite(other.to_string()),
        }
    }
}
