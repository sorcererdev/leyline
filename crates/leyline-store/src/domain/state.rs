//! What is at a store's path (`StoreState`), the schema version a store is written under,
//! and a language as a store is opened with it.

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
