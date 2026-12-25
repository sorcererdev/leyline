//! The store: a per-blob cache of extracted definitions behind the `Store` trait, and
//! beside it the cache of what indexers said about trees behind `DepsStore`.

pub mod adapters;
mod deps;
pub mod domain;
mod lineage;

use sorcerer_leyline_lang::{FileDefs, Hash};

pub use adapters::sqlite::SqliteStore;
pub use adapters::sqlite_deps::SqliteDepsStore;
pub use deps::{DEPS_SCHEMA_VERSION, DepsKey, DepsStore};
pub use domain::oid::Oid;
pub use lineage::{CommitRecord, Event, EventKind, FileState, LineageId, LineageStore};

/// What is at a store's path, as looked at without opening it for writing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StoreState {
    /// Nothing is there.
    Absent,
    /// A file of the kind looked for, at this schema version (its `user_version`); an
    /// empty file, which opening sets up, is schema 0.
    Schema(u32),
    /// Something else: a database of another kind, a file that is not a database, a
    /// directory, or what cannot be read.
    Foreign,
}

impl std::fmt::Display for StoreState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreState::Absent => f.write_str("absent"),
            StoreState::Schema(n) => write!(f, "schema {n}"),
            StoreState::Foreign => f.write_str("not a Leyline store"),
        }
    }
}

/// The on-disk schema version. A file with any other version is rebuilt. It moves with
/// any change to the tables or indexes of `sqlite.rs`.
/// 5: `commits.missing_parents`; the index on `tree` also covers `kind` and `name`; the
/// indexes on `shape` and `skeleton`, which no query used, are gone.
/// 6: `languages.data`, the fingerprint of the data files each language's cached
/// definitions were extracted under.
pub const SCHEMA_VERSION: u32 = 6;

/// A language as a store is opened with it: its name, its normalisation version, and
/// the fingerprint of its data files (the files that decide what a definition is).
pub type Language<'a> = (&'a str, u32, [u8; 32]);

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

/// A cached definition, as [`Store::defs_like`] finds it: where it is, and its name.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Holder {
    pub blob: Vec<u8>,
    pub language: String,
    /// Its index among its blob's definitions.
    pub index: u32,
    pub name: String,
}

#[derive(thiserror::Error, Debug)]
pub enum StoreError {
    #[error("store I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The database engine's own error, as text, so that its types stay inside the one
    /// module that uses it.
    #[error("store database error: {0}")]
    Sqlite(String),
    #[error("{0} is a database but not a Leyline store; refusing to touch it")]
    Foreign(String),
    #[error("stored data is invalid: {0}; the store is a cache: delete it, or pass --store")]
    Corrupt(String),
    /// An entry of the dependency file, not the store, is invalid. `file` is the
    /// dependency file's name, without its directory.
    #[error(
        "the dependency file {file} beside the store is invalid: {why}; it is a cache: \
         delete that file, not the store"
    )]
    CorruptDeps { file: String, why: String },
    /// A record handed to the store that it refuses to write.
    #[error("invalid record: {0}")]
    Invalid(String),
}
