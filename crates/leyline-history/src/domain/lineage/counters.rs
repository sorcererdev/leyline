//! The work `index_history` has done on this thread, for tests that check what it
//! skips and how it grows.

use std::cell::Cell;

thread_local! {
    static PARSES: Cell<u64> = const { Cell::new(0) };
    static LISTINGS: Cell<u64> = const { Cell::new(0) };
    static COPY_WORK: Cell<u64> = const { Cell::new(0) };
}

/// How many blobs `index_history` has parsed for calls made on this thread, for tests
/// that check a commit is skipped without parsing.
#[doc(hidden)]
pub fn history_parses_on_this_thread() -> u64 {
    PARSES.with(Cell::get)
}

pub(crate) fn count_parses(n: u64) {
    PARSES.with(|c| c.set(c.get() + n));
}

/// How many times `index_history` has listed a first parent's tree to find a copy's
/// source, for calls made on this thread: for tests that check a commit with nothing
/// to look up lists nothing.
#[doc(hidden)]
pub fn tree_listings_on_this_thread() -> u64 {
    LISTINGS.with(Cell::get)
}

pub(crate) fn count_listing() {
    LISTINGS.with(|c| c.set(c.get() + 1));
}

/// How much work `index_history` has done to find copies' sources among the files
/// commits left unchanged, for calls made on this thread: the rows read from the
/// store, the definitions whose sizes were summed, and the index entries written and
/// looked at. For tests that check it grows linearly.
#[doc(hidden)]
pub fn copy_work_on_this_thread() -> u64 {
    COPY_WORK.with(Cell::get)
}

pub(crate) fn count_copy_work(n: u64) {
    COPY_WORK.with(|c| c.set(c.get() + n));
}
