//! Where the lines of the two notes adapters go, [`StderrNotes`] and [`WatchNotes`]:
//! stderr, or, for a test, a string that keeps them.
//!
//! [`StderrNotes`]: crate::adapters::stderr_notes::StderrNotes
//! [`WatchNotes`]: crate::adapters::watch_notes::WatchNotes

use std::io::Write;
#[cfg(test)]
use std::sync::Mutex;

/// Where the lines go.
#[derive(Default)]
pub(crate) enum Sink {
    #[default]
    Stderr,
    /// For a test: the lines, kept.
    #[cfg(test)]
    Kept(Mutex<String>),
}

/// What a line that cannot be written on stderr does.
#[derive(Clone, Copy)]
pub(crate) enum WriteFailed {
    /// Panics, as `eprintln!` does.
    Panics,
    /// Is let go: a stderr that is closed is no reason to fail.
    LetGo,
}

impl Sink {
    /// For a test: a sink that keeps its lines, to be read with [`Sink::kept`].
    #[cfg(test)]
    pub(crate) fn keeping() -> Sink {
        Sink::Kept(Mutex::new(String::new()))
    }

    /// For a test: the lines kept so far, each with its newline.
    #[cfg(test)]
    pub(crate) fn kept(&self) -> String {
        match self {
            Sink::Kept(kept) => kept.lock().expect("the kept lines").clone(),
            Sink::Stderr => String::new(),
        }
    }

    /// Writes `line` and a newline; on stderr, a write that fails does as `failed` says.
    pub(crate) fn say(&self, line: &str, failed: WriteFailed) {
        match self {
            Sink::Stderr => match failed {
                WriteFailed::Panics => eprintln!("{line}"),
                WriteFailed::LetGo => {
                    let _ = writeln!(std::io::stderr(), "{line}");
                }
            },
            #[cfg(test)]
            Sink::Kept(kept) => {
                let mut kept = kept.lock().expect("the kept lines");
                kept.push_str(line);
                kept.push('\n');
            }
        }
    }
}

/// What the tests of both notes adapters run with.
#[cfg(test)]
pub(crate) mod for_tests {
    use sorcerer_leyline_history::CommitId;
    use sorcerer_leyline_store::Oid;

    use crate::ports::notes::{IndexerRun, RunReason};

    /// A commit whose id begins `0123456789ab`.
    pub(crate) fn commit() -> CommitId {
        CommitId(Oid::from_hex("0123456789abcdef0123456789abcdef01234567").unwrap())
    }

    /// A run of the indexer `idx\u{1b}` on [`commit`] for `reason`.
    pub(crate) fn run<'a>(commit: &'a CommitId, reason: RunReason<'a>) -> IndexerRun<'a> {
        IndexerRun {
            indexer: "idx\u{1b}",
            commit,
            reason,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sink_that_keeps_keeps_each_line_with_its_newline_whatever_a_failure_would_do() {
        let sink = Sink::keeping();
        sink.say("one", WriteFailed::Panics);
        sink.say("two", WriteFailed::LetGo);
        assert_eq!(sink.kept(), "one\ntwo\n");
        assert_eq!(Sink::Stderr.kept(), "");
    }
}
