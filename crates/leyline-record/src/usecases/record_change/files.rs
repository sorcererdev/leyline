//! The files of a change, each as the record last had it.

use sorcerer_leyline_lang::domain::parts::TextId;
use sorcerer_leyline_lang::domain::registry::for_path;

use super::cut::CutText;
use crate::domain::change::{Before, Change, HandedIn};
use crate::domain::heads::{FileHeads, HeadsMove};
use crate::domain::ids::{StepId, ViewId};
use crate::domain::step::Place;
use crate::domain::text::Stored;
use crate::error::RecordError;
use crate::ports::record::Record;

/// A definition of a file: the step it is at, and what that step says.
#[derive(Clone)]
pub(super) struct Definition {
    pub step: StepId,
    pub name: String,
    pub text: TextId,
}

/// Where a file stands: [`FileHeads`] with what its steps say.
#[derive(Clone)]
pub(super) struct Now {
    pub file: StepId,
    /// The file's own last text; `None` when there is no file at the path.
    pub text: Option<TextId>,
    /// Whether the file went on at another path, so that `file` is its last step at this one.
    pub is_elsewhere: bool,
    /// Of the last text that was cut. The first is the file, at that text.
    pub definitions: Vec<Definition>,
    pub parsed: bool,
    pub rules: [u8; 32],
}

pub(super) struct File {
    pub path: String,
    /// What was there before the change, as it says.
    before: Option<TextId>,
    /// Whether the change says what it began from. Else nobody is said to have made it.
    pub is_claimed: bool,
    /// The heads as they were read.
    read: Option<FileHeads>,
    /// Where the file stands after what was worked out so far; `None` for a path that the
    /// view never had.
    pub now: Option<Now>,
    /// The bytes of the last text that was cut or, while none was, of the last text. `None`
    /// when there is none, or it was erased, or the file is of no language.
    pub old: Option<Vec<u8>>,
}

/// What there is to do for a change.
#[derive(Default)]
pub(super) struct Todo<'c> {
    /// The files that are new in any way.
    pub given: Vec<&'c HandedIn>,
    /// Where each of them stands.
    pub files: Vec<File>,
    /// The steps of files that went from this `before` to this `after` already, since another
    /// told of it first: they get a note of this change's author too.
    pub told_before: Vec<StepId>,
}

pub(super) fn todo<'c, R: Record>(
    record: &R,
    view: &ViewId,
    change: &'c Change,
) -> Result<Todo<'c>, RecordError> {
    let mut todo = Todo::default();
    for handed in &change.files {
        let heads = record.heads(view, &handed.path)?;
        let text = match &heads {
            Some(heads) if !heads.has_no_file() => said(record, &[heads.file])?[0].1,
            _ => None,
        };
        let after = handed.after.as_deref().map(TextId::of);
        let before = match &handed.before {
            Before::Held(bytes) => Some(TextId::of(bytes)),
            Before::NoFile => None,
            Before::NotKnown => text,
        };
        if before == text && after == text {
            continue;
        }
        if let Some(heads) = &heads
            && after == text
            && heads.before == before
            && (!heads.made.is_empty() || heads.has_no_file())
        {
            todo.told_before.extend(&heads.made);
            continue;
        }
        todo.files
            .push(File::read(record, handed, heads, text, before)?);
        todo.given.push(handed);
    }
    Ok(todo)
}

fn said<R: Record>(
    record: &R,
    steps: &[StepId],
) -> Result<Vec<(Place, Option<TextId>)>, RecordError> {
    let said = record.said(steps)?;
    Ok(said.into_iter().map(|s| (s.place, s.text)).collect())
}

impl File {
    fn read<R: Record>(
        record: &R,
        handed: &HandedIn,
        read: Option<FileHeads>,
        text: Option<TextId>,
        before: Option<TextId>,
    ) -> Result<File, RecordError> {
        let now = match &read {
            Some(heads) => Some(Now::read(record, heads, text)?),
            None => None,
        };
        let last_cut = now.as_ref().and_then(Now::last_cut);
        let old = match last_cut.filter(|_| for_path(&handed.path).is_some()) {
            None => None,
            Some(id) => bytes(record, id, &handed.before)?,
        };
        Ok(File {
            path: handed.path.clone(),
            before,
            is_claimed: handed.before != Before::NotKnown,
            read,
            now,
            old,
        })
    }

