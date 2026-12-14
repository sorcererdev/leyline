//! The write of a rename (structural rename design, decision 7): every file that holds an
//! edit, all or none. Each file is read again and must still be the bytes the edits were
//! made from; each new content goes to a temporary file beside its file, with the file's
//! mode; when all are written each is moved into place, in path order. A move that fails
//! puts back the files already moved. No temporary file is left, and no path is written
//! through a symbolic link.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::render::clean;

/// What a temporary file's name holds after its file's name: a word no file of a
/// repository is expected to carry, that no common ignore pattern matches, so that
/// `git status` shows a temporary file if one were ever left.
const TEMPORARY: &str = "leyline-rename";

/// How many names a temporary file tries before the write gives up.
const TRIES: u32 = 100;

/// Why a write did not happen, or did not happen whole.
#[derive(Debug, PartialEq, Eq)]
pub enum WriteFailure {
    /// The file is not the bytes the edits were made from: it changed after it was
    /// read. Nothing was written.
    Changed { path: String },
    /// The file, or a directory on the way to it from the root (`link`), is a symbolic
    /// link. Nothing was written.
    Link { path: String, link: String },
    /// The file could not be read again, or its new content could not be written beside
    /// it. Nothing was written.
    NotWritten { path: String, why: String },
    /// The new content of `path` could not be moved into place. The files moved before
    /// it were put back, but for those in `not_put_back`, each with why.
    Moved {
        path: String,
        why: String,
        not_put_back: Vec<(String, String)>,
    },
}

