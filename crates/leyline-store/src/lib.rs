//! The store: a per-blob cache of extracted definitions behind the `Store` trait, and
//! beside it the cache of what indexers said about trees behind `DepsStore`.

pub mod adapters;
pub mod domain;
pub mod error;
pub mod ports;

pub use adapters::sqlite::SqliteStore;
pub use adapters::sqlite_deps::SqliteDepsStore;
pub use domain::deps::{DEPS_SCHEMA_VERSION, DepsKey};
pub use domain::holder::Holder;
pub use domain::lineage::{CommitRecord, Event, EventKind, FileState, LineageId};
pub use domain::oid::Oid;
pub use domain::state::{Language, SCHEMA_VERSION, StoreState};
pub use error::StoreError;
pub use ports::deps_store::DepsStore;
pub use ports::lineage_store::LineageStore;
pub use ports::store::Store;
