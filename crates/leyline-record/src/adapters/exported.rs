//! A record written out as plain lines, one JSON object each, and read in again: for a
//! copy that needs no program of ours to read, and for moving everything to another form.
//!
//! The first line says what the file is. Then come the texts, the authors, the steps and the
//! changes, each kind sorted by id, and the heads by view and path. The last line says that it is the
//! last, and whether all could be read. So two records that hold the same give the same
//! bytes. An id is 64 hex characters; bytes that are UTF-8 are a string, and others
//! `{"hex": "..."}`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, Write};

use serde::{Deserialize, Serialize};
use sorcerer_leyline_lang::domain::parts::TextId;
use sorcerer_leyline_store::Oid;

use crate::domain::author::{Author, Person};
use crate::domain::change::KeptChange;
use crate::domain::heads::{FileHeads, Moved};
use crate::domain::ids::{AuthorId, ChangeId, StepId, ViewId};
use crate::domain::order::{NoOrder, after_what_they_name};
use crate::domain::step::{
    Cause, Certainty, Cut, KeptStep, Link, Note, NotedStep, Parent, Parents, Place, Score, Step,
};
use crate::domain::text::{Body, Erasure, HeldText};
use crate::error::RecordError;
use crate::ports::listing::Listing;
use crate::ports::record::Record;

/// The version of these lines, which is not the format of the record's file.
const LINES: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
enum Line {
    LeylineRecord {
        lines: u32,
    },
    Text {
        id: String,
        pieces: Vec<Bytes>,
        members: Vec<String>,
    },
    ErasedText {
        id: String,
        by: String,
        at_unix_ms: i64,
    },
    Person {
        id: String,
        name: String,
        email: String,
    },
    Agent {
        id: String,
        name: String,
        session: String,
        worked_for_name: String,
        worked_for_email: String,
    },
    UnknownAuthor {
        id: String,
    },
    Step(StepLine),
    Change {
        id: String,
        said: String,
    },
    Heads {
        view: String,
        path: String,
        file: String,
        steps: Vec<String>,
        parsed: bool,
        rules: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        before: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        made: Vec<String>,
    },
    /// What could not be read, or was read and does not give its id.
    Damaged {
        what: String,
        why: String,
    },
    End {
        whole: bool,
    },
}

#[derive(Serialize, Deserialize)]
struct StepLine {
    id: String,
    /// `null` when the definition is gone.
    text: Option<String>,
    parents: Vec<ParentLine>,
    path: String,
    name: String,
    notes: Vec<NoteLine>,
}

#[derive(Serialize, Deserialize)]
struct NoteLine {
    author: String,
    at_unix_ms: i64,
    cause: CauseLine,
    language: String,
    kind: String,
    rules: String,
    /// Of each guessed parent, in the shortest decimal form that gives it back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    scores: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct ParentLine {
    step: String,
    link: LinkLine,
    guessed: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum LinkLine {
    Went,
    CameFrom,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum CauseLine {
    Saved,
    ByAnAgent,
    FromTheDisk,
    InACommit(String),
    PointedAt,
    BroughtBack(String),
    FirstSeen,
    CutAnew,
    WhileUncut,
}

#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Bytes {
    Utf8(String),
    Other { hex: String },
}

/// What came of writing a record out.
#[derive(Clone, PartialEq, Eq, Debug)]
#[must_use = "it says whether the lines are the whole record"]
pub struct Exported {
    pub damaged: Vec<Damage>,
}

/// One thing that the record holds and cannot give.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Damage {
    /// `text`, `author` or `step` and its id, or `heads` with the view and the path.
    pub what: String,
    pub why: String,
}

impl Exported {
    pub fn is_whole(&self) -> bool {
        self.damaged.is_empty()
    }
}

