//! The dependency file beside the store, opened at the first need.

use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_store::ports::deps_store::DepsStore;

/// The dependency file, opened the first time a language with an indexer asks for it,
/// so that a command over languages without one never makes it.
pub(crate) trait DepsFile {
    type Store: DepsStore;

    /// Whether the file is there, without opening it.
    fn exists(&self) -> bool;

    /// The store, opened (and made) the first time it is asked for; the same failure
    /// every time after one: the half unavailable for the store's reason
    /// ([`Unavailable::Store`]), as a dependency file that is not a database makes it.
    fn open(&mut self) -> Result<&mut Self::Store, Unavailable>;

    /// Closes the store if it is open, and forgets a failure kept from opening it: the
    /// next [`DepsFile::open`] opens the file afresh, as a new one would.
    fn close(&mut self);

    /// Whether a regular file named `file_name` is beside the dependency file: the file
    /// that keeps the indexer's error output for a tree, `errors-<tree>.txt`.
    fn has_beside(&self, file_name: &str) -> bool;
}
