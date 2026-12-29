//! What the dependency half of a commit is asked through, lent for one call.

/// What the dependency half is asked through, lent to one call of a use case, which lends
/// it on to the use cases it calls: the dependency file, the indexer's workplace and where
/// the indexers are. It is made for each call from the wiring's `DependencyHalf`, the one
/// kept for a whole command (one answer under `city --watch`). Each use case bounds `D` by
/// `DepsFile`, `W` by the dependency crate's `Workplace` and `I` by `Indexers`.
pub(crate) struct Asking<'a, D, W, I> {
    pub(crate) deps: &'a mut D,
    pub(crate) workplace: &'a W,
    pub(crate) indexers: &'a I,
}