/// Writes out all of `record`. What is damaged is named, in the lines and in the answer, and
/// all the rest is written: so this also saves what is left of a damaged record.
pub fn export<R: Listing>(record: &R, out: &mut impl Write) -> Result<Exported, RecordError> {
    let mut lines = Lines {
        out,
        damaged: Vec::new(),
    };
    lines.write(&Line::LeylineRecord { lines: LINES })?;
    for id in record.text_ids()? {
        // The row is written as it was found, also when its bytes do not give its id.
        let line = record
            .held_text(&id)
            .map(|text| text.map(|t| text_line(&t)));
        lines.write_or_name("text", &id.to_hex(), line)?;
        let checked = record.text(&id).map(|_| None);
        lines.write_or_name("text", &id.to_hex(), checked)?;
    }
    for id in record.author_ids()? {
        let line = record.author(&id).map(|a| a.map(|a| author_line(&a)));
        lines.write_or_name("author", &id.to_hex(), line)?;
    }
    for id in record.step_ids()? {
        let line = record.step(&id).map(|kept| kept.map(|k| step_line(&k)));
        lines.write_or_name("step", &id.to_hex(), line)?;
    }
    for KeptChange { id, said } in record.changes()? {
        lines.write(&Line::Change {
            id: id.to_hex(),
            said: Oid(said.to_vec()).to_hex(),
        })?;
    }
    for (view, path) in record.paths_with_heads()? {
        let heads = record.heads(&view, &path);
        let line = heads.map(|heads| heads.map(|h| heads_line(&view, path.clone(), &h)));
        lines.write_or_name("heads", &format!("{} {path}", view.to_hex()), line)?;
    }
    let damaged = lines.damaged.split_off(0);
    lines.write(&Line::End {
        whole: damaged.is_empty(),
    })?;
    Ok(Exported { damaged })
}

/// The lines as they are written, and what was found damaged so far.
struct Lines<'w, W> {
    out: &'w mut W,
    damaged: Vec<Damage>,
}

impl<W: Write> Lines<'_, W> {
    fn write(&mut self, line: &Line) -> Result<(), RecordError> {
        serde_json::to_writer(&mut *self.out, line).map_err(std::io::Error::from)?;
        Ok(self.out.write_all(b"\n")?)
    }

    /// Writes the line, if there is one, or in its place what is damaged. A thing is named
    /// once, however many looks at it failed.
    fn write_or_name(
        &mut self,
        kind: &str,
        id: &str,
        line: Result<Option<Line>, RecordError>,
    ) -> Result<(), RecordError> {
        let why = match line {
            Ok(Some(line)) => return self.write(&line),
            Ok(None) => return Ok(()),
            Err(RecordError::Damaged(why)) => why,
            Err(e) => return Err(e),
        };
        let what = format!("{kind} {id}");
        if self.damaged.last().is_some_and(|last| last.what == what) {
            return Ok(());
        }
        self.write(&Line::Damaged {
            what: what.clone(),
            why: why.clone(),
        })?;
        self.damaged.push(Damage { what, why });
        Ok(())
    }
}

/// Reads what [`export`] wrote into `record`: an empty one, or one that shares some of it. A
/// step that is there gets the notes it has not.
///
/// All of it is checked before anything is put, but for the bytes of the texts, which the
/// record checks as they are put, first and together. So lines that are cut off or changed,
/// or that give heads other than the record has, put nothing. Lines that say they are not
/// the whole of a record are refused.
pub fn import<R: Record>(record: &mut R, lines: impl BufRead) -> Result<(), RecordError> {
    let read = Read::from(lines)?;
    read.check_what_is_named()?;
    let texts = read.texts_in_order()?;
    let steps = read.steps_in_order()?;
    let new_heads = read.new_heads(record)?;
    record.put_texts(&texts)?;
    record.put_authors(&read.authors)?;
    record.put_steps(&steps)?;
    record.put_changes(&read.changes)?;
    for (view, path, heads) in new_heads {
        if record.move_heads(view, path, None, Some(heads))? != Moved::Yes {
            return Err(other_heads(path));
        }
    }
    Ok(())
}

fn other_heads(path: &str) -> RecordError {
    RecordError::Lines(format!("the record has other heads for {path}"))
}

/// The lines of a written-out record, each checked by itself.
#[derive(Default)]
struct Read {
    texts: BTreeMap<TextId, Body>,
    authors: Vec<Author>,
    steps: BTreeMap<StepId, (Step, Vec<Note>)>,
    changes: Vec<KeptChange>,
    heads: Vec<(ViewId, String, FileHeads)>,
}

