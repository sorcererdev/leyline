//! The thread that makes answers: it says an answer is being worked out, makes it,
//! publishes it or says why it could not be made, and waits for the next change, or for
//! the reach's thread to ask for an answer.

use std::any::Any;
use std::io::Write;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use sorcerer_leyline_history::CommitId;

use super::answer::{self, Answer, Asked, Mark};
use super::bell::Bell;
use super::board::Board;
use super::source::Source;
use crate::Cli;

/// How long nothing more must be heard after a change before an answer is begun.
pub(crate) const QUIET: Duration = Duration::from_millis(200);

/// The longest an answer waits for the quiet time, from the first thing heard: a file
/// written without pause does not hold the answers back.
pub(crate) const CEILING: Duration = Duration::from_secs(2);

/// Makes an answer, and one more after each change `source` hears and each ring of
/// `bell`, until the bell says the command stops. What is heard while an answer is made
/// is kept by `source`, and a ring by the bell, so that exactly one more answer follows
/// it. An answer is made with the reach exactly when the reach is in, on the board, for
/// the commit HEAD names. An answer that cannot be made, the engine's panic included, is
/// said on the board and on stderr, and the current answer stays; but not while the
/// command is stopping. `Ok` once the bell says the command stops; else why `source` can
/// no longer follow the folder, as a message without `leyline: `.
pub(crate) fn follow(
    cli: &Cli,
    asked: &Asked,
    board: &Board,
    source: &mut dyn Source,
    bell: &Bell,
) -> Result<(), String> {
    // The mark of the last answer made without the reach; none after a failure, or an
    // answer with the reach, so that the next change is always tried.
    let mut last: Option<Mark> = None;
    let with_reach = |head: &CommitId| board.reach_in(head);
    loop {
        board.working();
        match attempt(cli, asked, &with_reach, source, last.as_ref()) {
            Ok(Some(answer)) => {
                board.made(answer.text, answer.head, answer.with_reach);
                last = (!answer.with_reach).then_some(answer.mark);
            }
            Ok(None) => board.unchanged(),
            // Stopping, a run of the indexer the answer needed was stopped: that is no
            // failure to say.
            Err(_) if bell.is_stopped() => {}
            Err(message) => {
                last = None;
                // A stderr that is closed is no reason to stop answering.
                let _ = writeln!(std::io::stderr(), "{message}");
                board.failed(message);
            }
        }
        let heard = source.changed(QUIET, CEILING, bell.rung());
        super::source::trace(|| match &heard {
            Ok(true) => {
                "work set going by: a change heard, then the quiet time or the ceiling".into()
            }
            Ok(false) => "work set going by: the bell (the reach's thread, or a stop)".into(),
            Err(e) => format!("work ended: {e}"),
        });
        // Cleared before `stopped` is looked at: a stop after this sets it again.
        bell.clear_ring();
        if bell.is_stopped() {
            return Ok(());
        }
        // A change heard, or the bell rang: another answer.
        heard?;
    }
}

/// One answer, with the reach when `with_reach` is true of HEAD, or the message that
/// says why it could not be made.
pub(crate) fn attempt(
    cli: &Cli,
    asked: &Asked,
    with_reach: &dyn Fn(&CommitId) -> bool,
    source: &mut dyn Source,
    last: Option<&Mark>,
) -> Result<Option<Answer>, String> {
    match catch_unwind(AssertUnwindSafe(|| {
        answer::make(cli, asked, with_reach, source, last)
    })) {
        Ok(Ok(answer)) => Ok(answer),
        Ok(Err(failure)) => Err(failure.message),
        Err(payload) => Err(format!(
            "leyline: the engine panicked: {}",
            panic_text(payload.as_ref())
        )),
    }
}

