//! The step each part of a file is at, in one view.

use crate::domain::ids::StepId;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct FileHeads {
    /// The file's own last step. One with no text says the file is gone, and what comes
    /// back at its path goes on from here.
    pub file: StepId,
    /// The step of each part, index for index with the parts of the last text of the file
    /// that parsed. The first is the file's, at that text.
    pub steps: Vec<StepId>,
    /// Whether the file's last text parsed.
    pub parsed: bool,
    /// The `data_fingerprint` of the rules that cut it, without which the indices mean
    /// nothing; zero for a file of no language.
    pub rules: [u8; 32],
}

/// What became of a move of a file's heads.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Moved {
    Yes,
    /// The heads were not those the caller had read, but these; nothing was changed.
    No(Option<FileHeads>),
}
