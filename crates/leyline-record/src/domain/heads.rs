//! The step each part of a file is at, in one view.

use sorcerer_leyline_lang::domain::parts::TextId;

use crate::domain::author::Author;
use crate::domain::change::KeptChange;
use crate::domain::ids::StepId;
use crate::domain::step::NotedStep;
use crate::domain::text::HeldText;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileHeads {
    /// The file's own last step at this path. With no text it says that the file is gone,
    /// and what comes back at its path goes on from here. See [`FileHeads::has_no_file`].
    pub file: StepId,
    /// The step of each part, index for index with the parts of the last text of the file
    /// that parsed. The first is the file's, at that text. Empty while none has parsed, and
    /// when there is no file.
    pub steps: Vec<StepId>,
    /// Whether the file's last text parsed, or is of no language.
    pub parsed: bool,
    /// The `data_fingerprint` of the rules that cut it, without which the indices mean
    /// nothing; zero for a file of no language.
    pub rules: [u8; 32],
    /// What was there before the file's last change; `None` when there was no file.
    pub before: Option<TextId>,
    /// The steps at this path that the file's last change made, those that say something is
    /// gone too. Who tells of the same change after another gets a note on each.
    pub made: Vec<StepId>,
}

impl FileHeads {
    /// Whether there is no file at the path any more: it is gone, or went on at another path,
    /// and then `file` is the last step it had here.
    pub fn has_no_file(&self) -> bool {
        self.parsed && self.steps.is_empty()
    }
}

/// All that one change makes: put together, or not at all.
#[derive(Clone, PartialEq, Eq, Default, Debug)]
pub struct Made {
    pub change: KeptChange,
    /// Each after its members.
    pub texts: Vec<HeldText>,
    pub authors: Vec<Author>,
    /// Each after its parents.
    pub steps: Vec<NotedStep>,
    pub heads: Vec<HeadsMove>,
}

/// The heads of one file as they were read, and as they are to be.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct HeadsMove {
    pub path: String,
    pub from: Option<FileHeads>,
    pub to: Option<FileHeads>,
}

/// What became of putting what a change made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Put {
    All,
    /// The heads of a file were no longer those it was worked out from. Nothing was put.
    HeadsHadMoved,
    /// The record has this change already. Nothing was put.
    Known,
}

/// What became of a move of a file's heads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Moved {
    Yes,
    /// The heads were not those the caller had read, but these; nothing was changed.
    No(Option<FileHeads>),
}
