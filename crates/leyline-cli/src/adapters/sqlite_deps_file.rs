//! The dependency file on the disk, beside the store.

use std::path::PathBuf;

use sorcerer_leyline_deps::Unavailable;
use sorcerer_leyline_store::SqliteDepsStore;

use crate::ports::deps_file::DepsFile;

/// The dependency file at `path`, in `dir`, opened at the first need. When it cannot be
/// opened, why, as the store's error says it, kept for every later ask.
pub(crate) struct SqliteDepsFile {
    path: PathBuf,
    dir: PathBuf,
    opened: Option<Result<SqliteDepsStore, String>>,
}

impl SqliteDepsFile {
    /// The dependency file at `path`, whose directory is `dir`; nothing is opened yet.
    pub(crate) fn new(path: PathBuf, dir: PathBuf) -> SqliteDepsFile {
        SqliteDepsFile {
            path,
            dir,
            opened: None,
        }
    }
}

impl DepsFile for SqliteDepsFile {
    type Store = SqliteDepsStore;

    fn exists(&self) -> bool {
        self.path.exists()
    }

    fn open(&mut self) -> Result<&mut SqliteDepsStore, Unavailable> {
        let path = &self.path;
        self.opened
            .get_or_insert_with(|| SqliteDepsStore::open(path).map_err(|e| e.to_string()))
            .as_mut()
            .map_err(|reason| Unavailable::Store {
                reason: reason.clone(),
            })
    }

    fn has_beside(&self, file_name: &str) -> bool {
        self.dir.join(file_name).is_file()
    }
}
