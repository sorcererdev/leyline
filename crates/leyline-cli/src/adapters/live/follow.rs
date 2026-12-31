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
use crate::error::{Error, Unfollowed};

/// How long nothing more must be heard after a change before an answer is begun.
pub(crate) const QUIET: Duration = Duration::from_millis(200);

/// The longest an answer waits for the quiet time, from the first thing heard: a file
/// written without pause does not hold the answers back.
pub(crate) const CEILING: Duration = Duration::from_secs(2);

/// The words of a failure, as the command line says them, `leyline: ` and all: what is
/// said on the board and on stderr when an answer cannot be made.
pub(crate) type Words = fn(&Error) -> String;

/// Makes an answer, and one more after each change `source` hears and each ring of
/// `bell`, until the bell says the command stops. What is heard while an answer is made
/// is kept by `source`, and a ring by the bell, so that exactly one more answer follows
/// it. An answer is made with the reach exactly when the reach is in, on the board, for
/// the commit HEAD names. An answer that cannot be made, the engine's panic included, is
/// said on the board and on stderr, in `words`, and the current answer stays; but not
/// while the command is stopping. One whose reading failed on a file another program held
/// is tried once more after [`QUIET`] before it is said. `Ok` once the bell says the
/// command stops; else why `source` can no longer follow the folder.
pub(crate) fn follow(
    asked: &Asked,
    words: Words,
    board: &Board,
    source: &mut dyn Source,
    bell: &Bell,
) -> Result<(), Unfollowed> {
    // The mark of the last answer made without the reach; none after a failure, or an
    // answer with the reach, so that the next change is always tried.
    let mut last: Option<Mark> = None;
    let with_reach = |head: &CommitId| board.reach_in(head);
    loop {
        board.working();
        let mut made = attempt(asked, words, &with_reach, source, last.as_ref());
        // A file that refuses to be read while another program saves it is read again
        // after the quiet time, and is no error unless it still refuses then.
        if made.as_ref().is_err_and(|unmade| unmade.held) && !bell.is_stopped() {
            std::thread::sleep(QUIET);
            // A stop heard during the wait ends it here, with no second reading: the
            // failure is then not said (below), as for any failure while stopping.
            if !bell.is_stopped() {
                made = attempt(asked, words, &with_reach, source, last.as_ref());
            }
        }
        match made {
            Ok(Some(answer)) => {
                board.made(answer.text, answer.head, answer.with_reach);
                last = (!answer.with_reach).then_some(answer.mark);
            }
            Ok(None) => board.unchanged(),
            // Stopping, a run of the indexer the answer needed was stopped: that is no
            // failure to say.
            Err(_) if bell.is_stopped() => {}
            Err(Unmade { message, .. }) => {
                last = None;
                // A stderr that is closed is no reason to stop answering.
                let _ = writeln!(std::io::stderr(), "{message}");
                board.failed(message);
            }
        }
        let heard = source.changed(QUIET, CEILING, bell.rung());
        // Cleared before `stopped` is looked at: a stop after this sets it again.
        bell.clear_ring();
        if bell.is_stopped() {
            return Ok(());
        }
        // A change heard, or the bell rang: another answer.
        heard?;
    }
}

/// Why an answer could not be made.
#[derive(Debug)]
pub(crate) struct Unmade {
    /// What is said of it, on the board and on stderr.
    pub(crate) message: String,
    /// Whether the reading of the folder failed on a file another program held.
    pub(crate) held: bool,
}

