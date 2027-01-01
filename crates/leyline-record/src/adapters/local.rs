//! The record as a program that edits code calls it, in its own process.

use std::path::Path;

use sorcerer_leyline_lang::domain::parts::TextId;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use super::sqlite::SqliteRecord;
use crate::domain::author::Author;
use crate::domain::change::{Change, Recorded};
use crate::domain::ids::{AuthorId, DefinitionId, StepId, ViewId};
use crate::domain::step::{KeptStep, Place};
use crate::domain::text::Stored;
use crate::error::RecordError;
use crate::ports::record::Record;
use crate::usecases::record_change::record_change;

/// The record of one project, seen from one working folder. Several processes may have the
/// same record open, each through one of these.
pub struct LocalRecord {
    record: SqliteRecord,
    view: ViewId,
}

impl LocalRecord {
    /// Opens the record at `file`, or lays out a new one there, with its directory. `view`
    /// names the working folder: the same each time, and in each process that works in it.
    pub fn open(file: &Path, view: ViewId) -> Result<LocalRecord, RecordError> {
        let record = SqliteRecord::open(file)?;
        Ok(LocalRecord { record, view })
    }

    /// Records a change, whole, on the disk when this returns, or not at all. One
    /// thread hands in the changes of a folder, in the order they were made; one that comes
    /// late is taken as it says. Both halves of a rename are one change.
    ///
    /// After any error the same change can be handed in again, just as it was and with the
    /// same id: if it was recorded all the same, that makes nothing. It helps after [`RecordError::InUse`], and
    /// after one of the disk, the database or a grammar once its reason is gone. After any
    /// other the change is refused for good.
    ///
    /// The grammar of a language is asked of `grammars` only when a text of it is parsed. One
    /// that cannot be had is [`RecordError::NoGrammar`].
    pub fn record_change<G: Grammars + ?Sized>(
        &mut self,
        grammars: &G,
        change: &Change,
    ) -> Result<Recorded, RecordError> {
        record_change(&mut self.record, grammars, &self.view, change)
    }

    /// The last step of the definition that has this name in the file at this path; an empty
    /// name is the file itself. While the file does not parse, its definitions are those it
    /// had when it last did.
    pub fn definition_at(&self, path: &str, name: &str) -> Result<Option<KeptStep>, RecordError> {
        let Some(heads) = self.record.heads(&self.view, path)? else {
            return Ok(None);
        };
        let step = match name {
            _ if heads.has_no_file() => None,
            "" => Some(heads.file),
            _ => self.one_at(path, name, &heads.steps)?,
        };
        match step {
            Some(step) => self.record.step(&step),
            None => Ok(None),
        }
    }

    /// What was deleted from the file at this path, and the file itself if it was, the
    /// newest first: of each definition the step that says so, by which its
    /// [`history`](LocalRecord::history) is found. Not what came back. Another folder of the
    /// project may have deleted it, if this one has it no more either.
    pub fn deleted_at(&self, path: &str) -> Result<Vec<KeptStep>, RecordError> {
        let mut gone = self.record.gone_at(path)?;
        let living = match self.record.heads(&self.view, path)? {
            Some(heads) if !heads.has_no_file() => self.record.said(&heads.steps)?,
            _ => Vec::new(),
        };
        for said in living {
            // Nearly all that lives has a name that nothing gone has.
            if gone.iter().any(|kept| kept.step.place == said.place) {
                let lives = self.record.step(&said.step)?.map(|kept| kept.definition);
                gone.retain(|kept| Some(kept.definition) != lives);
            }
        }
        Ok(gone)
    }

    /// A step by its id, such as one that [`Recorded`] names or a parent of another.
    pub fn step(&self, id: &StepId) -> Result<Option<KeptStep>, RecordError> {
        self.record.step(id)
    }

    /// The one of `steps` that is at this place.
    fn one_at(
        &self,
        path: &str,
        name: &str,
        steps: &[StepId],
    ) -> Result<Option<StepId>, RecordError> {
        let place = Place {
            path: path.to_string(),
            name: name.to_string(),
        };
        // The newest step at the place, unless another folder went on from it.
        if let Some(newest) = self.record.newest_at(&place, None)?
            && steps.contains(&newest.step)
        {
            return Ok(Some(newest.step));
        }
        let said = self.record.said(steps)?;
        let at = said.into_iter().find(|said| said.place == place);
        Ok(at.map(|said| said.step))
    }

    /// The last `count` steps of a definition, or all if there are fewer, the newest first:
    /// each before those it went on from.
    pub fn history(
        &self,
        definition: &DefinitionId,
        count: usize,
    ) -> Result<Vec<KeptStep>, RecordError> {
        self.record.newest_of(definition, count)
    }

    /// A text by its id, whole.
    pub fn text(&self, id: &TextId) -> Result<Stored, RecordError> {
        self.record.text(id)
    }

    /// Who an author is that a note names.
    pub fn author(&self, id: &AuthorId) -> Result<Option<Author>, RecordError> {
        self.record.author(id)
    }
}