impl WriteFailure {
    /// The failure's message, one line, prefixed `leyline: `.
    pub fn message(&self) -> String {
        match self {
            WriteFailure::Changed { path } => format!(
                "leyline: {} changed in the working folder after it was read; nothing written",
                clean(path)
            ),
            WriteFailure::Link { path, link } if path == link => format!(
                "leyline: {} is a symbolic link, and a rename never writes through a link; \
                 nothing written",
                clean(path)
            ),
            WriteFailure::Link { path, link } => format!(
                "leyline: {} is reached through {}, a symbolic link, and a rename never \
                 writes through a link; nothing written",
                clean(path),
                clean(link)
            ),
            WriteFailure::NotWritten { path, why } => format!(
                "leyline: cannot write {}: {}; nothing written",
                clean(path),
                clean(why)
            ),
            WriteFailure::Moved {
                path,
                why,
                not_put_back,
            } if not_put_back.is_empty() => format!(
                "leyline: cannot move the new content of {} into place: {}; the files \
                 already written were put back, and nothing is changed",
                clean(path),
                clean(why)
            ),
            WriteFailure::Moved {
                path,
                why,
                not_put_back,
            } => format!(
                "leyline: cannot move the new content of {} into place: {}; these files \
                 hold the new content and could not be put back: {}",
                clean(path),
                clean(why),
                not_put_back
                    .iter()
                    .map(|(p, why)| format!("{} ({})", clean(p), clean(why)))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

/// Writes each file of `contents` under `root`, all or none. `expected` holds the bytes
/// each file must still have. The failure names the file and says whether the others
/// were put back.
pub fn write_all(
    root: &Path,
    expected: &BTreeMap<String, Vec<u8>>,
    contents: &BTreeMap<String, Vec<u8>>,
) -> Result<(), WriteFailure> {
    prepare(root, expected, contents)?.place(expected)
}

/// The new content of each file, written beside it, not yet moved into place.
struct Prepared {
    /// Path, from the root, the file's full path and its temporary file's, in path order.
    files: Vec<(String, PathBuf, PathBuf)>,
}

/// Reads each file of `contents` again, refusing a link and a file that is not its
/// `expected` bytes, then writes each new content to a temporary file beside its file,
/// with the file's mode. On a failure every temporary file written is removed.
fn prepare(
    root: &Path,
    expected: &BTreeMap<String, Vec<u8>>,
    contents: &BTreeMap<String, Vec<u8>>,
) -> Result<Prepared, WriteFailure> {
    let mut modes = Vec::with_capacity(contents.len());
    for path in contents.keys() {
        let full = no_link(root, path)?;
        let not_written = |e: io::Error| WriteFailure::NotWritten {
            path: path.clone(),
            why: e.to_string(),
        };
        let bytes = fs::read(&full).map_err(not_written)?;
        let want = expected
            .get(path)
            .expect("each file to write has the bytes it must still have");
        if &bytes != want {
            return Err(WriteFailure::Changed { path: path.clone() });
        }
        let permissions = fs::metadata(&full).map_err(not_written)?.permissions();
        modes.push((full, permissions));
    }
    let mut prepared = Prepared {
        files: Vec::with_capacity(contents.len()),
    };
    for ((path, bytes), (full, permissions)) in contents.iter().zip(modes) {
        match beside(&full, bytes, permissions) {
            Ok(temporary) => prepared.files.push((path.clone(), full, temporary)),
            Err(e) => {
                prepared.remove_from(0);
                return Err(WriteFailure::NotWritten {
                    path: path.clone(),
                    why: e.to_string(),
                });
            }
        }
    }
    Ok(prepared)
}

impl Prepared {
    /// Moves each temporary file into place, in path order. When a move fails, the
    /// temporary files not yet moved are removed and each file already moved is written
    /// back with its `expected` bytes.
    fn place(self, expected: &BTreeMap<String, Vec<u8>>) -> Result<(), WriteFailure> {
        for (n, (path, full, temporary)) in self.files.iter().enumerate() {
            if let Err(e) = fs::rename(temporary, full) {
                self.remove_from(n);
                let not_put_back = self.files[..n]
                    .iter()
                    .filter_map(|(path, full, _)| {
                        let permissions = fs::metadata(full).ok()?.permissions();
                        put_back(full, &expected[path], permissions)
                            .err()
                            .map(|e| (path.clone(), e.to_string()))
                    })
                    .collect();
                return Err(WriteFailure::Moved {
                    path: path.clone(),
                    why: e.to_string(),
                    not_put_back,
                });
            }
        }
        Ok(())
    }

    /// Removes the temporary files from the `n`th on.
    fn remove_from(&self, n: usize) {
        for (_, _, temporary) in &self.files[n..] {
            let _ = fs::remove_file(temporary);
        }
    }
}

/// Writes `bytes` back to `full`, a file this write moved into place, through a
/// temporary file beside it, with `permissions`.
fn put_back(full: &Path, bytes: &[u8], permissions: Permissions) -> io::Result<()> {
    let temporary = beside(full, bytes, permissions)?;
    fs::rename(&temporary, full).inspect_err(|_| {
        let _ = fs::remove_file(&temporary);
    })
}

/// The full path of `path` under `root`, when neither the file nor any directory on the
/// way to it from the root is a symbolic link; a path that does not exist is left for
/// the read to fail on.
fn no_link(root: &Path, path: &str) -> Result<PathBuf, WriteFailure> {
    let mut full = root.to_path_buf();
    let mut from_root = Vec::new();
    for part in path.split('/') {
        full.push(part);
        from_root.push(part);
        if fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(WriteFailure::Link {
                path: path.to_string(),
                link: from_root.join("/"),
            });
        }
    }
    Ok(full)
}

/// Writes `bytes` to a new file beside `full`, under a name no file had, created so that
/// an existing name is never followed or replaced, and gives it `permissions`; its path.
/// The new file is removed when anything after its creation fails.
fn beside(full: &Path, bytes: &[u8], permissions: Permissions) -> io::Result<PathBuf> {
    let dir = full
        .parent()
        .expect("a file under the root has a directory");
    let name = full
        .file_name()
        .expect("a file under the root has a name")
        .to_string_lossy();
    let mut tried = 0;
    let (temporary, mut file) = loop {
        let temporary = dir.join(format!("{name}.{TEMPORARY}-{}-{tried}", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
        {
            Ok(file) => break (temporary, file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tried + 1 < TRIES => {
                tried += 1;
            }
            Err(e) => return Err(e),
        }
    };
    let written = fill(&mut file, bytes, permissions);
    drop(file);
    match written {
        Ok(()) => Ok(temporary),
        Err(e) => {
            let _ = fs::remove_file(&temporary);
            Err(e)
        }
    }
}

/// Writes `bytes` to `file`, gives it `permissions` and makes it durable.
fn fill(file: &mut File, bytes: &[u8], permissions: Permissions) -> io::Result<()> {
    file.write_all(bytes)?;
    file.set_permissions(permissions)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder holding `files`, each path from the root with its text.
    fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let full = root.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, text).unwrap();
        }
        root
    }

    /// `pairs` as a map of path to bytes.
    fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
        pairs
            .iter()
            .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
            .collect()
    }

    /// Every file under `root`, by path from the root, with its text.
    fn listing(root: &Path) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut stack = vec![root.to_path_buf()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                let meta = fs::symlink_metadata(&path).unwrap();
                if meta.is_dir() {
                    stack.push(path);
                } else if meta.is_file() {
                    let rel = path.strip_prefix(root).unwrap().to_string_lossy();
                    out.insert(rel.to_string(), fs::read_to_string(&path).unwrap());
                }
            }
        }
        out
    }

    fn owned(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect()
    }

    #[test]
    fn every_file_is_written() {
        let root = folder(&[("a.py", "f\n"), ("pkg/b.py", "f()\n"), ("c.py", "x\n")]);
        let expected = map(&[("a.py", "f\n"), ("pkg/b.py", "f()\n")]);
        let contents = map(&[("a.py", "g\n"), ("pkg/b.py", "g()\n")]);
        write_all(root.path(), &expected, &contents).unwrap();
        assert_eq!(
            listing(root.path()),
            owned(&[("a.py", "g\n"), ("c.py", "x\n"), ("pkg/b.py", "g()\n")])
        );
    }

