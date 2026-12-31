//! What every use case reads through, borrowed for one command.

use sorcerer_leyline_history::domain::options::Options;
use sorcerer_leyline_lang::ports::grammars::Grammars;

/// What every use case reads through, borrowed for one command: the repository, the
/// indexing options and what says the lines of what is being done, with the store. Each
/// use case bounds `R`, `S` and `N` by the ports it needs (`Repository`, `Store` and the
/// store's other traits, `Notes`).
pub(crate) struct Reading<'a, R, S, N> {
    pub(crate) view: RepoView<'a, R, N>,
    pub(crate) store: &'a mut S,
}

/// The repository, the indexing options and what says the lines of what is being done,
/// without the store: what a use case needs that reads git and says lines but opens no
/// store, as the dependency half asked of a commit does.
pub(crate) struct RepoView<'a, R, N> {
    pub(crate) repo: &'a R,
    pub(crate) options: &'a Options,
    pub(crate) notes: &'a N,
    /// The grammars the history's use cases parse with, for a use case to hand on.
    pub(crate) grammars: &'a dyn Grammars,
}
