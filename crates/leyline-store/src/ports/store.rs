//! The per-blob cache behind the `Store` trait.

use sorcerer_leyline_lang::domain::extract::FileDefs;
use sorcerer_leyline_lang::domain::hash::Hash;

use crate::domain::holder::Holder;
use crate::error::StoreError;

pub trait Store {
    /// The cached definitions of a blob under a language, if present.
    fn blob_defs(&self, blob: &[u8], language: &str) -> Result<Option<FileDefs>, StoreError>;
    /// Insert many in one transaction. Re-inserting an existing (blob, language) is a no-op:
    /// the first entry is kept even if a later one's content differs.
    fn put_blob_defs(&mut self, entries: &[(Vec<u8>, FileDefs)]) -> Result<(), StoreError>;
    /// Every cached definition with this `tree` hash and this kind, that is its file's
    /// module (index 0) when `module` and is not otherwise, and that has the name
    /// `name` when one is given: in a fixed order (blob bytes, then language, then
    /// index). The filters are applied by the store, so a caller that wants one name
    /// among thousands of holders reads one row.
    fn defs_like(
        &self,
        tree: &Hash,
        kind: &str,
        module: bool,
        name: Option<&str>,
    ) -> Result<Vec<Holder>, StoreError>;
}
