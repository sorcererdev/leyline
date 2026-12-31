//! The two checks of a rename's edited bytes, each timed: the read-back, then, when it
//! passes, the second check; the time of each check run said, pass or fail, before its
//! failure.

use std::collections::BTreeMap;

use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use super::Made;
use super::second_check::{Second, second_check};
use crate::domain::rename::check::{self, CheckFailure, ReadBack};
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::clock::Clock;
use crate::ports::indexers::Indexers;
use crate::ports::notes::Notes;
use crate::ports::reading::RepoView;

/// The two checks of the edited bytes: what the read-back reads as changed, or the
/// failure. How long each took is read from `clock` and said in the view's notes: after a
/// read-back that fails, its time alone; after the second check, both; nothing when
/// either is an error.
pub(super) fn checked<R, N, D, W, I, C, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &Asking<'_, D, W, I>,
    clock: &C,
    made: &Made,
) -> Result<Vec<String>, Error>
where
    R: Repository,
    N: Notes,
    W: Workplace,
    I: Indexers,
    C: Clock,
    G: Grammars,
{
    let r = &ReadBack {
        tree: made.tree,
        edited: made.edited,
        edits: &made.renamed.edits,
        renamed: made.members,
        old: &made.renamed.old,
        new: made.new,
        seconds: made.seconds,
    };
    let failed = |failures: Vec<CheckFailure>| {
        let lines = lines_named(view, made, &failures);
        Error::RenameChecksFailed { failures, lines }
    };

    // The read-back first; the indexer runs only when it passes. The time of each check
    // run goes to stderr, pass or fail, so that the answer of one request is the same
    // bytes each time.
    let started = clock.now();
    let read = check::read_back(r)?;
    let read_back = clock.now().duration_since(started);
    let read_as_changed = match read {
        Ok(read) => read,
        Err(failure) => {
            view.notes.checks_timed(read_back, None);
            return Err(failed(vec![failure]));
        }
    };
    let started = clock.now();
    let second = second_check(view, asking, made.head, made.positions, r)?;
    let indexed_again = clock.now().duration_since(started);
    view.notes.checks_timed(read_back, Some(indexed_again));
    match second {
        Second::Passed => Ok(read_as_changed),
        Second::Failed(failures) => Err(failed(failures)),
        Second::NotIndexed(why) => Err(Error::EditedTreeNotIndexed { why }),
    }
}

/// The line, from 1, of each byte `failures` name, when their words are written: of the
/// edited bytes of a file that holds an edit, else of HEAD's bytes of a file the engine
/// reads, else of the file in HEAD's tree, read now.
fn lines_named<R: Repository, N, G>(
    view: &RepoView<'_, R, N, G>,
    made: &Made,
    failures: &[CheckFailure],
) -> BTreeMap<(String, usize), u32> {
    let deps = made.tree.deps;
    let mut lines = BTreeMap::new();
    for (path, byte) in failures.iter().flat_map(CheckFailure::bytes_named) {
        if lines.contains_key(&(path.to_string(), byte)) {
            continue;
        }
        let bytes = made.edited.get(path).or_else(|| {
            let file = deps.files.iter().position(|(p, _)| p == path)?;
            Some(&made.sources[file])
        });
        let line = match bytes {
            Some(bytes) => line_at(bytes, byte),
            None => line_in_tree(view, made.head, path, byte),
        };
        lines.insert((path.to_string(), byte), line);
    }
    lines
}

/// The line, from 1, of `byte` of `bytes`.
fn line_at(bytes: &[u8], byte: usize) -> u32 {
    let before = &bytes[..byte.min(bytes.len())];
    before.iter().filter(|&&b| b == b'\n').count() as u32 + 1
}

/// The line, from 1, of `byte` of the file `path` of `commit`'s tree, a file the engine
/// does not read; 1 when the tree has no such file to be read.
fn line_in_tree<R: Repository, N, G>(
    view: &RepoView<'_, R, N, G>,
    commit: &CommitId,
    path: &str,
    byte: usize,
) -> u32 {
    let listing = view.repo.files_at(commit, &view.options.ignore);
    let blob = listing
        .ok()
        .and_then(|l| l.files.into_iter().find(|f| f.path == path))
        .and_then(|f| view.repo.read_blob(&f.blob).ok());
    blob.map_or(1, |bytes| line_at(&bytes, byte))
}
