//! The thread that makes answers: it says an answer is being worked out, makes it,
//! publishes it or says why it could not be made, and waits for the next change.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use super::answer::{self, Answer, Asked, Mark};
use super::board::Board;
use super::source::Source;
use crate::Cli;

/// How long nothing more must be heard after a change before an answer is begun.
pub(crate) const QUIET: Duration = Duration::from_millis(200);

/// Makes an answer, and one more after each change `source` hears, until `stop` is set.
/// What is heard while an answer is made is kept by `source`, so that exactly one more
/// answer follows it. An answer that cannot be made, the engine's panic included, is
/// said on the board and on stderr, and the current answer stays.
pub(crate) fn follow(
    cli: &Cli,
    asked: &Asked,
    board: &Board,
    source: &mut dyn Source,
    stop: &AtomicBool,
) {
    // The mark of the last answer made; none after a failure, so that the next change is
    // always tried.
    let mut last: Option<Mark> = None;
    loop {
        board.working();
        match attempt(cli, asked, source, last.as_ref()) {
            Ok(Some(answer)) => {
                board.made(answer.text);
                last = Some(answer.mark);
            }
            Ok(None) => board.unchanged(),
            Err(message) => {
                last = None;
                eprintln!("{message}");
                board.failed(message);
            }
        }
        if !source.changed(QUIET, stop) {
            return;
        }
    }
}

/// One answer, or the message that says why it could not be made.
fn attempt(
    cli: &Cli,
    asked: &Asked,
    source: &mut dyn Source,
    last: Option<&Mark>,
) -> Result<Option<Answer>, String> {
    match catch_unwind(AssertUnwindSafe(|| {
        answer::make(cli, asked, false, source, last)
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
fn panic_text(payload: &(dyn Any + Send)) -> String {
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

    use super::{Asked, Board, Source, follow, panic_text};
    use crate::Cli;

    /// A source whose every reading panics, and that hears one change and then is
    /// stopped.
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

        fn changed(&mut self, _: Duration, _: &AtomicBool) -> bool {
            self.waits += 1;
            self.waits == 1
        }
    }

    #[test]
    fn a_panic_is_said_and_the_loop_goes_on() {
        let r = TestRepo::new();
        r.write("a.txt", "a\n");
        r.commit("one");
        let store = tempfile::tempdir().unwrap();
        let store = store.path().join("s.db");
        let (dir, store) = (r.path().to_str().unwrap(), store.to_str().unwrap());
        let cli = Cli::try_parse_from(["leyline", "-C", dir, "--store", store, "city"]).unwrap();
        let asked = Asked {
            path: None,
            deps: None,
            code_limit: None,
            ignore_file: None,
        };
        let board = Board::new();
        let mut source = Panicking { reads: 0, waits: 0 };
        follow(&cli, &asked, &board, &mut source, &AtomicBool::new(false));
        assert_eq!((source.reads, source.waits), (2, 2));
        let (_, message) = board.message();
        let said: serde_json::Value = serde_json::from_str(&message).unwrap();
        assert_eq!(said["state"], "failed");
        assert_eq!(said["error"], "leyline: the engine panicked: read 2");
    }

    #[test]
    fn a_panic_s_text_is_said() {
        let payload = std::panic::catch_unwind(|| panic!("broken {}", 7)).unwrap_err();
        assert_eq!(panic_text(payload.as_ref()), "broken 7");
        let payload = std::panic::catch_unwind(|| panic!("plain")).unwrap_err();
        assert_eq!(panic_text(payload.as_ref()), "plain");
    }
}