    /// The text the file has now; `None` when there is no file.
    pub fn text(&self) -> Option<TextId> {
        self.now.as_ref()?.text
    }

    /// The step a definition of the file goes on from. The file's own is its last, also
    /// when that did not parse; there is none once the file went on at another path.
    pub fn step(&self, index: usize) -> Option<StepId> {
        let now = self.now.as_ref()?;
        match index {
            0 => (!now.is_elsewhere).then_some(now.file),
            _ => Some(now.definitions.get(index)?.step),
        }
    }

    /// The move of the file's heads, if they are others, with the steps that were `made` last
    /// at its path.
    pub fn heads_move(self, made: Vec<StepId>) -> Option<HeadsMove> {
        let mut to = self.now?.heads();
        if let Some(read) = &self.read {
            to.before = read.before;
            to.made.clone_from(&read.made);
        }
        if self.read.as_ref() == Some(&to) {
            return None;
        }
        to.before = self.before;
        // A folder new to the record may be at a step that was there.
        to.made = match made.is_empty() && !to.has_no_file() {
            true => vec![to.file],
            false => made,
        };
        Some(HeadsMove {
            path: self.path,
            from: self.read,
            to: Some(to),
        })
    }
}

/// The bytes of a text, from the record if they are not `at_hand`; `None` when erased.
fn bytes<R: Record>(
    record: &R,
    id: TextId,
    at_hand: &Before,
) -> Result<Option<Vec<u8>>, RecordError> {
    if let Before::Held(bytes) = at_hand
        && TextId::of(bytes) == id
    {
        return Ok(Some(bytes.clone()));
    }
    match record.text(&id)? {
        Stored::Bytes(bytes) => Ok(Some(bytes)),
        Stored::Erased { .. } => Ok(None),
        Stored::Missing(text) => Err(RecordError::NoText(text)),
    }
}

impl Now {
    fn read<R: Record>(
        record: &R,
        heads: &FileHeads,
        text: Option<TextId>,
    ) -> Result<Now, RecordError> {
        let mut definitions = Vec::with_capacity(heads.steps.len());
        for (&step, (place, text)) in heads.steps.iter().zip(said(record, &heads.steps)?) {
            let text = text.ok_or_else(|| {
                RecordError::Damaged(format!("{} is at a step that is gone", place.path))
            })?;
            let name = place.name;
            definitions.push(Definition { step, name, text });
        }
        Ok(Now {
            file: heads.file,
            text,
            is_elsewhere: heads.has_no_file() && said(record, &[heads.file])?[0].1.is_some(),
            definitions,
            parsed: heads.parsed,
            rules: heads.rules,
        })
    }

    /// Whether its definitions are those of `text`, one for one.
    pub fn is_cut_as(&self, text: &CutText) -> bool {
        let same = |(index, old): (usize, &Definition)| {
            old.name == text.name(index) && old.text == text.text(index)
        };
        self.definitions.len() == text.len() && self.definitions.iter().enumerate().all(same)
    }

    /// Of a path with no file any more: `file` says that it is gone, or is its last step
    /// before it went on elsewhere.
    pub fn no_file(file: StepId, is_elsewhere: bool) -> Now {
        Now {
            file,
            text: None,
            is_elsewhere,
            definitions: Vec::new(),
            parsed: true,
            rules: [0; 32],
        }
    }

    fn last_cut(&self) -> Option<TextId> {
        let cut = self.definitions.first().map(|file| file.text);
        cut.or(self.text)
    }

    fn heads(&self) -> FileHeads {
        FileHeads {
            file: self.file,
            steps: self.definitions.iter().map(|d| d.step).collect(),
            parsed: self.parsed,
            rules: self.rules,
            before: None,
            made: Vec::new(),
        }
    }
}
