//! `leyline changes`, `origin` and `copies`: three of the four history questions, in the
//! answer's shape (design 6.3), as text or as JSON; and how each of the four is written.

use serde::Serialize;

use crate::adapters::env::{Env, GlobalOptions};
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::render::json;
use crate::cli::status_line::{lines, status_line};
use crate::domain::answer::Answer;
use crate::usecases::copies::{self, copies};

/// `leyline copies TARGET [--at REV]`: opens the repository at the revision `at` (as
/// typed) and the store, asks the use case for the copies of the definition `target`
/// names, and gives them in `format`: in text, one address a line, `-` for none.
pub(crate) fn run_copies(
    global: &GlobalOptions,
    target: &str,
    at: &str,
    format: Format,
) -> Result<String, Failure> {
    let mut env = Env::new(global)?;
    let commit = env.resolve(at)?;
    let mut store = env.open_store()?;
    let request = copies::Request {
        commit,
        target: target.to_string(),
    };
    let found = copies(&mut env.reading(&mut store), &request)?;
    let body = lines(&found.found);
    write(&found.answer(env.repo.folder()), body, format)
}

/// `answer` in JSON, or `body` and the status line.
pub(crate) fn write<T: Serialize, I: Serialize>(
    answer: &Answer<T, I>,
    body: String,
    format: Format,
) -> Result<String, Failure> {
    match format {
        Format::Json => Ok(json(answer)?),
        Format::Text => Ok(format!("{body}{}\n", status_line(answer))),
    }
}
