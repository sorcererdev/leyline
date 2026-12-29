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

    fn close(&mut self) {
        self.opened = None;
    }

    fn has_beside(&self, file_name: &str) -> bool {
        self.dir.join(file_name).is_file()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file that is not a database fails the first open with the store's reason; the
    /// file is not opened again, so the same failure comes back though the file is gone,
    /// and nothing is made in its place.
    #[test]
    fn a_file_that_is_not_a_database_is_opened_once_and_its_failure_kept() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.deps.db");
        std::fs::write(&path, "garbage\n").unwrap();
        let mut file = SqliteDepsFile::new(path.clone(), dir.path().to_path_buf());
        let reason = "store database error: file is not a database".to_string();
        let first = file.open().map(|_| ()).unwrap_err();
        assert_eq!(first, Unavailable::Store { reason });
        assert_eq!(std::fs::read(&path).unwrap(), b"garbage\n");
        std::fs::remove_file(&path).unwrap();
        let second = file.open().map(|_| ()).unwrap_err();
        assert_eq!(second, first);
        assert!(!path.exists());
    }

    /// The file beside `path` whose name ends in `suffix`: `-wal` or `-shm`.
    fn beside(path: &std::path::Path, suffix: &str) -> PathBuf {
        let mut name = path.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    }

    /// Closing the file closes its store: the files that keep its log, `-wal` and `-shm`,
    /// are gone, and the next open is a fresh one that sees what was stored.
    #[test]
    fn a_closed_file_leaves_no_log_beside_it_and_opens_again_with_what_was_stored() {
        use sorcerer_leyline_store::ports::deps_store::DepsStore;
        use sorcerer_leyline_store::{DepsKey, Oid};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.deps.db");
        let key = DepsKey {
            tree: Oid(vec![0xab; 20]),
            language: "lang".to_string(),
            indexer: "indexer".to_string(),
            version: "1".to_string(),
            mode: "isolated".to_string(),
            config: [7; 32],
        };
        let mut file = SqliteDepsFile::new(path.clone(), dir.path().to_path_buf());
        file.open().unwrap().put_positions(&key, b"kept").unwrap();
        assert!(beside(&path, "-wal").exists() && beside(&path, "-shm").exists());
        file.close();
        assert!(!beside(&path, "-wal").exists(), "-wal left");
        assert!(!beside(&path, "-shm").exists(), "-shm left");
        let stored = file.open().unwrap().positions(&key).unwrap();
        assert_eq!(stored.as_deref(), Some(&b"kept"[..]));
    }

    /// A failure kept from an open is forgotten by closing: the next open tries again.
    #[test]
    fn closing_forgets_a_kept_failure() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("s.deps.db");
        std::fs::write(&path, "garbage\n").unwrap();
        let mut file = SqliteDepsFile::new(path.clone(), dir.path().to_path_buf());
        assert!(file.open().is_err());
        std::fs::remove_file(&path).unwrap();
        file.close();
        assert!(file.open().is_ok());
        assert!(path.exists());
    }
}
