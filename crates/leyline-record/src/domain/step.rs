//! A step: a definition got a text, going on from earlier steps.

use sorcerer_leyline_lang::domain::parts::TextId;
use sorcerer_leyline_store::domain::oid::Oid;

use crate::domain::author::Author;
use crate::domain::ids::{AuthorId, DefinitionId, Fields, StepId};
use crate::error::RecordError;

/// How a step goes on from a parent.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Link {
    /// The same definition, one step later.
    Went,
    /// Another definition, which this one was copied from or split off.
    CameFrom,
}

/// Whether a link is known, or a guess of the matcher.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Certainty {
    Sure,
    Guessed,
}

/// How alike the two sides of a guessed link are, as the matcher scores them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Score(u64);

impl Score {
    /// `None` for what is not a finite number.
    pub fn of(score: f64) -> Option<Score> {
        score.is_finite().then(|| Score(score.to_bits()))
    }

    pub fn value(self) -> f64 {
        f64::from_bits(self.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Parent {
    pub step: StepId,
    pub link: Link,
    pub certainty: Certainty,
}

/// The steps a step names as what it came from: sorted by step, and each once.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Parents(Vec<Parent>);

impl Parents {
    /// Of a first step that came from nowhere.
    pub fn none() -> Parents {
        Parents::default()
    }

    /// `None` when a step is named twice.
    pub fn of(mut parents: Vec<Parent>) -> Option<Parents> {
        parents.sort_by_key(|p| p.step);
        let twice = parents.windows(2).any(|two| two[0].step == two[1].step);
        (!twice).then_some(Parents(parents))
    }

    /// The one step before, of the same definition, surely.
    pub fn after(step: StepId) -> Parents {
        Parents(vec![Parent {
            step,
            link: Link::Went,
            certainty: Certainty::Sure,
        }])
    }

    pub fn as_slice(&self) -> &[Parent] {
        &self.0
    }
}

/// Where the definition is after the step.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Place {
    /// From the repository's root, with `/` between: the bytes git has for it.
    pub path: String,
    /// Within the file: `Shop.open`, `top#2`; empty for the file itself.
    pub name: String,
}

/// How the step came to be noted.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Cause {
    Saved,
    ByAnAgent,
    FromTheDisk,
    /// It was read in this commit.
    InACommit(Oid),
    /// Something was to point at a text that nobody had saved.
    PointedAt,
    /// The text of this earlier step was brought back.
    BroughtBack(StepId),
    /// It was there when the record first saw the file. Who wrote it is not known.
    FirstSeen,
    /// Other rules of the language cut the file anew. The file did not change.
    CutAnew,
    /// It came to be while the file was not cut, since it did not parse or was of no
    /// language, and no one author is known to have made all its changes in that time.
    WhileUncut,
}

impl Cause {
    /// What the cause is called, and the id of what it names.
    pub(crate) fn words(&self) -> (&'static str, &[u8]) {
        match self {
            Cause::Saved => ("saved", &[]),
            Cause::ByAnAgent => ("agent", &[]),
            Cause::FromTheDisk => ("disk", &[]),
            Cause::InACommit(commit) => ("commit", &commit.0),
            Cause::PointedAt => ("pointed at", &[]),
            Cause::BroughtBack(step) => ("brought back", &step.0),
            Cause::FirstSeen => ("first seen", &[]),
            Cause::CutAnew => ("cut anew", &[]),
            Cause::WhileUncut => ("while uncut", &[]),
        }
    }

    /// Whether a change of this author's can be handed in with this cause. The last three
    /// are the record's own findings, and no caller's.
    pub(crate) fn fits(&self, author: &Author) -> bool {
        match self {
            Cause::Saved => matches!(author, Author::Person(_)),
            Cause::ByAnAgent => matches!(author, Author::Agent { .. }),
            Cause::FromTheDisk => matches!(author, Author::Unknown),
            Cause::BroughtBack(_) => !matches!(author, Author::Unknown),
            Cause::InACommit(_) | Cause::PointedAt => true,
            Cause::FirstSeen | Cause::CutAnew | Cause::WhileUncut => false,
        }
    }
}

/// What a step says in short, read without its parents and notes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Said {
    pub step: StepId,
    pub place: Place,
    /// `None` when the definition is gone.
    pub text: Option<TextId>,
}

