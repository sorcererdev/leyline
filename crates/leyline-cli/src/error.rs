//! A failure of the command line's work, as data: what went wrong and the values it
//! names. The words and the exit code of each are the command line's, in
//! `cli/failure.rs`; this type has neither.

/// One failure that can end a command. A variant holds the values its message names.
#[derive(Debug)]
pub(crate) enum Error {
    /// A target that names no definition (`found` empty) or several: the addresses of
    /// those it names, in the order found.
    NotOne { target: String, found: Vec<String> },
    /// A path given to a command that is not inside the working tree, as typed.
    PathOutside { path: String },
}
