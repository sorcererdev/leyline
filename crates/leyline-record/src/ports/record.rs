//! The record as whoever writes and reads versions sees it.

use sorcerer_leyline_lang::domain::parts::TextId;

use crate::domain::author::Author;
use crate::domain::change::KeptChange;
use crate::domain::heads::{FileHeads, Made, Moved, Put};
use crate::domain::ids::{AuthorId, DefinitionId, StepId, ViewId};
use crate::domain::step::{KeptStep, NotedStep, Place, Said};
use crate::domain::text::{HeldText, Stored};
use crate::error::RecordError;

/// Every text and every step, kept for good. Each call that writes writes all it was given
/// or nothing, and what it wrote is on the disk when it returns. Nothing takes a text or a
/// step out.
pub trait Record {
    /// A text already there stays as it is, so putting twice is a no-op. A text comes after
    /// its members, or they are there already; else it is refused. So is one whose bytes do
    /// not give its id, unless it holds an erased text, which leaves nothing to check.
    fn put_texts(&mut self, texts: &[HeldText]) -> Result<(), RecordError>;

    fn text(&self, id: &TextId) -> Result<Stored, RecordError>;

    fn put_authors(&mut self, authors: &[Author]) -> Result<(), RecordError>;

    fn author(&self, id: &AuthorId) -> Result<Option<Author>, RecordError>;

    /// A step's text, author and parents are there already, a parent maybe earlier in
    /// `steps`; else it is refused. A step already there gets the note, unless it has that
    /// very note: so putting twice is a no-op.
    fn put_steps(&mut self, steps: &[NotedStep]) -> Result<(), RecordError>;

    fn step(&self, id: &StepId) -> Result<Option<KeptStep>, RecordError>;

    /// The steps of a definition, each after its parents.
    fn steps_of(&self, definition: &DefinitionId) -> Result<Vec<KeptStep>, RecordError>;

    /// The last `count` steps of a definition, the newest first: each before those it went on
    /// from.
    fn newest_of(
        &self,
        definition: &DefinitionId,
        count: usize,
    ) -> Result<Vec<KeptStep>, RecordError>;

    /// The steps that say of a definition in the file at `path` that it is gone, and that
    /// nothing goes on from: the newest first.
    fn gone_at(&self, path: &str) -> Result<Vec<KeptStep>, RecordError>;

    /// What each of `steps` says in short, one for one.
    fn said(&self, steps: &[StepId]) -> Result<Vec<Said>, RecordError>;

    /// The step that was put last of those at a place, and with `text` when one is given.
    fn newest_at(&self, place: &Place, text: Option<&TextId>) -> Result<Option<Said>, RecordError>;

    /// The step that was put last of those by which a file at another path than `path` got
    /// this very text.
    fn file_elsewhere(&self, text: &TextId, path: &str) -> Result<Option<Said>, RecordError>;

    /// The heads of the file at `path`; `None` for a path never seen in the view.
    fn heads(&self, view: &ViewId, path: &str) -> Result<Option<FileHeads>, RecordError>;

    /// Changes the heads to `to` if they are still `from`, in one step.
    fn move_heads(
        &mut self,
        view: &ViewId,
        path: &str,
        from: Option<&FileHeads>,
        to: Option<&FileHeads>,
    ) -> Result<Moved, RecordError>;

    /// Has the record know these changes, which it does already or not. An id that is there
    /// with other contents is refused.
    fn put_changes(&mut self, changes: &[KeptChange]) -> Result<(), RecordError>;

    /// Puts all that a change made, and the change's id with it, unless that is there. It puts
    /// nothing if the heads of one of its files are no longer those it was worked out from.
    /// Whoever reads meanwhile sees all of the change or none of it.
    fn put_change(&mut self, view: &ViewId, made: &Made) -> Result<Put, RecordError>;
}