impl Read {
    fn from(lines: impl BufRead) -> Result<Read, RecordError> {
        let mut read = Read::default();
        let mut begun = false;
        let mut ended = false;
        for (index, line) in lines.lines().enumerate() {
            let line = line?;
            let refused = |why: String| RecordError::Line {
                number: index + 1,
                why,
            };
            let line: Line = serde_json::from_str(&line).map_err(|e| refused(e.to_string()))?;
            match line {
                Line::LeylineRecord { lines: LINES } if index == 0 => begun = true,
                _ if !begun => return Err(refused("not the first line of a record".into())),
                _ if ended => return Err(refused("it comes after the last line".into())),
                Line::Damaged { what, why } => {
                    return Err(refused(format!("not a whole record: {what}: {why}")));
                }
                Line::End { whole: true } => ended = true,
                line => read
                    .take(line)
                    .ok_or_else(|| refused("it does not give its id, or is malformed".into()))?,
            }
        }
        if !ended {
            return Err(RecordError::Lines("the last one is not there".to_string()));
        }
        Ok(read)
    }

    /// `None` when the line says what cannot be, or gives another id than it says.
    fn take(&mut self, line: Line) -> Option<()> {
        match line {
            Line::LeylineRecord { .. } | Line::Damaged { .. } | Line::End { .. } => return None,
            Line::Text {
                id,
                pieces,
                members,
            } => {
                let pieces: Vec<Vec<u8>> =
                    pieces.into_iter().map(bytes_of).collect::<Option<_>>()?;
                let members = ids(&members, TextId::from_hex)?;
                if pieces.len() != members.len() + 1 {
                    return None;
                }
                self.texts
                    .insert(TextId::from_hex(&id)?, Body::Pieces { pieces, members });
            }
            Line::ErasedText { id, by, at_unix_ms } => {
                let by = AuthorId::from_hex(&by)?;
                self.texts.insert(
                    TextId::from_hex(&id)?,
                    Body::Erased(Erasure { by, at_unix_ms }),
                );
            }
            Line::Person { id, name, email } => {
                self.take_author(&id, Author::Person(Person { name, email }))?;
            }
            Line::Agent {
                id,
                name,
                session,
                worked_for_name,
                worked_for_email,
            } => {
                let worked_for = Person {
                    name: worked_for_name,
                    email: worked_for_email,
                };
                let author = Author::Agent {
                    name,
                    session,
                    worked_for,
                };
                self.take_author(&id, author)?;
            }
            Line::UnknownAuthor { id } => self.take_author(&id, Author::Unknown)?,
            Line::Step(line) => {
                let id = StepId::from_hex(&line.id)?;
                let step = step_of(line).filter(|(step, _)| step.id() == id)?;
                self.steps.insert(id, step);
            }
            Line::Change { id, said } => self.changes.push(KeptChange {
                id: ChangeId::from_hex(&id)?,
                said: bytes_32(&said)?,
            }),
            Line::Heads {
                view,
                path,
                file,
                steps,
                parsed,
                rules,
                before,
                made,
            } => {
                let heads = FileHeads {
                    file: StepId::from_hex(&file)?,
                    steps: ids(&steps, StepId::from_hex)?,
                    parsed,
                    rules: bytes_32(&rules)?,
                    before: match before {
                        Some(before) => Some(TextId::from_hex(&before)?),
                        None => None,
                    },
                    made: ids(&made, StepId::from_hex)?,
                };
                self.heads.push((ViewId::from_hex(&view)?, path, heads));
            }
        }
        Some(())
    }

    fn take_author(&mut self, id: &str, author: Author) -> Option<()> {
        (author.id() == AuthorId::from_hex(id)?).then(|| self.authors.push(author))
    }

    /// That what the steps, their notes and the heads name is among the lines. What a text
    /// or a step comes after is seen when they are put in order.
    fn check_what_is_named(&self) -> Result<(), RecordError> {
        let authors: BTreeSet<AuthorId> = self.authors.iter().map(Author::id).collect();
        let has_all = |step: &Step, note: &Note| {
            let brought_back = match &note.cause {
                Cause::BroughtBack(old) => self.steps.contains_key(old),
                _ => true,
            };
            let text = step.text.is_none_or(|text| self.texts.contains_key(&text));
            text && brought_back && authors.contains(&note.author)
        };
        for (id, (step, notes)) in &self.steps {
            if !notes.iter().all(|note| has_all(step, note)) {
                return Err(RecordError::Lines(format!(
                    "the step {} names what is not there",
                    id.to_hex()
                )));
            }
        }
        for (_, path, heads) in &self.heads {
            let mut steps = heads.steps.iter().chain(&heads.made).chain([&heads.file]);
            if !steps.all(|step| self.steps.contains_key(step)) {
                return Err(RecordError::Lines(format!(
                    "the heads of {path} name a step that is not there"
                )));
            }
        }
        Ok(())
    }

