//! What the dependency half of a commit is asked through, borrowed for one command.

/// What the dependency half is asked through, borrowed for one command (one answer under
/// `city --watch`): the dependency file, the indexer's workplace and where the indexers
/// are. Each use case bounds `D` by `DepsFile`, `W` by the dependency crate's `Workplace`
/// and `I` by `Indexers`.
pub(crate) struct Asking<'a, D, W, I> {
    pub(crate) deps: &'a mut D,
    pub(crate) workplace: &'a W,
    pub(crate) indexers: &'a I,
}