/// The text a panic was raised with.
pub(crate) fn panic_text(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        "no message".to_string()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    use clap::Parser;
    use sorcerer_leyline_history::{CommitId, Folder, Options, Repo};
    use sorcerer_leyline_testkit::TestRepo;

    use super::{Asked, Bell, Board, Source, follow, panic_text};
    use crate::Cli;

    /// A source whose every reading panics, and that hears one change and then can no
    /// longer follow the folder.
    struct Panicking {
        reads: usize,
        waits: usize,
    }

    impl Source for Panicking {
        fn read(
            &mut self,
            _: &Repo,
            _: &CommitId,
            _: &Options,
        ) -> Result<Folder, sorcerer_leyline_history::Error> {
            self.reads += 1;
            panic!("read {}", self.reads);
        }

        fn changed(&mut self, _: Duration, _: Duration, _: &AtomicBool) -> Result<bool, String> {
            self.waits += 1;
            if self.waits == 1 {
                Ok(true)
            } else {
                Err(format!("lost after {} waits", self.waits))
            }
        }
    }

    /// What every answer of these tests is asked: the whole folder, nothing more.
    fn asked() -> Asked {
        Asked {
            path: None,
            deps: None,
            code_limit: None,
            ignore_file: None,
        }
    }

    /// A repository of one commit, and the command line of `city` on it with a store of
    /// its own.
    fn repository() -> (TestRepo, tempfile::TempDir, Cli) {
        let r = TestRepo::new();
        r.write("a.txt", "a\n");
        r.commit("one");
        let store = tempfile::tempdir().unwrap();
        let at = store.path().join("s.db");
        let (dir, at) = (r.path().to_str().unwrap(), at.to_str().unwrap());
        let cli = Cli::try_parse_from(["leyline", "-C", dir, "--store", at, "city"]).unwrap();
        (r, store, cli)
    }

    #[test]
    fn a_panic_is_said_and_the_loop_goes_on() {
        let (_r, _store, cli) = repository();
        let board = Board::new(false);
        let mut source = Panicking { reads: 0, waits: 0 };
        let followed = follow(&cli, &asked(), &board, &mut source, &Bell::default());
        assert_eq!(followed, Err("lost after 2 waits".to_string()));
        assert_eq!((source.reads, source.waits), (2, 2));
        let (_, message) = board.message();
        let said: serde_json::Value = serde_json::from_str(&message).unwrap();
        assert_eq!(said["state"], "failed");
        assert_eq!(said["error"], "leyline: the engine panicked: read 2");
    }

    /// A source that reads the disk, and can no longer follow the folder when it waits;
    /// it counts its waits.
    struct Lost {
        waits: usize,
    }

    impl Source for Lost {
        fn read(
            &mut self,
            repo: &Repo,
            base: &CommitId,
            options: &Options,
        ) -> Result<Folder, sorcerer_leyline_history::Error> {
            Folder::read(repo, base, options)
        }

        fn changed(&mut self, _: Duration, _: Duration, _: &AtomicBool) -> Result<bool, String> {
            self.waits += 1;
            Err("cannot watch the working folder: lost".to_string())
        }
    }

    #[test]
    fn a_source_that_can_no_longer_follow_ends_the_loop_with_why() {
        let (_r, _store, cli) = repository();
        let board = Board::new(false);
        let mut source = Lost { waits: 0 };
        let followed = follow(&cli, &asked(), &board, &mut source, &Bell::default());
        assert_eq!(
            followed,
            Err("cannot watch the working folder: lost".to_string())
        );
        assert_eq!(source.waits, 1);
        // The answer made before is published.
        assert_eq!(board.answer().map(|(n, _)| n), Some(1));
    }

    #[test]
    fn a_stop_ends_the_loop_without_a_reason() {
        let (_r, _store, cli) = repository();
        let board = Board::new(false);
        let bell = Bell::default();
        bell.stop();
        let mut source = Lost { waits: 0 };
        assert_eq!(follow(&cli, &asked(), &board, &mut source, &bell), Ok(()));
    }

    #[test]
    fn a_panic_s_text_is_said() {
        let payload = std::panic::catch_unwind(|| panic!("broken {}", 7)).unwrap_err();
        assert_eq!(panic_text(payload.as_ref()), "broken 7");
        let payload = std::panic::catch_unwind(|| panic!("plain")).unwrap_err();
        assert_eq!(panic_text(payload.as_ref()), "plain");
    }
}
