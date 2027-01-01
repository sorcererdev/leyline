//! The thread that has the indexer run, with `--deps`: after the first answer, for the
//! commit the current answer stands on, it makes an answer with the reach, which runs
//! the indexer when nothing is stored for that commit's tree. It then says on the board
//! whether the reach is in for that commit, and asks the answering thread for an answer.
//! A run is never cut short because HEAD moved: the run for the new commit follows it.

use std::cell::RefCell;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use sorcerer_leyline_history::{CommitId, Folder, Options, Repo};

use super::answer::Asked;
use super::bell::{Bell, LOOK};
use super::board::Board;
use super::follow;
use super::follow::Words;
use super::source::Source;
use crate::adapters::env::GrammarsInForce;
use crate::error::Unfollowed;

/// The folder read from the disk, unwatched: the answering thread watches.
struct Unwatched;

impl Source for Unwatched {
    fn read(
        &mut self,
        repo: &Repo,
        grammars: &GrammarsInForce,
        base: &CommitId,
        options: &Options,
    ) -> Result<Folder, sorcerer_leyline_history::Error> {
        Folder::read(repo, grammars, base, options)
    }

    fn changed(&mut self, _: Duration, _: Duration, _: &AtomicBool) -> Result<bool, Unfollowed> {
        Ok(false)
    }
}

/// Has the reach worked out, for each commit an answer stands on that the reach is
/// neither in nor failed for, until `bell` says the command stops. A reach that failed
/// is not tried again for the same commit: the board's `Failed` for that commit keeps
/// [`Board::reach_wanted`] from giving it again. An answer
/// with the reach that fails where one without it fails too says nothing of the reach
/// (the code over its limit, say): the reach is then tried again after the next answer.
pub(crate) fn reach(asked: &Asked, words: Words, board: &Board, bell: &Bell) {
    let mut after = 0;
    while let Some((wanted, readings)) = board.reach_wanted(after, bell.stopped(), LOOK) {
        if bell.is_stopped() {
            return;
        }
        after = readings;
        // The commit HEAD names when the answer is made, which may be newer than the
        // one wanted.
        let head = RefCell::new(None);
        let with_reach = |found: &CommitId| {
            *head.borrow_mut() = Some(found.clone());
            true
        };
        let made = follow::attempt(asked, words, &with_reach, &mut Unwatched, None);
        if bell.is_stopped() {
            return;
        }
        let head = head.into_inner().unwrap_or(wanted);
        match made {
            Ok(_) => board.reached(head, Ok(())),
            // The reach failed only when an answer without it can be made. When neither
            // can, nothing is said of the reach: it is tried again after the next answer.
            Err(unmade)
                if follow::attempt(asked, words, &|_| false, &mut Unwatched, None).is_ok() =>
            {
                board.reached(head, Err(reason(&unmade.message)));
            }
            Err(_) => continue,
        }
        bell.ring();
    }
}

/// The reason a reach could not be had, as the message says it: the first line of the
/// engine's message, without `leyline: `.
fn reason(message: &str) -> String {
    let first = message.lines().next().unwrap_or("");
    first.strip_prefix("leyline: ").unwrap_or(first).to_string()
}

#[cfg(test)]
mod tests {
    use super::reason;

    #[test]
    fn the_reason_is_the_first_line_without_the_name() {
        assert_eq!(
            reason("leyline: no half at HEAD: x failed\nadvice\n"),
            "no half at HEAD: x failed"
        );
        assert_eq!(reason("plain"), "plain");
        assert_eq!(reason(""), "");
    }
}
