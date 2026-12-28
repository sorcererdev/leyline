//! The lineage store on the disk, opened at the first need.

use sorcerer_leyline_store::SqliteStore;

use crate::adapters::env::Env;
use crate::error::Error;
use crate::ports::store_file::StoreFile;

/// The store at the environment's path, opened by [`Env::open_store`] the first time it is
/// asked for, and kept until the command ends.
pub(crate) struct SqliteStoreFile<'a> {
    env: &'a Env,
    store: Option<SqliteStore>,
}

impl<'a> SqliteStoreFile<'a> {
    /// The store of `env`; nothing is opened yet.
    pub(crate) fn new(env: &'a Env) -> SqliteStoreFile<'a> {
        SqliteStoreFile { env, store: None }
    }
}

impl StoreFile for SqliteStoreFile<'_> {
    type Store = SqliteStore;

    fn open(&mut self) -> Result<&mut SqliteStore, Error> {
        if self.store.is_none() {
            self.store = Some(self.env.open_store()?);
        }
        Ok(self.store.as_mut().expect("the store, opened above"))
    }
}
