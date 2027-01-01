//! A failure of the command line's work, as data: what went wrong and the values it
//! names. The words and the exit code of each are the command line's, in
//! `cli/failure.rs`; this type has neither.

use std::collections::BTreeMap;
use std::path::PathBuf;

use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_dupes::error::GatherError;
use sorcerer_leyline_history::error::Error as HistoryError;
use sorcerer_leyline_lang::ports::grammars::NoGrammar;
use sorcerer_leyline_store::error::StoreError;

use crate::domain::deps_request::Without;
use crate::domain::rename::check::CheckFailure;
use crate::domain::rename::edits::Refusal;
use crate::ports::installer::InstallFailure;
use crate::ports::working_folder::WriteFailure;

/// One failure that can end a command. A variant holds the values its message names.
#[derive(Debug)]
pub(crate) enum Error {
    /// What the history library could not do: find or read the repository, a revision,
    /// the ignore file, a file over its budget, the folder.
    History(HistoryError),
    /// What the store could not do: open, read or write the store file.
    Store(StoreError),
    /// A file of a language is to be parsed, and the language's grammar cannot be had.
    NoGrammar(NoGrammar),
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
    /// The checks of a rename that failed, each once, the read-back alone or the two of
    /// the second check, nothing written. `lines` is the line, from 1, of each byte of a
    /// file of the edited tree that a failure names (by path and byte), read when the
    /// checks failed.
    RenameChecksFailed {
        failures: Vec<CheckFailure>,
        lines: BTreeMap<(String, usize), u32>,
    },
    /// The second check of a rename could not run the indexer on the edited tree, for
    /// `why` (boxed: it is large): the check "indexed again" fails, nothing written.
    EditedTreeNotIndexed { why: Box<Unavailable> },
    /// A file of the working folder that a syntax error kept from being read, at `path`,
    /// that a rename's lists read again from the disk and cannot, for `why`.
    BrokenFileNotRead { path: String, why: std::io::Error },
    /// The write of a rename that did not happen, or did not happen whole, as `failure`
    /// says.
    RenameNotWritten { failure: WriteFailure },
    /// `city --watch` cannot listen on the loopback address at `port` (0: a free one),
    /// for `why`.
    CannotListen {
        port: u16,
        why: Box<dyn std::error::Error + Send + Sync>,
    },
    /// What a command gives on stdout cannot be written, for `why`, the reader not gone:
    /// every command's output once it has run, `city --watch`'s address, a line of what
    /// `setup` does.
    OutputNotWritten { why: std::io::Error },
    /// `city --watch` cannot make its token from the system's randomness, for `why`.
    NoToken { why: getrandom::Error },
    /// `city --watch` cannot handle the interrupt itself, for `why`.
    InterruptNotCaught { why: ctrlc::Error },
    /// `city --watch` cannot watch the working folder at all, for `why`.
    FolderNotWatched { why: notify::Error },
    /// `city --watch`'s server stopped accepting connections, for `why`: it does not
    /// accept again.
    StoppedAccepting { why: std::io::Error },
    /// `city --watch` no longer follows the working folder, though it was not stopping,
    /// for `why`.
    NoLongerFollowing { why: Unfollowed },
    /// An answer of `city --watch` raised a panic, with this text: said on its page and
    /// on stderr, and the command goes on.
    AnswerPanicked { text: String },
    /// A command's answer, given as JSON, cannot be made JSON, for `why`.
    AnswerNotSerialised { why: serde_json::Error },
    /// The description `city` gives cannot be made JSON, for `why`.
    DescriptionNotSerialised { why: serde_json::Error },
    /// `setup` cannot install the indexer `indexer`, for `why`.
    CannotInstall {
        indexer: String,
        why: InstallFailure,
    },
    /// `setup` cannot tell the user's folder to install into.
    NoHome,
}

/// What could not be made of a page and its description.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Unwritten {
    /// The folder they go in.
    Folder,
    /// One of the two files.
    File,
}

/// Why `city --watch` no longer follows the working folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unfollowed {
    /// The system's limit on watches refused a directory, with `watching` directories
    /// watched.
    WatchLimit { watching: usize },
    /// The watch of the working folder ended.
    WatchEnded,
    /// The answers ended, though nothing stopped them.
    AnswersEnded,
    /// The thread that makes the answers panicked outside an answer, with this text.
    Panicked { text: String },
}

impl From<HistoryError> for Error {
    fn from(e: HistoryError) -> Error {
        Error::History(e)
    }
}

impl From<NoGrammar> for Error {
    fn from(e: NoGrammar) -> Error {
        Error::NoGrammar(e)
    }
}

impl From<StoreError> for Error {
    fn from(e: StoreError) -> Error {
        Error::Store(e)
    }
}
