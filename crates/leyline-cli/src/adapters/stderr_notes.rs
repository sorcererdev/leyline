//! The lines a command says on stderr while it works, as every command but
//! `city --watch` writes them.

use std::time::Duration;

use sorcerer_leyline_deps::Unavailable;
use sorcerer_leyline_history::{Folder, HistorySummary, IndexSummary};

use crate::adapters::half_words::said_when_missing;
use crate::adapters::notes_sink::{Sink, WriteFailed};
use crate::domain::clean::clean;
use crate::ports::notes::{IndexerRun, Notes, RunReason};

/// Writes each note as a line on stderr, as `eprintln!` does: a write that fails panics.
#[derive(Default)]
pub(crate) struct StderrNotes {
    sink: Sink,
}

impl StderrNotes {
    /// The working folder was read: its files held at HEAD's reading and those not read,
    /// each list said when it is not empty. Said by the wiring, which reads the folder
    /// for `WORKTREE` before a use case runs; no use case says it.
    pub(crate) fn folder_read(&self, folder: &Folder) {
        if !folder.held.is_empty() {
            self.say(&format!(
                "working folder: held at HEAD's reading (a syntax error): {}",
                named(&folder.held)
            ));
        }
        if !folder.broken.is_empty() {
            self.say(&format!(
                "working folder: not read (a syntax error, and not in HEAD): {}",
                named(&folder.broken)
            ));
        }
    }
}

impl Notes for StderrNotes {
    fn tree_indexed(&self, summary: &IndexSummary) {
        self.say(&format!(
            "indexed {} files ({} parsed, {} cached); skipped {} large, {} with non-UTF-8 \
             paths, {} symlinks, {} submodules, {} ignored",
            summary.files,
            summary.parsed,
            summary.cached,
            summary.skipped_large,
            summary.skipped_non_utf8,
            summary.skipped_symlinks,
            summary.skipped_submodules,
            summary.skipped_ignored,
        ));
    }

    fn history_rebuilt(&self) {
        self.say(
            "leyline: the history is deeper than when it was indexed (a shallow clone was \
             deepened); the stored lineages were cleared and computed again",
        );
    }

    fn history_indexed(&self, summary: &HistorySummary) {
        self.say(&format!(
            "indexed history: {} commits ({} processed, {} already done), {} events{}",
            summary.commits,
            summary.processed,
            summary.already_done,
            summary.events,
            if summary.shallow {
                "; the history is shallow"
            } else {
                ""
            },
        ));
    }

    fn no_file_matches(&self, path: &str) {
        self.say(&format!("leyline: no indexed file matches {}", clean(path)));
    }

    fn indexer_starts(&self, run: &IndexerRun<'_>) {
        let line = match &run.reason {
            RunReason::Asked => {
                format!("running {} on {}…", clean(run.indexer), run.short_commit())
            }
            RunReason::ToMatch { without, other_end } => clean(&format!(
                "running {} on {} again without {}, which is not covered at {}…",
                run.indexer,
                run.short_commit(),
                without.iter().cloned().collect::<Vec<_>>().join(", "),
                other_end,
            )),
        };
        self.say(&line);
    }

    fn indexer_starts_again(&self, run: &IndexerRun<'_>, without: &str) {
        self.say(&format!(
            "{} could not analyse {}; running it again without that file…",
            clean(run.indexer),
            clean(without)
        ));
    }

    fn indexer_ended(&self, _run: &IndexerRun<'_>) {}

    fn errors_kept(&self, file_name: &str) {
        self.say(&format!(
            "The indexer's error output is in {file_name} beside the dependency file."
        ));
    }

    fn checks_timed(&self, read_back: Duration, indexed_again: Option<Duration>) {
        self.say(&checks_timed(read_back, indexed_again));
    }

    fn half_missing(&self, language: &str, revision: &str, why: &Unavailable) {
        if let Some(said) = said_when_missing(language, revision, why) {
            self.say(&said);
        }
    }

    fn lines_missing(&self, language: &str, revision: &str, why: &Unavailable) {
        self.say(&format!(
            "leyline: the lines between definitions cannot be worked out for {} at {}: {}. \
             What its files use is not known; the rest is drawn.",
            clean(language),
            clean(revision),
            clean(&why.reason()),
        ));
    }
}

impl StderrNotes {
    /// For a test: notes whose lines are kept, to be read with [`StderrNotes::kept`].
    #[cfg(test)]
    fn keeping() -> StderrNotes {
        StderrNotes {
            sink: Sink::keeping(),
        }
    }

