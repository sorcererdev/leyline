//! `setup`'s lines on standard output, each flushed as it is said.

use std::cell::RefCell;
use std::io::Write;

use crate::domain::clean::clean;
use crate::ports::installer::{Installed, SetupDone};
use crate::ports::said::{Ended, Said};

/// Standard output, written a line at a time and flushed, so that each line is out
/// before the step it describes. Every line is made safe for a terminal ([`clean`]). The
/// first error is kept and nothing more is written.
#[derive(Default)]
pub(crate) struct StdoutLines {
    error: RefCell<Option<std::io::Error>>,
}

impl StdoutLines {
    /// Writes `line` to `out` and flushes it, unless a line has already failed; keeps the
    /// error when this one fails.
    fn write_to(&self, out: &mut dyn Write, line: &str) {
        let mut error = self.error.borrow_mut();
        if error.is_some() {
            return;
        }
        if let Err(e) = writeln!(out, "{}", clean(line)).and_then(|()| out.flush()) {
            *error = Some(e);
        }
    }
}

impl Said for StdoutLines {
    fn say(&self, line: &str) {
        self.write_to(&mut std::io::stdout().lock(), line);
    }

    fn installed(&self, indexer: &str, version: &str, installed: &Installed) {
        self.say(&installed_line(indexer, version, installed));
    }

    /// Once a line could not be written: [`Ended::ReaderGone`] when the reader closed
    /// standard output (`| head -1`), else [`Ended::NotWritten`] with an error of the
    /// same kind and the same words. The error itself stays where it is, so nothing more
    /// is written and each asking is told the same.
    fn ended(&self) -> Option<Ended> {
        let error = self.error.borrow();
        let e = error.as_ref()?;
        if e.kind() == std::io::ErrorKind::BrokenPipe {
            return Some(Ended::ReaderGone);
        }
        Some(Ended::NotWritten(std::io::Error::new(
            e.kind(),
            e.to_string(),
        )))
    }
}

/// `idx 1.2: installed in FOLDER`, or `already installed in`.
fn installed_line(indexer: &str, version: &str, installed: &Installed) -> String {
    let how = match installed.done {
        SetupDone::Installed => "installed",
        SetupDone::AlreadyInstalled => "already installed",
    };
    format!(
        "{indexer} {version}: {how} in {}",
        installed.folder.display()
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A writer that keeps what it is given until it has taken `room` lines, then fails
    /// every write with `kind`.
    struct Out {
        taken: Vec<u8>,
        room: usize,
        kind: std::io::ErrorKind,
    }

    impl Write for Out {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            if self.taken.iter().filter(|b| **b == b'\n').count() >= self.room {
                return Err(self.kind.into());
            }
            self.taken.extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// The lines that reach a writer with room for one, and how the writing ended.
    fn three_lines_into_room_for_one(kind: std::io::ErrorKind) -> (String, StdoutLines) {
        let lines = StdoutLines::default();
        let mut out = Out {
            taken: Vec::new(),
            room: 1,
            kind,
        };
        for line in ["one\u{1b}", "two", "three"] {
            lines.write_to(&mut out, line);
        }
        (String::from_utf8(out.taken).unwrap(), lines)
    }

    #[test]
    fn each_line_is_written_cleaned_until_one_fails_and_none_after() {
        let (taken, lines) = three_lines_into_room_for_one(std::io::ErrorKind::BrokenPipe);
        assert_eq!(taken, "one\\u{1b}\n");
        assert!(matches!(lines.ended(), Some(Ended::ReaderGone)));
    }

    #[test]
    fn a_write_that_fails_otherwise_is_told_alike_each_time_and_the_writing_stays_ended() {
        let (_, lines) = three_lines_into_room_for_one(std::io::ErrorKind::StorageFull);
        let told = || match lines.ended() {
            Some(Ended::NotWritten(why)) => (why.kind(), why.to_string()),
            other => panic!("the failure to write, not {other:?}"),
        };
        let first = told();
        assert_eq!(first.0, std::io::ErrorKind::StorageFull);
        assert_eq!(
            first.1,
            std::io::Error::from(std::io::ErrorKind::StorageFull).to_string()
        );
        assert_eq!(told(), first);
        assert!(StdoutLines::default().ended().is_none());
    }

    #[test]
    fn the_words_handed_over_are_the_words_of_the_error_kept() {
        let lines = StdoutLines::default();
        let original = std::io::Error::from_raw_os_error(28);
        let words = original.to_string();
        *lines.error.borrow_mut() = Some(original);
        let Some(Ended::NotWritten(why)) = lines.ended() else {
            panic!("the failure to write")
        };
        assert_eq!(why.to_string(), words);
    }

    #[test]
    fn what_was_done_is_said_with_its_folder() {
        let installed = |done| Installed {
            done,
            folder: PathBuf::from("f"),
        };
        assert_eq!(
            installed_line("idx", "1.2", &installed(SetupDone::Installed)),
            "idx 1.2: installed in f"
        );
        assert_eq!(
            installed_line("idx", "1.2", &installed(SetupDone::AlreadyInstalled)),
            "idx 1.2: already installed in f"
        );
    }
}
