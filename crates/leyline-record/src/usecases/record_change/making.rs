//! What a change makes, gathered until it is put whole.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_lang::domain::parts::{FileParts, TextId};

use super::files::File;
use crate::domain::author::Author;
use crate::domain::change::{Change, KeptChange, Recorded};
use crate::domain::heads::Made;
use crate::domain::ids::{AuthorId, StepId};
use crate::domain::step::{
    Cause, Certainty, Cut, Link, Note, NotedStep, Parent, Parents, Place, Said, Score, Step,
};
use crate::domain::text::HeldText;
use crate::error::RecordError;
use crate::ports::record::Record;

/// Whose the steps of one part of the work are.
#[derive(Clone, Copy)]
pub(super) enum Whose<'c> {
    /// The record finds that these are there, and not who wrote them.
    Nobodys(&'c Cause),
    /// The change's own.
    Given(&'c Author, &'c Cause),
}

impl<'c> Whose<'c> {
    pub fn author_and_cause(self) -> (&'c Author, &'c Cause) {
        match self {
            Whose::Nobodys(cause) => (&Author::Unknown, cause),
            Whose::Given(author, cause) => (author, cause),
        }
    }
}

/// What a definition was copied from: a step with the same code. It is a guess where only
/// the texts of two whole files say so.
#[derive(Clone, Copy)]
pub(super) struct Copied {
    pub from: StepId,
    pub certainty: Certainty,
}

/// A step's text and place, and how its text was cut.
pub(super) struct Version {
    pub place: Place,
    /// `None` when the definition is gone.
    pub text: Option<TextId>,
    pub how: Cut,
}

pub(super) struct Making<'r, R> {
    record: &'r R,
    at_unix_ms: i64,
    made: Made,
    recorded: Recorded,
    /// How many steps there were when the change itself began.
    before: usize,
    /// The step made last at each place.
    newest: BTreeMap<Place, Said>,
    /// Where each step made is in `made`.
    ids: BTreeMap<StepId, usize>,
    /// The texts that are in `made`.
    texts: BTreeSet<TextId>,
}

