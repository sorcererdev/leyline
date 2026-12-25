//! What indexing one tree reports: the files parsed, cached and skipped.

#[derive(Default, PartialEq, Eq, Debug)]
pub struct IndexSummary {
    /// Language files within the size limit.
    pub files: u32,
    pub parsed: u32,
    pub cached: u32,
    pub skipped_large: u32,
    pub skipped_non_utf8: u32,
    /// Symbolic links in the tree, whatever their names.
    pub skipped_symlinks: u32,
    /// Submodule entries in the tree.
    pub skipped_submodules: u32,
    /// Regular files in the tree that the ignore set matches, whatever their names.
    pub skipped_ignored: u32,
}
