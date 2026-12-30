//! The record: every version of every definition, kept for good with its text.
//!
//! Unlike the store it cannot be computed again, so nothing here deletes it. What each id
//! is made of, and why, is in `docs/design/2026-12-30-the-record-of-versions.md`.

pub mod adapters;
pub mod domain;
pub mod error;
pub mod ports;

pub use adapters::exported::{Damage, Exported, export, import};
pub use adapters::sqlite::SqliteRecord;
pub use domain::author::{Author, Person};
pub use domain::format::FORMAT;
pub use domain::heads::{FileHeads, Moved};
pub use domain::ids::{AuthorId, DefinitionId, StepId, ViewId};
pub use domain::step::{
    Cause, Certainty, Cut, KeptStep, Link, Note, NotedStep, Parent, Parents, Place, Score, Step,
};
pub use domain::text::{Body, Erasure, HeldText, Stored};
pub use error::RecordError;
pub use ports::listing::Listing;
pub use ports::record::Record;