    /// The heads that `record` has not; refused when it has others for one of the files.
    fn new_heads<R: Record>(
        &self,
        record: &R,
    ) -> Result<Vec<(&ViewId, &str, &FileHeads)>, RecordError> {
        let mut new = Vec::new();
        for (view, path, heads) in &self.heads {
            match record.heads(view, path)? {
                None => new.push((view, path.as_str(), heads)),
                Some(there) if there == *heads => {}
                Some(_) => return Err(other_heads(path)),
            }
        }
        Ok(new)
    }

    /// The texts, each after its members.
    fn texts_in_order(&self) -> Result<Vec<HeldText>, RecordError> {
        let named = self.texts.iter().map(|(id, body)| match body {
            Body::Pieces { members, .. } => (*id, members.iter().copied().collect()),
            Body::Erased(_) => (*id, BTreeSet::new()),
        });
        let order = after_what_they_name(&named.collect())
            .map_err(|e| no_order("text", e, |id| id.to_hex()))?;
        let held = |id: &TextId| HeldText::as_said(*id, self.texts[id].clone());
        Ok(order.iter().map(held).collect())
    }

    /// The steps, each after its parents, and once with each of its notes.
    fn steps_in_order(&self) -> Result<Vec<NotedStep>, RecordError> {
        let named = self.steps.iter().map(|(id, (step, _))| {
            let parents = step.parents.as_slice().iter().map(|p| p.step).collect();
            (*id, parents)
        });
        let order = after_what_they_name(&named.collect())
            .map_err(|e| no_order("step", e, |id| id.to_hex()))?;
        let with_each_note = |id: &StepId| {
            let (step, notes) = &self.steps[id];
            notes.iter().map(|note| NotedStep {
                step: step.clone(),
                note: note.clone(),
            })
        };
        Ok(order.iter().flat_map(with_each_note).collect())
    }
}

fn no_order<K>(what: &str, why: NoOrder<K>, hex: impl Fn(&K) -> String) -> RecordError {
    RecordError::Lines(match why {
        NoOrder::Missing(id) => format!("the {what} {} is named and is not there", hex(&id)),
        NoOrder::Ring(id) => format!("the {what} {} comes from itself", hex(&id)),
    })
}

fn text_line(text: &HeldText) -> Line {
    let id = text.id().to_hex();
    match text.body() {
        Body::Pieces { pieces, members } => Line::Text {
            id,
            pieces: pieces.iter().map(|piece| bytes_line(piece)).collect(),
            members: members.iter().map(TextId::to_hex).collect(),
        },
        Body::Erased(Erasure { by, at_unix_ms }) => Line::ErasedText {
            id,
            by: by.to_hex(),
            at_unix_ms: *at_unix_ms,
        },
    }
}

fn author_line(author: &Author) -> Line {
    let id = author.id().to_hex();
    match author.clone() {
        Author::Person(Person { name, email }) => Line::Person { id, name, email },
        Author::Agent {
            name,
            session,
            worked_for,
        } => Line::Agent {
            id,
            name,
            session,
            worked_for_name: worked_for.name,
            worked_for_email: worked_for.email,
        },
        Author::Unknown => Line::UnknownAuthor { id },
    }
}

fn step_line(kept: &KeptStep) -> Line {
    let step = &kept.step;
    Line::Step(StepLine {
        id: kept.id.to_hex(),
        text: step.text.map(|text| text.to_hex()),
        parents: step.parents.as_slice().iter().map(parent_line).collect(),
        path: step.place.path.clone(),
        name: step.place.name.clone(),
        notes: kept.notes.iter().map(note_line).collect(),
    })
}

/// The step and its notes; `None` when the line says what cannot be, as a step without one.
fn step_of(line: StepLine) -> Option<(Step, Vec<Note>)> {
    let text = match &line.text {
        None => None,
        Some(id) => Some(TextId::from_hex(id)?),
    };
    let parents: Vec<Parent> = line.parents.iter().map(parent_of).collect::<Option<_>>()?;
    let step = Step {
        text,
        parents: Parents::of(parents)?,
        place: Place {
            path: line.path,
            name: line.name,
        },
    };
    let notes: Vec<Note> = line.notes.into_iter().map(note_of).collect::<Option<_>>()?;
    let went_on = |parent: &Parent| parent.link == Link::Went;
    let has_a_text_or_had_one = step.text.is_some() || step.parents.as_slice().iter().any(went_on);
    let scored = notes.iter().all(|note| step.has_its_scores(note));
    (has_a_text_or_had_one && scored && !notes.is_empty()).then_some((step, notes))
}

