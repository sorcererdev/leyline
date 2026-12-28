//! A failure of the command line's work, as data: what went wrong and the values it
//! names. The words and the exit code of each are the command line's, in
//! `cli/failure.rs`; this type has neither.

use std::path::PathBuf;

use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_dupes::error::GatherError;
use sorcerer_leyline_history::error::Error as HistoryError;
use sorcerer_leyline_store::error::StoreError;

use crate::domain::deps_request::Without;
use crate::domain::rename::edits::Refusal;

/// One failure that can end a command. A variant holds the values its message names.
#[derive(Debug)]
pub(crate) enum Error {
    /// What the history library could not do: find or read the repository, a revision,
    /// the ignore file, a file over its budget, the folder.
    History(HistoryError),
    /// What the store could not do: open, read or write the store file.
    Store(StoreError),
    /// A target that names no definition (`found` empty) or several: the addresses of
    /// those it names, in the order found.
    NotOne { target: String, found: Vec<String> },
    /// A path given to a command that is not inside the working tree, as typed.
    PathOutside { path: String },
    /// `WORKTREE` given where the working folder is not read.
    WorktreeRefused,
    /// The dependency half asked of `WORKTREE`.
    DepsAtWorktree,
    /// A definition read back from the store names a language that is not registered.
    UnknownLanguage,
    /// A definition read back from the store is past the last definition its file holds.
    DefinitionOutOfRange,
    /// The lineage of the definition at `address` has no event recorded.
    NoEventRecorded { address: String },
    /// The definitions of a commit could not be gathered for `dupes`, as `failed` says;
    /// `budget_seconds` is the file budget a file over it ran over.
    Gather {
        failed: GatherError,
        budget_seconds: f64,
    },
    /// A target found only among the definitions of the languages with no indexer: the
    /// address of the one it names, which a question of the dependency half cannot answer.
    NoIndexer { address: String },
    /// `users` of a module: the target's address as the answer writes it, ordinals kept.
    IsAModule { target: String },
    /// No file read at the revision `at` is under the path `path`, both as typed.
    NoFileRead { at: String, path: String },
    /// No file read at either revision of `changed`, `from` or `to`, is under the path
    /// `path`, the three as typed.
    NoFileReadAtEither {
        from: String,
        to: String,
        path: String,
    },
    /// The semantic diff names `address`, which is no definition of either revision: an
    /// internal fault.
    NoDefinitionOfEither { address: String },
    /// The working folder is not held by the repository where a question asked of it
    /// needs it.
    FolderNotRead,
    /// The bytes of the working folder's file at `path`, held at HEAD's reading, are not
    /// among those the folder's reading kept.
    FileNotRead { path: String },
    /// The dependency half of `language` at `revision` (as written) is needed and cannot
    /// be had for `why` (boxed: it is large); the command would go without it as
    /// `without` says.
    HalfCannotBeHad {
        language: String,
        revision: String,
        why: Box<Unavailable>,
        without: Without,
    },
    /// The two ends of a `diff`, `revisions` as written, cannot be brought to leave out
    /// the same files of `language`: `not_covered` are the files not covered at either,
    /// each once, sorted; `why` is the reason of the ask that failed, when one did
    /// (boxed: it is large).
    NeverEven {
        language: String,
        revisions: [String; 2],
        not_covered: Vec<String>,
        why: Option<Box<Unavailable>>,
    },
    /// `city --deps` asked of the working folder from another revision than the commit
    /// the folder stands on.
    FolderNotOn,
    /// The code `city` would carry is `size` bytes of line text, over `limit`.
    CodeOverLimit { size: u64, limit: u64 },
    /// `city`'s page or its description cannot be written: `what` at `path` failed, for
    /// `why`.
    PageNotWritten {
        what: Unwritten,
        path: PathBuf,
        why: std::io::Error,
    },
    /// A definition renamed, at `address` as the graph has it, that the table of names
    /// lacks: an internal fault, as the list of places not settled would leave it out.
    NotInTheTable { address: String },
    /// A rename refused before anything is written, for the reason its data gives.
    RenameRefused { refusal: Refusal },
}

/// What could not be made of a page and its description.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Unwritten {
    /// The folder they go in.
    Folder,
    /// One of the two files.
    File,
}

impl From<HistoryError> for Error {
    fn from(e: HistoryError) -> Error {
        Error::History(e)
    }
}

impl From<StoreError> for Error {
    fn from(e: StoreError) -> Error {
        Error::Store(e)
    }
}
