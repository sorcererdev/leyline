//! The lineage store's file, opened at the first need.

use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::error::Error;

/// The store, opened (and made) the first time a step asks for it, for a use case that
/// needs it on some of its paths only, or late: a question at a commit opens it only to
/// say a definition is in a language with no indexer, and at the working folder only
/// after HEAD's dependency half is had.
pub(crate) trait StoreFile {
    type Store: Store + LineageStore;

    /// The store, opened the first time it is asked for and the same one after.
    /// [`Error::Store`] when it cannot be opened, as a file that is not a database makes
    /// it; it is tried again the next time.
    fn open(&mut self) -> Result<&mut Self::Store, Error>;
}