    #[test]
    fn a_file_changed_since_it_was_read_stops_the_write() {
        let root = folder(&[("a.py", "f\n"), ("b.py", "f() # more\n")]);
        let expected = map(&[("a.py", "f\n"), ("b.py", "f()\n")]);
        let contents = map(&[("a.py", "g\n"), ("b.py", "g()\n")]);
        let failure = write_all(root.path(), &expected, &contents).unwrap_err();
        assert_eq!(
            failure,
            WriteFailure::Changed {
                path: "b.py".to_string()
            }
        );
        assert_eq!(
            failure.message(),
            "leyline: b.py changed in the working folder after it was read; nothing written"
        );
        // Nothing written, and no temporary file.
        assert_eq!(
            listing(root.path()),
            owned(&[("a.py", "f\n"), ("b.py", "f() # more\n")])
        );
    }

    #[test]
    fn a_failed_move_puts_the_files_back() {
        let root = folder(&[("a.py", "f\n"), ("b.py", "f()\n"), ("c.py", "f\n")]);
        let expected = map(&[("a.py", "f\n"), ("b.py", "f()\n"), ("c.py", "f\n")]);
        let contents = map(&[("a.py", "g\n"), ("b.py", "g()\n"), ("c.py", "g\n")]);
        let prepared = prepare(root.path(), &expected, &contents).unwrap();
        // A directory, not empty, in place of the second file's name.
        fs::remove_file(root.path().join("b.py")).unwrap();
        fs::create_dir(root.path().join("b.py")).unwrap();
        fs::write(root.path().join("b.py/inside"), "x\n").unwrap();
        let failure = prepared.place(&expected).unwrap_err();
        let WriteFailure::Moved {
            path, not_put_back, ..
        } = &failure
        else {
            panic!("{failure:?}");
        };
        assert_eq!(path, "b.py");
        assert_eq!(not_put_back, &Vec::new());
        assert!(
            failure
                .message()
                .starts_with("leyline: cannot move the new content of b.py into place: "),
            "{}",
            failure.message()
        );
        assert!(
            failure
                .message()
                .ends_with("; the files already written were put back, and nothing is changed"),
            "{}",
            failure.message()
        );
        // The first file put back, the third never moved, and no temporary file.
        assert_eq!(
            listing(root.path()),
            owned(&[("a.py", "f\n"), ("b.py/inside", "x\n"), ("c.py", "f\n")])
        );
    }

    #[test]
    fn a_failure_that_could_not_put_back_names_each_file() {
        let failure = WriteFailure::Moved {
            path: "b.py".to_string(),
            why: "denied".to_string(),
            not_put_back: vec![("a.py".to_string(), "gone".to_string())],
        };
        assert_eq!(
            failure.message(),
            "leyline: cannot move the new content of b.py into place: denied; these files \
             hold the new content and could not be put back: a.py (gone)"
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_refused_at_the_file_and_on_the_way() {
        use std::os::unix::fs::symlink;
        let root = folder(&[("a.py", "f\n")]);
        let outside = folder(&[("b.py", "f\n"), ("pkg/c.py", "f\n")]);
        symlink(outside.path().join("b.py"), root.path().join("b.py")).unwrap();
        symlink(outside.path().join("pkg"), root.path().join("pkg")).unwrap();
        let expected = map(&[("a.py", "f\n"), ("b.py", "f\n")]);
        let contents = map(&[("a.py", "g\n"), ("b.py", "g\n")]);
        assert_eq!(
            write_all(root.path(), &expected, &contents),
            Err(WriteFailure::Link {
                path: "b.py".to_string(),
                link: "b.py".to_string()
            })
        );
        let expected = map(&[("a.py", "f\n"), ("pkg/c.py", "f\n")]);
        let contents = map(&[("a.py", "g\n"), ("pkg/c.py", "g\n")]);
        let failure = write_all(root.path(), &expected, &contents).unwrap_err();
        assert_eq!(
            failure.message(),
            "leyline: pkg/c.py is reached through pkg, a symbolic link, and a rename never \
             writes through a link; nothing written"
        );
        assert_eq!(listing(root.path()), owned(&[("a.py", "f\n")]));
        assert_eq!(
            listing(outside.path()),
            owned(&[("b.py", "f\n"), ("pkg/c.py", "f\n")])
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_temporary_file_takes_the_files_mode_and_never_an_existing_name() {
        use std::os::unix::fs::PermissionsExt;
        let root = folder(&[("a.py", "f\n")]);
        let full = root.path().join("a.py");
        fs::set_permissions(&full, Permissions::from_mode(0o600)).unwrap();
        // The first name a temporary file would take, already taken.
        let taken = root
            .path()
            .join(format!("a.py.{TEMPORARY}-{}-0", std::process::id()));
        fs::write(&taken, "mine\n").unwrap();
        write_all(
            root.path(),
            &map(&[("a.py", "f\n")]),
            &map(&[("a.py", "g\n")]),
        )
        .unwrap();
        assert_eq!(fs::read_to_string(&taken).unwrap(), "mine\n");
        assert_eq!(fs::read_to_string(&full).unwrap(), "g\n");
        assert_eq!(
            fs::metadata(&full).unwrap().permissions().mode() & 0o7777,
            0o600
        );
        assert_eq!(listing(root.path()).len(), 2);
    }
}
