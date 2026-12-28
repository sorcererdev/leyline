//! What every use case reads through, borrowed for one command.

use sorcerer_leyline_history::domain::options::Options;

/// What every use case reads through, borrowed for one command: the repository, the
/// store, the indexing options and what says the lines of what is being done. Each use
/// case bounds `R`, `S` and `N` by the ports it needs (`Repository`, `Store` and the
/// store's other traits, `Notes`).
pub(crate) struct Reading<'a, R, S, N> {
    pub(crate) repo: &'a R,
    pub(crate) store: &'a mut S,
    pub(crate) options: &'a Options,
    pub(crate) notes: &'a N,
}
