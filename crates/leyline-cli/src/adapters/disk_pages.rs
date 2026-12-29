//! `city`'s page and its description on the disk: the folder they go in, made when
//! missing, and the two files, each written whole or not at all.

use std::path::{Path, PathBuf};

use crate::error::{Error, Unwritten};

/// The folder the files go in when `--out` names none, beside the store file.
const DEFAULT_DIR: &str = "city";

/// Where the page and its description were written.
pub(crate) struct Written {
    /// `city.html`.
    pub(crate) page: PathBuf,
    /// `city.json`.
    pub(crate) description: PathBuf,
}

/// The folder the page and its description go in: `out`, else `city` beside the store
/// file at `store_path` (`city` itself when the store file has no folder).
pub(crate) fn pages_dir(out: Option<&Path>, store_path: &Path) -> PathBuf {
    match out {
        Some(dir) => dir.to_path_buf(),
        None => match store_path.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.join(DEFAULT_DIR),
            _ => PathBuf::from(DEFAULT_DIR),
        },
    }
}

/// Makes `dir` when missing, then writes `page` to `city.html` in it, then `description`
/// to `city.json`. The first that fails ends it; what was written before stays.
pub(crate) fn write_both(dir: &Path, page: &str, description: &str) -> Result<Written, Error> {
    std::fs::create_dir_all(dir).map_err(|why| Error::PageNotWritten {
        what: Unwritten::Folder,
        path: dir.to_path_buf(),
        why,
    })?;
    let written = Written {
        page: dir.join("city.html"),
        description: dir.join("city.json"),
    };
    write_file(&written.page, page)?;
    write_file(&written.description, description)?;
    Ok(written)
}

/// Writes `bytes` to `path` under a temporary name beside it, then renames it onto
/// `path`, so that a file is never seen half written. When either step fails, the
/// temporary file is taken away.
fn write_file(path: &Path, bytes: &str) -> Result<(), Error> {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let temporary = path.with_file_name(format!(
        ".{}.{}.tmp",
        name.unwrap_or_default(),
        std::process::id()
    ));
    let done = std::fs::write(&temporary, bytes).and_then(|()| std::fs::rename(&temporary, path));
    if let Err(why) = done {
        let _ = std::fs::remove_file(&temporary);
        return Err(Error::PageNotWritten {
            what: Unwritten::File,
            path: path.to_path_buf(),
            why,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Beside the store, or where `--out` says.
    #[test]
    fn the_folder_is_out_or_city_beside_the_store() {
        let store = Path::new("some/where/s.db");
        assert_eq!(pages_dir(None, store), Path::new("some/where/city"));
        assert_eq!(pages_dir(None, Path::new("s.db")), Path::new("city"));
        let out = Path::new("pages");
        assert_eq!(pages_dir(Some(out), store), out);
    }

    /// The page, then its description; a file that cannot be written leaves no temporary
    /// file, and what was written before stays.
    #[test]
    fn the_page_is_written_first_and_a_failure_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let pages = dir.path().join("pages");
        let written = write_both(&pages, "<html>", "{}").unwrap();
        assert_eq!(std::fs::read_to_string(&written.page).unwrap(), "<html>");
        assert_eq!(std::fs::read_to_string(&written.description).unwrap(), "{}");

        let blocked = dir.path().join("blocked");
        std::fs::create_dir_all(blocked.join("city.json")).unwrap();
        let failed = write_both(&blocked, "<html>", "{}");
        assert!(
            matches!(&failed, Err(Error::PageNotWritten { what: Unwritten::File, path, .. })
                if *path == blocked.join("city.json")),
            "{:?}",
            failed.err()
        );
        let mut left: Vec<String> = std::fs::read_dir(&blocked)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["city.html", "city.json"]);
    }
}
