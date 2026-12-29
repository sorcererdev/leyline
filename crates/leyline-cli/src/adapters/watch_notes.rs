//! The lines `city --watch` says on stderr while it answers: one when the indexer starts
//! and one when it has ended, and nothing of the rest; and, once in a run, that a watch
//! of the working folder could not be made.

use std::io::Write;
use std::path::Path;
#[cfg(test)]
use std::sync::Mutex;
use std::time::Duration;

use sorcerer_leyline_deps::Unavailable;
use sorcerer_leyline_history::{Folder, HistorySummary, IndexSummary};

use crate::domain::clean::clean;
use crate::ports::notes::{IndexerRun, Notes};

/// Writes the indexer's start and end as lines on stderr. A stderr that is closed is no
/// reason to fail: a write that fails is let go.
#[derive(Default)]
pub(crate) struct WatchNotes {
    sink: Sink,
}

/// Where the lines go.
#[derive(Default)]
enum Sink {
    #[default]
    Stderr,
    /// For a test: the lines, kept.
    #[cfg(test)]
    Kept(Mutex<String>),
}

impl WatchNotes {
    /// The working folder was read: nothing is said of it.
    pub(crate) fn folder_read(&self, _folder: &Folder) {}
}

impl Notes for WatchNotes {
    fn tree_indexed(&self, _summary: &IndexSummary) {}

    fn history_rebuilt(&self) {}

    fn history_indexed(&self, _summary: &HistorySummary) {}

    fn no_file_matches(&self, _path: &str) {}

    fn indexer_starts(&self, run: &IndexerRun<'_>) {
        self.say(&format!(
            "indexer started: {} on {}",
            clean(run.indexer),
            run.short_commit()
        ));
    }

    fn indexer_starts_again(&self, _run: &IndexerRun<'_>, _without: &str) {}

    fn indexer_ended(&self, run: &IndexerRun<'_>) {
        self.say(&format!(
            "indexer ended: {} on {}",
            clean(run.indexer),
            run.short_commit()
        ));
    }

    fn errors_kept(&self, _file_name: &str) {}

    fn half_missing(&self, _language: &str, _revision: &str, _why: &Unavailable) {}

    fn checks_timed(&self, _read_back: Duration, _indexed_again: Option<Duration>) {}
}

impl WatchNotes {
    /// Says that the watch of `path` could not be made, for `error`, both made safe:
    /// `leyline: cannot watch /repo/src: too many open files`.
    pub(crate) fn watch_not_made(&self, path: &Path, error: &notify::Error) {
        self.say(&format!(
            "leyline: cannot watch {}: {}",
            clean(&path.display().to_string()),
            clean(&error.to_string())
        ));
    }

    /// For a test: notes whose lines are kept, to be read with [`WatchNotes::kept`].
    #[cfg(test)]
    fn keeping() -> WatchNotes {
        WatchNotes {
            sink: Sink::Kept(Mutex::new(String::new())),
        }
    }

    /// For a test: the lines kept so far, each with its newline.
    #[cfg(test)]
    fn kept(&self) -> String {
        match &self.sink {
            Sink::Kept(kept) => kept.lock().expect("the kept lines").clone(),
            Sink::Stderr => String::new(),
        }
    }

    /// Writes `line` and a newline, and lets a failed write go.
    fn say(&self, line: &str) {
        match &self.sink {
            Sink::Stderr => {
                let _ = writeln!(std::io::stderr(), "{line}");
            }
            #[cfg(test)]
            Sink::Kept(kept) => {
                let mut kept = kept.lock().expect("the kept lines");
                kept.push_str(line);
                kept.push('\n');
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use sorcerer_leyline_history::{CommitId, Options, Repo};
    use sorcerer_leyline_store::Oid;
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::ports::notes::RunReason;

    /// A commit whose id begins `0123456789ab`.
    fn commit() -> CommitId {
        CommitId(Oid::from_hex("0123456789abcdef0123456789abcdef01234567").unwrap())
    }

    /// A run of the indexer `idx\u{1b}` on [`commit`] for `reason`.
    fn run<'a>(commit: &'a CommitId, reason: RunReason<'a>) -> IndexerRun<'a> {
        IndexerRun {
            indexer: "idx\u{1b}",
            commit,
            reason,
        }
    }

    #[test]
    fn the_indexer_starting_and_ending_are_said_whatever_the_reason() {
        let notes = WatchNotes::keeping();
        let commit = commit();
        let without: BTreeSet<String> = ["b.py".to_string()].into();
        let reasons = [
            RunReason::Asked,
            RunReason::ToMatch {
                without: &without,
                other_end: "v1",
            },
        ];
        for reason in reasons {
            let run = run(&commit, reason);
            notes.indexer_starts(&run);
            notes.indexer_ended(&run);
        }
        assert_eq!(
            notes.kept(),
            "indexer started: idx\\u{1b} on 0123456789ab\n\
             indexer ended: idx\\u{1b} on 0123456789ab\n\
             indexer started: idx\\u{1b} on 0123456789ab\n\
             indexer ended: idx\\u{1b} on 0123456789ab\n"
        );
    }

    /// What `live/source.rs::say` wrote before: `leyline: `, the path and the error, each
    /// made safe.
    #[test]
    fn a_watch_not_made_is_said_with_its_path_and_why() {
        let notes = WatchNotes::keeping();
        let error = notify::Error::generic("refused\u{1b}");
        notes.watch_not_made(std::path::Path::new("/r/src\u{1b}"), &error);
        assert_eq!(
            notes.kept(),
            format!(
                "leyline: cannot watch /r/src\\u{{1b}}: {}\n",
                error.to_string().replace('\u{1b}', "\\u{1b}")
            )
        );
    }

    #[test]
    fn nothing_else_is_said() {
        let notes = WatchNotes::keeping();
        let commit = commit();
        let r = TestRepo::new();
        r.write("a.py", "def a():\n    return 1\n");
        r.commit("one");
        r.write("a.py", "def a(:\n    return (1\n");
        r.write("z.py", "def z(:\n    return (3\n");
        let repo = Repo::discover(r.path()).unwrap();
        let head = repo.resolve("HEAD").unwrap();
        let folder = Folder::read(&repo, &head, &Options::default()).unwrap();
        assert!(!folder.held.is_empty() && !folder.broken.is_empty());
        notes.folder_read(&folder);
        notes.tree_indexed(&IndexSummary::default());
        let summary = HistorySummary {
            rebuilt: true,
            ..HistorySummary::default()
        };
        notes.history_rebuilt();
        notes.history_indexed(&summary);
        notes.no_file_matches("src");
        notes.indexer_starts_again(&run(&commit, RunReason::Asked), "c.py");
        notes.errors_kept("errors-abc.txt");
        let not_found = Unavailable::NotFound {
            program: "idx".to_string(),
            program_env: "LEYLINE_IDX".to_string(),
            helper: false,
            recipe: false,
        };
        notes.half_missing("toy", "HEAD", &not_found);
        notes.checks_timed(
            Duration::from_millis(12),
            Some(Duration::from_millis(2_345)),
        );
        assert_eq!(notes.kept(), "");
    }
}
