//! `origin`: where the lineage of the definition a target names at a commit began, and
//! each move since, once the history reachable from the commit is indexed.

use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::domain::lineage::{Event, EventKind};
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::reports::origin::Origin;
use crate::error::Error;
use crate::ports::notes::Notes;
use crate::ports::reading::Reading;
use crate::usecases::lineage::{copy_source, traced};

/// What `origin` is asked.
pub(crate) struct Request {
    /// The commit, already resolved: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The target as typed: an address, a name, or a hex prefix of a shape or skeleton.
    pub(crate) target: String,
}

/// Indexes the history reachable from the commit and says so, finds the definition the
/// target names there (none or several fail, after the history is said) and its events:
/// a lineage with none fails ([`Error::NoEventRecorded`]); for a first event that is a
/// copy, where its source lived then is looked up last.
pub(crate) fn origin<R, S, N, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    request: &Request,
) -> Result<Origin, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    G: Grammars,
{
    let commit = &request.commit;
    let traced = traced(
        reading,
        std::slice::from_ref(commit),
        commit,
        &request.target,
    )?;
    let Some((first, rest)) = traced.events.split_first() else {
        return Err(Error::NoEventRecorded {
            address: traced.address,
        });
    };
    let copied_from = match first.copied_from {
        Some(source) => copy_source(reading, first, source)?,
        None => None,
    };
    Ok(Origin {
        commit: commit.clone(),
        first: first.clone(),
        copied_from,
        moves: rest.iter().filter(|e| moved(e)).cloned().collect(),
        guessed: traced
            .events
            .iter()
            .filter(|e| e.guess.is_some())
            .cloned()
            .collect(),
        address: traced.address,
        times: traced.times,
        shallow: traced.shallow,
    })
}

/// Whether `e` renamed or moved the definition, with its container or alone.
fn moved(e: &Event) -> bool {
    matches!(
        e.kind,
        EventKind::Renamed | EventKind::Moved | EventKind::MovedWithParent
    )
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard};

    /// Three commits: `f` is made; renamed `h`; then copied as `k` into `b.py`.
    fn renamed_then_copied() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("a.py", "def f():\n    return [1, 2, 3]\n");
        repo.commit("one");
        repo.write("a.py", "def h():\n    return [1, 2, 3]\n");
        repo.commit("two");
        repo.write("b.py", "def k():\n    return [1, 2, 3]\n");
        repo.commit("three");
        repo
    }

    /// What `origin` of `target` at HEAD of `bench` gives, and the notes heard.
    fn origin_at_head(bench: &mut Bench, target: &str) -> (Result<Origin, Error>, Vec<String>) {
        let commit = bench.env.resolve("HEAD").unwrap();
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let request = Request {
            commit,
            target: target.to_string(),
        };
        let found = origin(&mut bench.reading(&mut store, &heard), &request);
        (found, heard.notes())
    }

    #[test]
    fn the_first_event_and_each_move_since_after_the_history_is_said() {
        let mut bench = Bench::new(renamed_then_copied());
        let (found, heard) = origin_at_head(&mut bench, "h");
        let found = found.unwrap();
        assert_eq!(heard, ["history_indexed 3"]);
        assert_eq!(found.address, "a.py:h");
        assert_eq!(found.first.kind, EventKind::Created);
        assert_eq!(found.copied_from, None);
        let moves: Vec<&str> = found.moves.iter().map(|e| e.kind.as_str()).collect();
        assert_eq!(moves, ["renamed"]);
        assert!(found.guessed.is_empty());
        assert!(!found.shallow);
        assert_eq!(found.times.len(), 2);
    }

    #[test]
    fn a_copy_names_where_its_source_lived_then() {
        let mut bench = Bench::new(renamed_then_copied());
        let (found, _) = origin_at_head(&mut bench, "k");
        let found = found.unwrap();
        assert_eq!(found.first.kind, EventKind::Created);
        assert_eq!(found.copied_from.as_deref(), Some("a.py:h"));
        assert!(found.moves.is_empty());
    }

    #[test]
    fn a_target_that_names_nothing_fails_after_the_history_is_said() {
        let mut bench = Bench::new(renamed_then_copied());
        let (found, heard) = origin_at_head(&mut bench, "nosuch");
        assert!(
            matches!(&found, Err(Error::NotOne { target, .. }) if target == "nosuch"),
            "{:?}",
            found.err()
        );
        assert_eq!(heard, ["history_indexed 3"]);
    }
}
