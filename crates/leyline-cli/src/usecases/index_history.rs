//! The history reachable from some commits, indexed into the store: shared by every
//! command that reads lineages (`index`, `lineage`, `diff`, `dupes`, `changed`,
//! `changes`, `origin`, `copies` and the folder's questions).

use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::lineage::summary::HistorySummary;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::index_history::index_history;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::error::Error;
use crate::ports::notes::Notes;
use crate::ports::reading::Reading;

/// Indexes the history reachable from `tips` into the store, then says so: first, when
/// the history was deeper than when it was indexed, that the lineages stored were cleared
/// and computed again; then what was indexed. With the working folder among `tips`, its
/// step is run in memory after HEAD's history.
pub(crate) fn index_revs<R, S, N, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    tips: &[CommitId],
) -> Result<HistorySummary, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    G: Grammars,
{
    let view = &reading.view;
    let summary = index_history(
        view.repo,
        &mut *reading.store,
        view.grammars,
        tips,
        view.options,
    )?;
    if summary.rebuilt {
        view.notes.history_rebuilt();
    }
    view.notes.history_indexed(&summary);
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard};

    /// A repository of two commits: the second edits `f` and adds `g`.
    fn two_commits() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("a.py", "def f():\n    return 1\n");
        repo.commit("one");
        repo.write(
            "a.py",
            "def f():\n    return 2\n\ndef g():\n    return f()\n",
        );
        repo.commit("two");
        repo
    }

    /// `index_revs` of HEAD over `bench`'s store, twice: each summary, and the notes heard.
    fn index_head_twice(bench: &mut Bench) -> (Vec<HistorySummary>, Vec<String>) {
        let head = bench.env.resolve("HEAD").unwrap();
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let mut summaries = Vec::new();
        for _ in 0..2 {
            let summary = index_revs(
                &mut bench.reading(&mut store, &heard),
                std::slice::from_ref(&head),
            );
            summaries.push(summary.unwrap());
        }
        (summaries, heard.notes())
    }

    #[test]
    fn the_history_is_indexed_and_said_each_time_and_not_said_rebuilt() {
        let mut bench = Bench::new(two_commits());
        let (summaries, heard) = index_head_twice(&mut bench);
        assert_eq!(
            (
                summaries[0].commits,
                summaries[0].processed,
                summaries[0].rebuilt
            ),
            (2, 2, false)
        );
        assert_eq!((summaries[1].processed, summaries[1].already_done), (0, 2));
        assert_eq!(heard, ["history_indexed 2", "history_indexed 2"]);
    }
}