    /// For a test: the lines kept so far, each with its newline.
    #[cfg(test)]
    fn kept(&self) -> String {
        self.sink.kept()
    }

    /// Writes `line` and a newline, as `eprintln!` does.
    fn say(&self, line: &str) {
        self.sink.say(line, WriteFailed::Panics);
    }
}

/// The line of the time the checks of a rename took, in seconds to the millisecond:
/// `checks: read back 0.012 s` when the read-back alone ran (it failed), else
/// `checks: read back 0.012 s, indexed again 2.345 s`.
fn checks_timed(read_back: Duration, indexed_again: Option<Duration>) -> String {
    let read_back = read_back.as_secs_f64();
    match indexed_again {
        None => format!("checks: read back {read_back:.3} s"),
        Some(indexed_again) => {
            let indexed_again = indexed_again.as_secs_f64();
            format!("checks: read back {read_back:.3} s, indexed again {indexed_again:.3} s")
        }
    }
}

/// `paths` made safe and joined by `, `.
fn named(paths: &[String]) -> String {
    paths
        .iter()
        .map(|p| clean(p))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use sorcerer_leyline_history::{Options, Repo};
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::notes_sink::for_tests::{commit, run};

    /// The working folder of a repository with two files held at HEAD's reading and one
    /// not read.
    fn folder_with_syntax_errors() -> Folder {
        let r = TestRepo::new();
        r.write("a.py", "def a():\n    return 1\n");
        r.write("b.py", "def b():\n    return 2\n");
        r.commit("one");
        r.write("a.py", "def a(:\n    return (1\n");
        r.write("b.py", "def b(:\n    return (2\n");
        r.write("z.py", "def z(:\n    return (3\n");
        let repo = Repo::discover(r.path()).unwrap();
        let head = repo.resolve("HEAD").unwrap();
        Folder::read(
            &repo,
            sorcerer_leyline_lang::adapters::testing::grammars(),
            &head,
            &Options::default(),
        )
        .unwrap()
    }

    #[test]
    fn the_folder_read_names_what_was_held_and_what_was_not_read() {
        let notes = StderrNotes::keeping();
        notes.folder_read(&folder_with_syntax_errors());
        assert_eq!(
            notes.kept(),
            "working folder: held at HEAD's reading (a syntax error): a.py, b.py\n\
             working folder: not read (a syntax error, and not in HEAD): z.py\n"
        );
    }

    #[test]
    fn a_tree_indexed_says_its_counts() {
        let notes = StderrNotes::keeping();
        let summary = IndexSummary {
            files: 1,
            parsed: 2,
            cached: 3,
            skipped_large: 4,
            skipped_non_utf8: 5,
            skipped_symlinks: 6,
            skipped_submodules: 7,
            skipped_ignored: 8,
        };
        notes.tree_indexed(&summary);
        assert_eq!(
            notes.kept(),
            "indexed 1 files (2 parsed, 3 cached); skipped 4 large, 5 with non-UTF-8 paths, \
             6 symlinks, 7 submodules, 8 ignored\n"
        );
    }

    #[test]
    fn the_history_indexed_says_its_counts_and_whether_it_was_computed_again() {
        let notes = StderrNotes::keeping();
        let mut summary = HistorySummary {
            commits: 1,
            processed: 2,
            already_done: 3,
            events: 4,
            shallow: false,
            rebuilt: false,
        };
        notes.history_indexed(&summary);
        summary.shallow = true;
        summary.rebuilt = true;
        notes.history_rebuilt();
        notes.history_indexed(&summary);
        assert_eq!(
            notes.kept(),
            "indexed history: 1 commits (2 processed, 3 already done), 4 events\n\
             leyline: the history is deeper than when it was indexed (a shallow clone was \
             deepened); the stored lineages were cleared and computed again\n\
             indexed history: 1 commits (2 processed, 3 already done), 4 events; the history \
             is shallow\n"
        );
    }

    #[test]
    fn no_file_matching_names_the_path_as_typed() {
        let notes = StderrNotes::keeping();
        notes.no_file_matches("src/\u{202e}x");
        assert_eq!(
            notes.kept(),
            "leyline: no indexed file matches src/\\u{202e}x\n"
        );
    }

    #[test]
    fn the_indexer_starting_says_on_what_and_why() {
        let notes = StderrNotes::keeping();
        let commit = commit();
        notes.indexer_starts(&run(&commit, RunReason::Asked));
        let without: BTreeSet<String> = ["b.py".to_string(), "a\n.py".to_string()].into();
        let reason = RunReason::ToMatch {
            without: &without,
            other_end: "v1",
        };
        notes.indexer_starts(&run(&commit, reason));
        assert_eq!(
            notes.kept(),
            "running idx\\u{1b} on 0123456789ab…\n\
             running idx\\u{1b} on 0123456789ab again without a\\n.py, b.py, which is not \
             covered at v1…\n"
        );
    }

    #[test]
    fn the_indexer_starting_again_names_the_file_left_out() {
        let notes = StderrNotes::keeping();
        let commit = commit();
        notes.indexer_starts_again(&run(&commit, RunReason::Asked), "c\t.py");
        assert_eq!(
            notes.kept(),
            "idx\\u{1b} could not analyse c\\t.py; running it again without that file…\n"
        );
    }

    #[test]
    fn the_indexer_ending_is_not_said() {
        let notes = StderrNotes::keeping();
        let commit = commit();
        notes.indexer_ended(&run(&commit, RunReason::Asked));
        assert_eq!(notes.kept(), "");
    }

    #[test]
    fn the_errors_kept_name_their_file() {
        let notes = StderrNotes::keeping();
        notes.errors_kept("errors-abc.txt");
        assert_eq!(
            notes.kept(),
            "The indexer's error output is in errors-abc.txt beside the dependency file.\n"
        );
    }

    #[test]
    fn a_half_missing_is_said_as_its_failure_when_there_is_something_to_do() {
        let notes = StderrNotes::keeping();
        let not_found = Unavailable::NotFound {
            program: "idx".to_string(),
            program_env: "LEYLINE_IDX".to_string(),
            helper: false,
            recipe: false,
        };
        notes.half_missing("toy", "HEAD", &not_found);
        // Nothing to do: nothing is said.
        let failed = Unavailable::Store {
            reason: "locked".to_string(),
        };
        notes.half_missing("toy", "HEAD", &failed);
        assert_eq!(
            notes.kept(),
            "leyline: the dependency half cannot be had for toy at HEAD: idx was not found.\n\
             Install idx or set LEYLINE_IDX.\n"
        );
    }

    /// A table that cannot be had is said whatever its reason, with that reason's words.
    #[test]
    fn lines_missing_are_said_with_the_reason() {
        let notes = StderrNotes::keeping();
        let failed = Unavailable::Store {
            reason: "locked".to_string(),
        };
        notes.lines_missing("toy", "HEAD", &failed);
        assert_eq!(
            notes.kept(),
            "leyline: the lines between definitions cannot be worked out for toy at HEAD: \
             the dependency file cannot be used: locked. What its files use is not known; the \
             rest is drawn.\n"
        );
    }

    /// rename's `checked` wrote these lines before: the read-back alone, then both, each
    /// time in seconds to the millisecond, rounded.
    #[test]
    fn the_times_of_the_checks_are_said_to_the_millisecond() {
        let notes = StderrNotes::keeping();
        notes.checks_timed(Duration::from_micros(12_345), None);
        notes.checks_timed(
            Duration::from_micros(500),
            Some(Duration::from_micros(2_345_600)),
        );
        assert_eq!(
            notes.kept(),
            "checks: read back 0.012 s
checks: read back 0.001 s, indexed again 2.346 s
"
        );
    }
}