/// One answer, with the reach when `with_reach` is true of HEAD, or why it could not be
/// made, in `words`.
pub(crate) fn attempt(
    asked: &Asked,
    words: Words,
    with_reach: &dyn Fn(&CommitId) -> bool,
    source: &mut dyn Source,
    last: Option<&Mark>,
) -> Result<Option<Answer>, Unmade> {
    let mut held = false;
    let made = catch_unwind(AssertUnwindSafe(|| {
        answer::make(asked, with_reach, source, last, &mut held)
    }));
    let message = match made {
        Ok(Ok(answer)) => return Ok(answer),
        Ok(Err(failure)) => words(&failure),
        Err(payload) => words(&Error::AnswerPanicked {
            text: panic_text(payload.as_ref()),
        }),
    };
    Err(Unmade { message, held })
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
    use sorcerer_leyline_lang::domain::registry::for_path;
    use sorcerer_leyline_testkit::TestRepo;

    use super::{Asked, Bell, Board, Source, follow, panic_text};
    use crate::adapters::env::GrammarsInForce;
    use crate::adapters::testing::RefusingGrammars;
    use crate::cli::args::Cli;
    use crate::cli::failure::words;
    use crate::error::Unfollowed;
    use crate::usecases::city::CodeLimit;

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
            _: &GrammarsInForce,
            _: &CommitId,
            _: &Options,
        ) -> Result<Folder, sorcerer_leyline_history::Error> {
            self.reads += 1;
            panic!("read {}", self.reads);
        }

        fn changed(
            &mut self,
            _: Duration,
            _: Duration,
            _: &AtomicBool,
        ) -> Result<bool, Unfollowed> {
            self.waits += 1;
            if self.waits == 1 {
                Ok(true)
            } else {
                Err(Unfollowed::WatchLimit {
                    watching: self.waits,
                })
            }
        }
    }

    /// What every answer of these tests is asked, with the options of `cli`: the whole
    /// folder, nothing more.
    fn asked(cli: &Cli) -> Asked {
        Asked {
            global: cli.global_options(),
            path: None,
            deps: None,
            code_limit: CodeLimit::LeftOut,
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
        let followed = follow(&asked(&cli), words, &board, &mut source, &Bell::default());
        assert_eq!(followed, Err(Unfollowed::WatchLimit { watching: 2 }));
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
            grammars: &GrammarsInForce,
            base: &CommitId,
            options: &Options,
        ) -> Result<Folder, sorcerer_leyline_history::Error> {
            Folder::read(repo, grammars, base, options)
        }

        fn changed(
            &mut self,
            _: Duration,
            _: Duration,
            _: &AtomicBool,
        ) -> Result<bool, Unfollowed> {
            self.waits += 1;
            Err(Unfollowed::WatchEnded)
        }
    }

    #[test]
    fn a_source_that_can_no_longer_follow_ends_the_loop_with_why() {
        let (_r, _store, cli) = repository();
        let board = Board::new(false);
        let mut source = Lost { waits: 0 };
        let followed = follow(&asked(&cli), words, &board, &mut source, &Bell::default());
        assert_eq!(followed, Err(Unfollowed::WatchEnded));
        assert_eq!(source.waits, 1);
        // The answer made before is published.
        assert_eq!(board.answer().map(|(n, _)| n), Some(1));
    }

    /// A source whose first `refusals` readings fail on a file another program holds,
    /// and that reads the disk after; it notes the board's state at each reading, and can
    /// no longer follow the folder when it waits.
    struct Refusing<'a> {
        refusals: usize,
        board: &'a Board,
        states: Vec<serde_json::Value>,
    }

    impl Source for Refusing<'_> {
        fn read(
            &mut self,
            repo: &Repo,
            grammars: &GrammarsInForce,
            base: &CommitId,
            options: &Options,
        ) -> Result<Folder, sorcerer_leyline_history::Error> {
            let said: serde_json::Value = serde_json::from_str(&self.board.message().1).unwrap();
            self.states.push(said["state"].clone());
            if self.states.len() <= self.refusals {
                let why = "cannot read tests/t.py: held by another program";
                return Err(sorcerer_leyline_history::Error::HeldByAnother(why.into()));
            }
            Folder::read(repo, grammars, base, options)
        }

        fn changed(
            &mut self,
            _: Duration,
            _: Duration,
            _: &AtomicBool,
        ) -> Result<bool, Unfollowed> {
            Err(Unfollowed::WatchEnded)
        }
    }

    /// The answer, the reading of the folder refused once by a file another program
    /// held: it is read again, the answer is made, and nothing failed in between.
    #[test]
    fn a_reading_refused_once_by_a_held_file_is_made_again_and_is_no_error() {
        let (_r, _store, cli) = repository();
        let board = Board::new(false);
        let mut source = Refusing {
            refusals: 1,
            board: &board,
            states: Vec::new(),
        };
        let followed = follow(&asked(&cli), words, &board, &mut source, &Bell::default());
        assert_eq!(followed, Err(Unfollowed::WatchEnded));
        // The board said the first answer was being worked out at both readings.
        assert_eq!(source.states, ["first", "first"]);
        let said: serde_json::Value = serde_json::from_str(&board.message().1).unwrap();
        assert_ne!(said["state"], "failed");
        assert!(board.answer().is_some());
    }

    /// The reading refused twice: the answer failed, said as any reading's failure is.
    #[test]
    fn a_reading_refused_twice_by_a_held_file_fails() {
        let (_r, _store, cli) = repository();
        let board = Board::new(false);
        let mut source = Refusing {
            refusals: 2,
            board: &board,
            states: Vec::new(),
        };
        let followed = follow(&asked(&cli), words, &board, &mut source, &Bell::default());
        assert_eq!(followed, Err(Unfollowed::WatchEnded));
        assert_eq!(source.states.len(), 2);
        let said: serde_json::Value = serde_json::from_str(&board.message().1).unwrap();
        assert_eq!(said["state"], "failed");
        assert_eq!(
            said["error"],
            "leyline: git: cannot read tests/t.py: held by another program"
        );
        assert!(board.answer().is_none());
    }

    /// A source whose first reading parses with grammars that can have none, and later
    /// ones with the grammars it is given; it notes the board's message at each wait,
    /// hears one change, and then can no longer follow the folder.
    struct NoGrammarFirst<'a> {
        board: &'a Board,
        reads: usize,
        said: Vec<serde_json::Value>,
    }

    impl Source for NoGrammarFirst<'_> {
        fn read(
            &mut self,
            repo: &Repo,
            grammars: &GrammarsInForce,
            base: &CommitId,
            options: &Options,
        ) -> Result<Folder, sorcerer_leyline_history::Error> {
            self.reads += 1;
            if self.reads == 1 {
                Folder::read(repo, &RefusingGrammars, base, options)
            } else {
                Folder::read(repo, grammars, base, options)
            }
        }

        fn changed(
            &mut self,
            _: Duration,
            _: Duration,
            _: &AtomicBool,
        ) -> Result<bool, Unfollowed> {
            self.said
                .push(serde_json::from_str(&self.board.message().1).unwrap());
            if self.said.len() == 1 {
                Ok(true)
            } else {
                Err(Unfollowed::WatchEnded)
            }
        }
    }

    /// A grammar that cannot be had fails the answer, said as any failure is, and the
    /// loop waits for the next change before it reads again: one reading a change.
    #[test]
    fn a_grammar_that_cannot_be_had_is_said_and_the_next_change_answers() {
        let r = TestRepo::new();
        r.write("a.py", "def f():\n    return 1\n");
        r.commit("one");
        r.write("a.py", "def f():\n    return 2\n");
        let store = tempfile::tempdir().unwrap();
        let at = store.path().join("s.db");
        let (dir, at) = (r.path().to_str().unwrap(), at.to_str().unwrap());
        let cli = Cli::try_parse_from(["leyline", "-C", dir, "--store", at, "city"]).unwrap();
        let board = Board::new(false);
        let mut source = NoGrammarFirst {
            board: &board,
            reads: 0,
            said: Vec::new(),
        };
        let followed = follow(&asked(&cli), words, &board, &mut source, &Bell::default());
        assert_eq!(followed, Err(Unfollowed::WatchEnded));
        assert_eq!(source.reads, 2);
        let language = for_path("a.py").unwrap().name;
        assert_eq!(source.said[0]["state"], "failed");
        assert_eq!(
            source.said[0]["error"],
            format!("leyline: the {language} grammar could not be had: refused for the test")
        );
        assert_ne!(source.said[1]["state"], "failed");
        assert!(board.answer().is_some());
    }

    #[test]
    fn a_stop_ends_the_loop_without_a_reason() {
        let (_r, _store, cli) = repository();
        let board = Board::new(false);
        let bell = Bell::default();
        bell.stop();
        let mut source = Lost { waits: 0 };
        assert_eq!(
            follow(&asked(&cli), words, &board, &mut source, &bell),
            Ok(())
        );
    }

    #[test]
    fn a_panic_s_text_is_said() {
        let payload = std::panic::catch_unwind(|| panic!("broken {}", 7)).unwrap_err();
        assert_eq!(panic_text(payload.as_ref()), "broken 7");
        let payload = std::panic::catch_unwind(|| panic!("plain")).unwrap_err();
        assert_eq!(panic_text(payload.as_ref()), "plain");
    }
}
