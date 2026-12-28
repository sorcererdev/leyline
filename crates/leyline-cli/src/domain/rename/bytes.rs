//! The bytes of a rename's files: HEAD's bytes of those that hold an edit, the size
//! limit the edited bytes keep to, and a file read past its budget.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::domain::tree::TreeDeps;
use sorcerer_leyline_history::domain::options::MAX_FILE_BYTES;
use sorcerer_leyline_history::error::Error;

use crate::cli::failure::Failure;
use crate::cli::render::clean;
use crate::domain::rename::edits::Edit;

/// The error of the file `path` read past the file budget of `seconds`.
pub(crate) fn over_budget(path: &str, seconds: f64) -> Error {
    Error::OverBudget {
        path: path.to_string(),
        seconds,
    }
}

/// HEAD's bytes of each file that holds an edit, by path.
pub(crate) fn head_bytes(
    deps: &TreeDeps,
    sources: &[Vec<u8>],
    edits: &[Edit],
) -> BTreeMap<String, Vec<u8>> {
    edits
        .iter()
        .map(|e| &e.path)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|path| {
            let file = deps.files.iter().position(|(p, _)| p == path);
            let file = file.expect("a file that holds an edit is read");
            (path.clone(), sources[file].clone())
        })
        .collect()
}

/// Refuses the rename when the edited bytes take a file past the size limit the engine
/// applies to a file it reads: a commit of that text would not be read, so no check of
/// it would mean anything. The first such file, by path, is named.
pub(crate) fn within_the_limit(edited: &BTreeMap<String, Vec<u8>>) -> Result<(), Failure> {
    match edited
        .iter()
        .find(|(_, bytes)| bytes.len() as u64 > MAX_FILE_BYTES)
    {
        Some((path, bytes)) => Err(Failure {
            code: 1,
            message: format!(
                "leyline: renaming makes {} {} bytes long, over the size limit of \
                 {MAX_FILE_BYTES} bytes on a file the engine reads: a commit of it would \
                 not be read",
                clean(path),
                bytes.len()
            ),
        }),
        None => Ok(()),
    }
}
