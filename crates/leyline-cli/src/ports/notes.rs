//! What a command says on stderr while it works, as things that happened with their
//! data: a tree or the history indexed, the indexer run, the
//! checks of a rename timed.

use std::collections::BTreeSet;
use std::time::Duration;

use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::index_summary::IndexSummary;
use sorcerer_leyline_history::domain::lineage::summary::HistorySummary;

/// What a command says on stderr while it works. A method is one thing that happened,
/// with the data its line holds; the words are the adapter's, and an adapter may say
/// nothing of a thing.
pub(crate) trait Notes {
    /// A commit's tree was indexed into the store.
    fn tree_indexed(&self, summary: &IndexSummary);
    /// The history was deeper than when it was indexed (a shallow clone was deepened): the
    /// lineages stored were cleared and computed again.
    fn history_rebuilt(&self);
    /// The history reachable from the revisions asked was indexed.
    fn history_indexed(&self, summary: &HistorySummary);
    /// No file indexed is at or under `path`, the path as typed.
    fn no_file_matches(&self, path: &str);
    /// The indexer is about to run.
    fn indexer_starts(&self, run: &IndexerRun<'_>);
    /// The indexer could not analyse `without`, a path of the tree, and is about to run
    /// again without it.
    fn indexer_starts_again(&self, run: &IndexerRun<'_>, without: &str);
    /// The indexer has ended, however it went, after one run or several.
    fn indexer_ended(&self, run: &IndexerRun<'_>);
    /// A run that failed or left a file out kept the indexer's error output in
    /// `file_name`, beside the dependency file.
    fn errors_kept(&self, file_name: &str);
    /// The dependency half of `language` at `revision` (as written) cannot be had for
    /// `why`, and the command goes on without it.
    fn half_missing(&self, language: &str, revision: &str, why: &Unavailable);
    /// The half of `language` at `revision` (as written) was had, but its table of names
    /// cannot be had for `why`: the lines of its definitions are not drawn, and what they
    /// use is not known. The command goes on.
    fn lines_missing(&self, language: &str, revision: &str, why: &Unavailable);
    /// The checks of a rename were run, pass or fail: the read-back took `read_back`;
    /// the second check, run only when the read-back passed, took `indexed_again`. Said
    /// on stderr, not in the answer, so that one request's answer is the same bytes each
    /// time.
    fn checks_timed(&self, read_back: Duration, indexed_again: Option<Duration>);
}

/// One run of a language's indexer on a commit's tree.
pub(crate) struct IndexerRun<'a> {
    /// The indexer's name, from the language's `deps.toml`.
    pub(crate) indexer: &'a str,
    /// The commit whose tree it runs on.
    pub(crate) commit: &'a CommitId,
    pub(crate) reason: RunReason<'a>,
}

impl IndexerRun<'_> {
    /// The commit as the lines name it: the first 12 digits of its id.
    pub(crate) fn short_commit(&self) -> String {
        let mut hex = self.commit.0.to_hex();
        hex.truncate(12);
        hex
    }
}

/// Why the indexer runs.
pub(crate) enum RunReason<'a> {
    /// The half was asked and nothing stored answers it.
    Asked,
    /// `diff`: to leave out of this end's half the files `without` that the other end,
    /// `other_end` (the revision as written), does not cover, so that both halves leave
    /// out the same files.
    ToMatch {
        without: &'a BTreeSet<String>,
        other_end: &'a str,
    },
}