impl<'r, R: Record> Making<'r, R> {
    pub fn new(record: &'r R, at_unix_ms: i64) -> Making<'r, R> {
        Making {
            record,
            at_unix_ms,
            made: Made::default(),
            recorded: Recorded::default(),
            before: 0,
            newest: BTreeMap::new(),
            ids: BTreeMap::new(),
            texts: BTreeSet::new(),
        }
    }

    /// All steps so far are of what was there before it.
    pub fn the_change_begins(&mut self) {
        self.before = self.made.steps.len();
    }

    /// Moves the heads of the files, each with the steps that were made last at its path.
    pub fn move_heads(&mut self, files: Vec<File>) {
        let (before, change) = self.made.steps.split_at(self.before);
        let mut made = by_path(before);
        made.extend(by_path(change));
        for file in files {
            let made = made.remove(&file.path).unwrap_or_default();
            self.made.heads.extend(file.heads_move(made));
        }
    }

    /// Adds a note of the change's author to a step that is there, since another told of the
    /// change first. Not if nobody is known to have made the change; nor where what was not
    /// cut said that it may be another's.
    pub fn note_too(&mut self, step: StepId, change: &Change) -> Result<(), RecordError> {
        let kept = self.record.step(&step)?.ok_or(RecordError::NoStep(step))?;
        let is_open = |note: &Note| matches!(note.cause, Cause::WhileUncut | Cause::CutAnew);
        if change.author == Author::Unknown || kept.notes.iter().any(is_open) {
            return Ok(());
        }
        let note = Note {
            author: change.author.id(),
            at_unix_ms: change.at_unix_ms,
            cause: change.cause.clone(),
            ..kept.notes[0].clone()
        };
        if !self.made.authors.contains(&change.author) {
            self.made.authors.push(change.author.clone());
        }
        self.recorded.steps.push(step);
        let step = kept.step;
        self.made.steps.push(NotedStep { step, note });
        Ok(())
    }

    pub fn end(mut self, change: KeptChange, retried: u32) -> (Made, Recorded) {
        self.made.change = change;
        self.recorded.retried = retried;
        (self.made, self.recorded)
    }

    /// A step that goes on from `from`, as the matcher says with `guess`, its score.
    pub fn go_on(
        &mut self,
        version: Version,
        from: StepId,
        guess: Option<f64>,
        whose: Whose,
    ) -> StepId {
        let score = guess.and_then(Score::of);
        let certainty = match score {
            Some(_) => Certainty::Guessed,
            None => Certainty::Sure,
        };
        let link = Link::Went;
        let parent = Parent {
            step: from,
            link,
            certainty,
        };
        self.add(version, vec![parent], score, whose)
    }

    /// The step of a definition that nothing before the change goes on to. One that was
    /// deleted at this place goes on from that. Any other is a first step, though it may
    /// have come from `copied`.
    pub fn begin(
        &mut self,
        version: Version,
        copied: Option<Copied>,
        whose: Whose,
    ) -> Result<StepId, RecordError> {
        let is_guess = |copied: &Copied| copied.certainty == Certainty::Guessed;
        // The texts are the same in every byte.
        let score = copied.filter(is_guess).and_then(|_| Score::of(1.0));
        let from = copied.map(|Copied { from, certainty }| Parent {
            certainty,
            ..came_from(from)
        });
        let mut parents: Vec<Parent> = from.into_iter().collect();
        let newest = self.newest_at(&version.place, None)?;
        if let Some(gone) = newest.filter(|said| said.text.is_none()) {
            parents.push(Parent {
                link: Link::Went,
                ..came_from(gone.step)
            });
            return Ok(self.add(version, parents, score, whose));
        }
        // The same first step may be there: of a definition that began here with this very
        // text and has another name or file now. Two definitions under one id could never be
        // told apart again, so this one says that its text came from there.
        loop {
            let step = step(&version, &parents);
            let id = step.id();
            if !self.ids.contains_key(&id) && self.record.step(&id)?.is_none() {
                return Ok(self.add(version, parents, score, whose));
            }
            parents.push(came_from(id));
        }
    }

    fn add(
        &mut self,
        version: Version,
        parents: Vec<Parent>,
        score: Option<Score>,
        whose: Whose,
    ) -> StepId {
        let (author, cause) = whose.author_and_cause();
        let step = step(&version, &parents);
        let id = step.id();
        if !self.made.authors.contains(author) {
            self.made.authors.push(author.clone());
        }
        match whose {
            Whose::Nobodys(_) => self.recorded.nobodys.push(id),
            Whose::Given(..) => self.recorded.steps.push(id),
        }
        let said = Said {
            step: id,
            place: version.place.clone(),
            text: version.text,
        };
        self.newest.insert(version.place, said);
        self.ids.insert(id, self.made.steps.len());
        let note = Note {
            author: author.id(),
            at_unix_ms: self.at_unix_ms,
            cause: cause.clone(),
            cut: version.how,
            scores: score.into_iter().collect(),
        };
        self.made.steps.push(NotedStep { step, note });
        id
    }

    /// The newest step at a place, with `text` when one is given.
    pub fn newest_at(
        &self,
        place: &Place,
        text: Option<&TextId>,
    ) -> Result<Option<Said>, RecordError> {
        let of_that_text = |said: &&Said| text.is_none() || said.text.as_ref() == text;
        match self.newest.get(place).filter(of_that_text) {
            Some(said) => Ok(Some(said.clone())),
            None => self.record.newest_at(place, text),
        }
    }

    pub fn file_elsewhere(&self, text: &TextId, path: &str) -> Result<Option<Said>, RecordError> {
        self.record.file_elsewhere(text, path)
    }

    /// Whether it is known that `author` came to each step of a file from `last` back to `first`, which is not
    /// asked of; without one, back to where the file began. Many nobodies are not one author.
    pub fn is_all_by(
        &self,
        author: &Author,
        last: StepId,
        first: Option<StepId>,
    ) -> Result<bool, RecordError> {
        let author = author.id();
        let mut next = Some(last).filter(|last| Some(*last) != first);
        while let Some(id) = next {
            let (step, authors) = self.with_authors(id)?;
            if step.text.is_none() {
                break;
            }
            if author == Author::Unknown.id() || !authors.contains(&author) {
                return Ok(false);
            }
            next = went_from(&step).filter(|before| Some(*before) != first);
        }
        Ok(true)
    }

    fn with_authors(&self, id: StepId) -> Result<(Step, Vec<AuthorId>), RecordError> {
        if let Some(&at) = self.ids.get(&id) {
            let NotedStep { step, note } = &self.made.steps[at];
            return Ok((step.clone(), vec![note.author]));
        }
        let kept = self.record.step(&id)?.ok_or(RecordError::NoStep(id))?;
        let authors = kept.notes.iter().map(|note| note.author).collect();
        Ok((kept.step, authors))
    }

    /// How the text of a step was cut.
    pub fn how(&self, id: StepId) -> Result<Cut, RecordError> {
        if let Some(&at) = self.ids.get(&id) {
            return Ok(self.made.steps[at].note.cut.clone());
        }
        let kept = self.record.step(&id)?.ok_or(RecordError::NoStep(id))?;
        Ok(kept.notes[0].cut.clone())
    }

    /// Has those of a file's texts put that `steps`, just made, are of.
    pub fn put_texts(&mut self, parts: &FileParts, steps: &[StepId]) {
        let text = |id: &StepId| self.made.steps[*self.ids.get(id)?].step.text;
        let new: BTreeSet<TextId> = steps.iter().filter_map(text).collect();
        for text in HeldText::of_file(parts) {
            if new.contains(&text.id()) && self.texts.insert(text.id()) {
                self.made.texts.push(text);
            }
        }
    }
}

/// The step before, of the same definition.
fn went_from(step: &Step) -> Option<StepId> {
    let parents = step.parents.as_slice();
    let went = parents.iter().find(|parent| parent.link == Link::Went);
    went.map(|parent| parent.step)
}

fn by_path(steps: &[NotedStep]) -> BTreeMap<String, Vec<StepId>> {
    let mut by_path: BTreeMap<String, Vec<StepId>> = BTreeMap::new();
    for NotedStep { step, .. } in steps {
        let there = by_path.entry(step.place.path.clone()).or_default();
        there.push(step.id());
    }
    by_path
}

fn came_from(step: StepId) -> Parent {
    Parent {
        step,
        link: Link::CameFrom,
        certainty: Certainty::Sure,
    }
}

fn step(version: &Version, parents: &[Parent]) -> Step {
    Step {
        text: version.text,
        parents: Parents::of(parents.to_vec()).expect("no step is a parent twice"),
        place: version.place.clone(),
    }
}
