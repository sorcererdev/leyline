//! The errors of reading git and indexing history, and of matching one commit.

use std::path::PathBuf;

use sorcerer_leyline_lang::ports::grammars::NoGrammar;
use sorcerer_leyline_store::StoreError;

#[derive(thiserror::Error, Debug)]
pub enum Error {
    #[error("not a git repository: {0}")]
    NotARepository(PathBuf),
    #[error("the repository has no commits")]
    EmptyRepository,
    #[error("unknown revision: {0}")]
    UnknownRevision(String),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("not indexed: {0}")]
    NotIndexed(String),
    #[error("history not indexed: {0}")]
    HistoryNotIndexed(String),
    #[error("git: {0}")]
    Git(String),
    /// A file of the working folder that another program held, so that it could not be
    /// read then ([`sorcerer_leyline_platform::files::held_by_another_program`]); said as
    /// [`Error::Git`] is.
    #[error("git: {0}")]
    HeldByAnother(String),
    #[error("cannot export the tree: {0}")]
    Export(String),
    #[error(
        "{path} took longer than {seconds} s to analyse; add it to .leyline/ignore, \
         or raise --file-budget"
    )]
    OverBudget { path: String, seconds: f64 },
    /// A language's grammar that could not be had for a file that was to be parsed; said
    /// as the port says it.
    #[error(transparent)]
    NoGrammar(#[from] NoGrammar),
    #[error("cannot read the ignore file {0}: {1}")]
    IgnoreFile(String, String),
    #[error("the repository has no working folder")]
    NoWorkingFolder,
    #[error(
        "WORKTREE cannot be read with sparse checkout on: the files git left out would read as deleted"
    )]
    SparseCheckout,
    #[error(
        "the store would write the working folder's record: it must be told to keep it unwritten"
    )]
    FolderNotKept,
}

pub(crate) fn git_err(e: impl std::fmt::Display) -> Error {
    Error::Git(e.to_string())
}

impl Error {
    /// Whether this is a file that another program held so that it could not be read
    /// then: it may be read once that program lets it go.
    pub fn held_by_another(&self) -> bool {
        matches!(self, Error::HeldByAnother(_))
    }
}

/// A question to a ParsedFile ran out of budget; `path` is the file it was asked of.
#[derive(thiserror::Error, Clone, PartialEq, Eq, Debug)]
pub enum MatchError {
    #[error("{path} took too long to analyse while matching")]
    OverBudget { path: String },
}
