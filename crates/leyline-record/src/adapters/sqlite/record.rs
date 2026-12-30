//! The ports `Record` and `Listing` over `SqliteRecord`: each write in a transaction.

use sorcerer_leyline_lang::domain::parts::TextId;

use super::open::SqliteRecord;
use super::{heads, steps, texts};
use crate::domain::author::Author;
use crate::domain::heads::{FileHeads, Moved};
use crate::domain::ids::{AuthorId, DefinitionId, StepId, ViewId};
use crate::domain::step::{KeptStep, NotedStep};
use crate::domain::text::{HeldText, Stored};
use crate::error::RecordError;
use crate::ports::listing::Listing;
use crate::ports::record::Record;

impl Record for SqliteRecord {
    fn put_texts(&mut self, given: &[HeldText]) -> Result<(), RecordError> {
        self.write(|tx| texts::put_texts(tx, given))
    }

    fn text(&self, id: &TextId) -> Result<Stored, RecordError> {
        texts::text(&self.conn, id)
    }

    fn put_authors(&mut self, authors: &[Author]) -> Result<(), RecordError> {
        self.write(|tx| texts::put_authors(tx, authors))
    }

    fn author(&self, id: &AuthorId) -> Result<Option<Author>, RecordError> {
        texts::author(&self.conn, id)
    }

    fn put_steps(&mut self, given: &[NotedStep]) -> Result<(), RecordError> {
        self.write(|tx| steps::put_steps(tx, given))
    }

    fn step(&self, id: &StepId) -> Result<Option<KeptStep>, RecordError> {
        steps::step(&self.conn, id)
    }

    fn steps_of(&self, definition: &DefinitionId) -> Result<Vec<KeptStep>, RecordError> {
        steps::steps_of(&self.conn, definition)
    }

    fn heads(&self, view: &ViewId, path: &str) -> Result<Option<FileHeads>, RecordError> {
        heads::heads(&self.conn, view, path)
    }

    fn move_heads(
        &mut self,
        view: &ViewId,
        path: &str,
        from: Option<&FileHeads>,
        to: Option<&FileHeads>,
    ) -> Result<Moved, RecordError> {
        self.write(|tx| heads::move_heads(tx, view, path, from, to))
    }
}

impl Listing for SqliteRecord {
    fn text_ids(&self) -> Result<Vec<TextId>, RecordError> {
        self.ids("SELECT id FROM texts ORDER BY id", TextId)
    }

    fn held_text(&self, id: &TextId) -> Result<Option<HeldText>, RecordError> {
        let body = texts::body(&self.conn, id)?;
        Ok(body.map(|body| HeldText::as_said(*id, body)))
    }

    fn author_ids(&self) -> Result<Vec<AuthorId>, RecordError> {
        self.ids("SELECT id FROM authors ORDER BY id", AuthorId)
    }

    fn step_ids(&self) -> Result<Vec<StepId>, RecordError> {
        self.ids("SELECT id FROM steps ORDER BY id", StepId)
    }

    fn paths_with_heads(&self) -> Result<Vec<(ViewId, String)>, RecordError> {
        heads::paths_with_heads(&self.conn)
    }
}

impl SqliteRecord {
    fn ids<Id>(&self, query: &str, id: fn([u8; 32]) -> Id) -> Result<Vec<Id>, RecordError> {
        let mut query = self.conn.prepare(query)?;
        let ids = query.query_map([], |r| r.get(0).map(id))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }
}
