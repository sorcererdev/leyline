//! The count of work matching did on this thread, for tests that check it grows
//! linearly.

use std::cell::Cell;

/// How much work matching did on this thread, for tests that check it grows linearly.
#[doc(hidden)]
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct MatchWork {
    /// Walks of a parsed definition: `shape_under`, `identifiers`, `shingles`.
    pub walks: u64,
    /// Of those, `shape_under` walks.
    pub shape_walks: u64,
    /// Index entries looked at while linking pairs of equal hashes.
    pub probes: u64,
    /// Pairs scored for similarity or member overlap.
    pub scored: u64,
    /// Scored pairs kept, to be sorted and linked.
    pub kept: u64,
    /// Links the last pass made, members a container carried left out.
    pub referenced: u64,
}

thread_local! {
    static WORK: Cell<MatchWork> = const { Cell::new(MatchWork { walks: 0, shape_walks: 0, probes: 0, scored: 0, kept: 0, referenced: 0 }) };
}

/// The work counted on this thread so far.
#[doc(hidden)]
pub fn match_work_on_this_thread() -> MatchWork {
    WORK.with(Cell::get)
}

pub(super) fn count(f: impl FnOnce(&mut MatchWork)) {
    WORK.with(|w| {
        let mut v = w.get();
        f(&mut v);
        w.set(v);
    });
}