/// What the rules of a language made of the definition.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cut {
    /// Empty for a file of no language, as `kind` is then.
    pub language: String,
    pub kind: String,
    /// The language's `data_fingerprint` it was cut under; zero for a file kept whole.
    pub rules: [u8; 32],
}

/// Who came to a step, when and how. It is beside the step and not in its id: two people,
/// or two machines, may come to one step at two times and for two causes. The step has a
/// note of each, and none is ever dropped.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Note {
    pub author: AuthorId,
    /// Told to people. It orders nothing: clocks run backwards.
    pub at_unix_ms: i64,
    pub cause: Cause,
    pub cut: Cut,
    /// The score of each guessed parent, in the order of [`Step::parents`].
    pub scores: Vec<Score>,
}

/// What a step says, all of which is in its id.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Step {
    /// The text the definition got; `None` when it is gone.
    pub text: Option<TextId>,
    pub parents: Parents,
    pub place: Place,
}

/// A step and one note of it: what a change makes.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct NotedStep {
    pub step: Step,
    pub note: Note,
}

/// A step as the record holds it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KeptStep {
    pub id: StepId,
    pub definition: DefinitionId,
    pub step: Step,
    /// At least one. The earliest is first; the order is the same in every record.
    pub notes: Vec<Note>,
}

impl Step {
    /// BLAKE3 of the text, the parents (each with its link, and whether it is a guess) and
    /// the place: what all who see the change agree on. Nothing of a [`Note`] is in it.
    ///
    /// Through its parents an id holds everything before the step. So an edit undone and
    /// done again gives new steps each time, with no count and no clock.
    pub fn id(&self) -> StepId {
        let fields = Fields::of("step");
        let fields = match &self.text {
            None => fields.fixed(&[0]),
            Some(text) => fields.fixed(&[1]).fixed(&text.0),
        };
        let parents = self.parents.as_slice();
        let fields = parents
            .iter()
            .fold(fields.number(parents.len()), |fields, parent| {
                fields
                    .fixed(&parent.step.0)
                    .fixed(&[link_byte(parent.link), certainty_byte(parent.certainty)])
            });
        let fields = fields.string(&self.place.path).string(&self.place.name);
        StepId(fields.id())
    }

    /// Whether the note has a score for each guessed parent, and no other.
    pub(crate) fn has_its_scores(&self, note: &Note) -> bool {
        let guessed = |parent: &&Parent| parent.certainty == Certainty::Guessed;
        self.parents.as_slice().iter().filter(guessed).count() == note.scores.len()
    }

    /// The definition the step belongs to, given those of the parents it went on from: a
    /// step with none is a first step, and names its definition; one that joins several
    /// belongs to the smallest, on every machine.
    pub(crate) fn definition(&self, went_on: &[DefinitionId]) -> Result<DefinitionId, RecordError> {
        match went_on.iter().min() {
            Some(definition) => Ok(*definition),
            None if self.text.is_none() => Err(RecordError::GoneFromNothing),
            None => Ok(DefinitionId(self.id().0)),
        }
    }
}

/// The byte that says whether a link is a guess, in an id and in the file.
pub(crate) fn certainty_byte(certainty: Certainty) -> u8 {
    match certainty {
        Certainty::Sure => 0,
        Certainty::Guessed => 1,
    }
}

pub(crate) fn certainty_of(byte: u8) -> Option<Certainty> {
    [Certainty::Sure, Certainty::Guessed]
        .into_iter()
        .find(|certainty| certainty_byte(*certainty) == byte)
}

/// The byte that says a link, in an id and in the file.
pub(crate) fn link_byte(link: Link) -> u8 {
    match link {
        Link::Went => 1,
        Link::CameFrom => 2,
    }
}

pub(crate) fn link_of(byte: u8) -> Option<Link> {
    [Link::Went, Link::CameFrom]
        .into_iter()
        .find(|link| link_byte(*link) == byte)
}