fn parent_line(parent: &Parent) -> ParentLine {
    ParentLine {
        step: parent.step.to_hex(),
        link: match parent.link {
            Link::Went => LinkLine::Went,
            Link::CameFrom => LinkLine::CameFrom,
        },
        guessed: parent.certainty == Certainty::Guessed,
    }
}

fn parent_of(line: &ParentLine) -> Option<Parent> {
    Some(Parent {
        step: StepId::from_hex(&line.step)?,
        link: match line.link {
            LinkLine::Went => Link::Went,
            LinkLine::CameFrom => Link::CameFrom,
        },
        certainty: match line.guessed {
            true => Certainty::Guessed,
            false => Certainty::Sure,
        },
    })
}

fn note_line(note: &Note) -> NoteLine {
    NoteLine {
        author: note.author.to_hex(),
        at_unix_ms: note.at_unix_ms,
        cause: match &note.cause {
            Cause::Saved => CauseLine::Saved,
            Cause::ByAnAgent => CauseLine::ByAnAgent,
            Cause::FromTheDisk => CauseLine::FromTheDisk,
            Cause::InACommit(commit) => CauseLine::InACommit(commit.to_hex()),
            Cause::PointedAt => CauseLine::PointedAt,
            Cause::BroughtBack(step) => CauseLine::BroughtBack(step.to_hex()),
            Cause::FirstSeen => CauseLine::FirstSeen,
            Cause::CutAnew => CauseLine::CutAnew,
            Cause::WhileUncut => CauseLine::WhileUncut,
        },
        language: note.cut.language.clone(),
        kind: note.cut.kind.clone(),
        rules: Oid(note.cut.rules.to_vec()).to_hex(),
        scores: note.scores.iter().map(|s| s.value().to_string()).collect(),
    }
}

fn note_of(line: NoteLine) -> Option<Note> {
    let score = |score: &String| Score::of(score.parse().ok()?);
    Some(Note {
        author: AuthorId::from_hex(&line.author)?,
        at_unix_ms: line.at_unix_ms,
        cause: match line.cause {
            CauseLine::Saved => Cause::Saved,
            CauseLine::ByAnAgent => Cause::ByAnAgent,
            CauseLine::FromTheDisk => Cause::FromTheDisk,
            CauseLine::InACommit(commit) => Cause::InACommit(Oid::from_hex(&commit)?),
            CauseLine::PointedAt => Cause::PointedAt,
            CauseLine::BroughtBack(step) => Cause::BroughtBack(StepId::from_hex(&step)?),
            CauseLine::FirstSeen => Cause::FirstSeen,
            CauseLine::CutAnew => Cause::CutAnew,
            CauseLine::WhileUncut => Cause::WhileUncut,
        },
        cut: Cut {
            language: line.language,
            kind: line.kind,
            rules: bytes_32(&line.rules)?,
        },
        scores: line.scores.iter().map(score).collect::<Option<_>>()?,
    })
}

fn heads_line(view: &ViewId, path: String, heads: &FileHeads) -> Line {
    Line::Heads {
        view: view.to_hex(),
        path,
        file: heads.file.to_hex(),
        steps: heads.steps.iter().map(StepId::to_hex).collect(),
        parsed: heads.parsed,
        rules: Oid(heads.rules.to_vec()).to_hex(),
        before: heads.before.map(|text| text.to_hex()),
        made: heads.made.iter().map(StepId::to_hex).collect(),
    }
}

fn bytes_line(bytes: &[u8]) -> Bytes {
    match std::str::from_utf8(bytes) {
        Ok(text) => Bytes::Utf8(text.to_string()),
        Err(_) => Bytes::Other {
            hex: Oid(bytes.to_vec()).to_hex(),
        },
    }
}

fn bytes_of(line: Bytes) -> Option<Vec<u8>> {
    match line {
        Bytes::Utf8(text) => Some(text.into_bytes()),
        Bytes::Other { hex } => Oid::from_hex(&hex).map(|bytes| bytes.0),
    }
}

fn bytes_32(hex: &str) -> Option<[u8; 32]> {
    Oid::from_hex(hex)?.0.try_into().ok()
}

fn ids<Id>(hex: &[String], id: fn(&str) -> Option<Id>) -> Option<Vec<Id>> {
    hex.iter().map(|hex| id(hex)).collect()
}
