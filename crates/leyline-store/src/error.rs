//! The store's errors.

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
