//! What every use case reads through, borrowed for one command.

use sorcerer_leyline_history::domain::options::Options;

/// What every use case reads through, borrowed for one command: the repository, the
/// indexing options, what says the lines of what is being done and the grammars, with the
/// store. Each use case bounds `R`, `S`, `N` and `G` by the ports it needs (`Repository`,
/// `Store` and the store's other traits, `Notes`, `Grammars`).
pub(crate) struct Reading<'a, R, S, N, G> {
    pub(crate) view: RepoView<'a, R, N, G>,
    pub(crate) store: &'a mut S,
}

/// The repository, the indexing options, what says the lines of what is being done and
/// the grammars, without the store: what a use case needs that reads git and says lines
/// but opens no store, as the dependency half asked of a commit does.
pub(crate) struct RepoView<'a, R, N, G> {
    pub(crate) repo: &'a R,
    pub(crate) options: &'a Options,
    pub(crate) notes: &'a N,
    /// The grammars every file is parsed with: the command line's one value, lent.
    pub(crate) grammars: &'a G,
}
