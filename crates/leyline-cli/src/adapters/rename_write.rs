//! The write of a rename (structural rename design, decision 7): every file that holds an
//! edit, all or none. Each file is read again and must still be the bytes the edits were
//! made from; each new content goes to a temporary file beside its file, made readable
//! and writable by its owner alone and then given the file's mode; when all are written,
//! each file is compared once more and then each is moved into place, in path order. A
//! move that fails puts back the files already moved. No temporary file is left, and no
//! path is written through a symbolic link.

use std::collections::BTreeMap;
use std::fs::{self, File, Permissions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::cli::render::clean;

/// What a temporary file's name holds after its file's name: a word no file of a
/// repository is expected to carry, that no common ignore pattern matches, so that
/// `git status` shows a temporary file if one were ever left.
const TEMPORARY: &str = "leyline-rename";

/// How many names a temporary file tries before the write gives up.
const TRIES: u32 = 100;

/// Why a write did not happen, or did not happen whole.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WriteFailure {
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
    /// it were put back, those in `put_back`, but for those in `not_put_back`, each with
    /// why; when both are empty, nothing written.
    Moved {
        path: String,
        why: String,
        put_back: Vec<String>,
        not_put_back: Vec<(String, String)>,
    },
}

impl WriteFailure {
    /// The failure's message, one line, prefixed `leyline: `.
    pub(crate) fn message(&self) -> String {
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
                put_back,
                not_put_back,
            } if put_back.is_empty() && not_put_back.is_empty() => format!(
                "leyline: cannot move the new content of {} into place: {}; nothing \
                 written",
                clean(path),
                clean(why)
            ),
            WriteFailure::Moved {
                path,
                why,
                not_put_back,
                ..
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
                ..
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
pub(crate) fn write_all(
    root: &Path,
    expected: &BTreeMap<String, Vec<u8>>,
    contents: &BTreeMap<String, Vec<u8>>,
) -> Result<(), WriteFailure> {
    prepare(root, expected, contents)?
        .verify(expected)?
        .place(expected)
}

/// The new content of each file, written beside it, not yet moved into place.
struct Prepared {
    /// The root the paths are from.
    root: PathBuf,
    /// In path order.
    files: Vec<Staged>,
}

/// One file's new content, written beside it.
struct Staged {
    /// From the root.
    path: String,
    full: PathBuf,
    temporary: PathBuf,
    /// The file's, as read before anything was written: what its new content and, after
    /// a failed move, its old content are given.
    permissions: Permissions,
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
        root: root.to_path_buf(),
        files: Vec::with_capacity(contents.len()),
    };
    for ((path, bytes), (full, permissions)) in contents.iter().zip(modes) {
        match beside(&full, bytes, permissions.clone()) {
            Ok(temporary) => prepared.files.push(Staged {
                path: path.clone(),
                full,
                temporary,
                permissions,
            }),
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
    /// Reads each file once more, once every temporary file is written, just before the
    /// first move: a file that is now a symbolic link or reached through one, that is no
    /// longer its `expected` bytes, or that cannot be read, removes every temporary file
    /// and stops the write with nothing written.
    fn verify(self, expected: &BTreeMap<String, Vec<u8>>) -> Result<Prepared, WriteFailure> {
        for staged in &self.files {
            if let Err(failure) = no_link(&self.root, &staged.path) {
                self.remove_from(0);
                return Err(failure);
            }
            let failure = match fs::read(&staged.full) {
                Ok(bytes) if bytes == expected[&staged.path] => continue,
                Ok(_) => WriteFailure::Changed {
                    path: staged.path.clone(),
                },
                Err(e) => WriteFailure::NotWritten {
                    path: staged.path.clone(),
                    why: e.to_string(),
                },
            };
            self.remove_from(0);
            return Err(failure);
        }
        Ok(self)
    }

    /// Moves each temporary file into place, in path order. When a move fails, the
    /// temporary files not yet moved are removed and each file already moved is written
    /// back with its `expected` bytes and its own permissions; each that cannot be is
    /// named.
    fn place(self, expected: &BTreeMap<String, Vec<u8>>) -> Result<(), WriteFailure> {
        for (n, staged) in self.files.iter().enumerate() {
            if let Err(e) = fs::rename(&staged.temporary, &staged.full) {
                self.remove_from(n);
                let mut put = Vec::new();
                let mut not_put_back = Vec::new();
                for moved in &self.files[..n] {
                    match put_back(
                        &moved.full,
                        &expected[&moved.path],
                        moved.permissions.clone(),
                    ) {
                        Ok(()) => put.push(moved.path.clone()),
                        Err(e) => not_put_back.push((moved.path.clone(), e.to_string())),
                    }
                }
                return Err(WriteFailure::Moved {
                    path: staged.path.clone(),
                    why: e.to_string(),
                    put_back: put,
                    not_put_back,
                });
            }
        }
        Ok(())
    }

    /// Removes the temporary files from the `n`th on.
    fn remove_from(&self, n: usize) {
        for staged in &self.files[n..] {
            let _ = fs::remove_file(&staged.temporary);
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
    match link_on_the_way(root, path) {
        Some(link) => Err(WriteFailure::Link {
            path: path.to_string(),
            link,
        }),
        None => Ok(path
            .split('/')
            .fold(root.to_path_buf(), |full, part| full.join(part))),
    }
}

/// The first of `path` under `root`, the file or a directory on the way to it from the
/// root, that is a symbolic link, from the root; none when none is.
pub(crate) fn link_on_the_way(root: &Path, path: &str) -> Option<String> {
    let mut full = root.to_path_buf();
    let mut from_root = Vec::new();
    for part in path.split('/') {
        full.push(part);
        from_root.push(part);
        if fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) {
            return Some(from_root.join("/"));
        }
    }
    None
}

/// A new file beside `full`, under a name no file had, created so that an existing name
/// is never followed or replaced, readable and writable by its owner alone; its path and
/// the file open for writing.
fn created(full: &Path) -> io::Result<(PathBuf, File)> {
    let dir = full
        .parent()
        .expect("a file under the root has a directory");
    let name = full
        .file_name()
        .expect("a file under the root has a name")
        .to_string_lossy();
    let mut tried = 0;
    loop {
        let temporary = dir.join(format!("{name}.{TEMPORARY}-{}-{tried}", std::process::id()));
        match sorcerer_leyline_platform::files::create_new_private(&temporary) {
            Ok(file) => return Ok((temporary, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tried + 1 < TRIES => {
                tried += 1;
            }
            Err(e) => return Err(e),
        }
    }
}

/// Writes `bytes` to a new file beside `full` ([`created`]), and gives it `permissions`;
/// its path. The new file is removed when anything after its creation fails.
fn beside(full: &Path, bytes: &[u8], permissions: Permissions) -> io::Result<PathBuf> {
    let (temporary, mut file) = created(full)?;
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
    use sorcerer_leyline_platform::testing;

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
                    // The parts are joined with `/` whatever the system.
                    let rel: Vec<_> = path
                        .strip_prefix(root)
                        .unwrap()
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy().into_owned())
                        .collect();
                    out.insert(rel.join("/"), fs::read_to_string(&path).unwrap());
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
            put_back: Vec::new(),
            not_put_back: vec![("a.py".to_string(), "gone".to_string())],
        };
        assert_eq!(
            failure.message(),
            "leyline: cannot move the new content of b.py into place: denied; these files \
             hold the new content and could not be put back: a.py (gone)"
        );
    }

    #[test]
    fn a_link_is_refused_at_the_file_and_on_the_way() {
        let root = folder(&[("a.py", "f\n")]);
        let outside = folder(&[("b.py", "f\n"), ("pkg/c.py", "f\n")]);
        let test = "a_link_is_refused_at_the_file_and_on_the_way";
        for name in ["b.py", "pkg"] {
            if let Err(e) = testing::link_to(&outside.path().join(name), &root.path().join(name)) {
                testing::not_run(test, &format!("this machine cannot make a link: {e}"));
                return;
            }
        }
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

    #[test]
    fn a_temporary_file_takes_the_files_mode_and_never_an_existing_name() {
        let root = folder(&[("a.py", "f\n")]);
        let full = root.path().join("a.py");
        testing::set_mode(&full, 0o600).unwrap();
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
        assert_eq!(listing(root.path()).len(), 2);
        match testing::mode_of(&full).unwrap() {
            Some(mode) => assert_eq!(mode & 0o7777, 0o600),
            None => testing::cannot_here(
                "a_temporary_file_takes_the_files_mode_and_never_an_existing_name",
                "files have no mode, so the mode taken cannot be checked",
            ),
        }
    }

    #[test]
    fn a_link_put_in_a_files_place_after_it_was_read_is_refused() {
        let root = folder(&[("a.py", "f\n"), ("b.py", "f()\n")]);
        let outside = folder(&[("b.py", "f()\n")]);
        let expected = map(&[("a.py", "f\n"), ("b.py", "f()\n")]);
        let contents = map(&[("a.py", "g\n"), ("b.py", "g()\n")]);
        let prepared = prepare(root.path(), &expected, &contents).unwrap();
        // The second file replaced by a link to a file of the same bytes.
        fs::remove_file(root.path().join("b.py")).unwrap();
        if let Err(e) = testing::link_to(&outside.path().join("b.py"), &root.path().join("b.py")) {
            testing::not_run(
                "a_link_put_in_a_files_place_after_it_was_read_is_refused",
                &format!("this machine cannot make a link: {e}"),
            );
            return;
        }
        let failure = prepared.verify(&expected).err().expect("the write stops");
        assert_eq!(
            failure,
            WriteFailure::Link {
                path: "b.py".to_string(),
                link: "b.py".to_string()
            }
        );
        // Nothing written, no temporary file, the link and what it leads to as they were.
        assert_eq!(listing(root.path()), owned(&[("a.py", "f\n")]));
        assert!(
            fs::symlink_metadata(root.path().join("b.py"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(listing(outside.path()), owned(&[("b.py", "f()\n")]));
    }

    /// The temporary file is readable and writable by its owner alone from the moment it
    /// is made: a file's new content is never readable by others before it has the
    /// file's mode.
    #[test]
    fn a_temporary_file_is_made_for_its_owner_alone() {
        let root = folder(&[("a.py", "f\n")]);
        let full = root.path().join("a.py");
        testing::set_mode(&full, 0o644).unwrap();
        let (temporary, file) = created(&full).unwrap();
        // Read through the file as it is open, whatever name it has.
        let modeless = testing::mode_of(&temporary).unwrap().is_none();
        if let Some(mode) = testing::mode_of(&temporary).unwrap() {
            assert_eq!(mode & 0o7777, 0o600);
        }
        drop(file);
        fs::remove_file(temporary).unwrap();
        // Then it is given the file's own mode before it is moved into place.
        write_all(
            root.path(),
            &map(&[("a.py", "f\n")]),
            &map(&[("a.py", "g\n")]),
        )
        .unwrap();
        if let Some(mode) = testing::mode_of(&full).unwrap() {
            assert_eq!(mode & 0o7777, 0o644);
        }
        if modeless {
            testing::cannot_here(
                "a_temporary_file_is_made_for_its_owner_alone",
                "files have no mode, so the owner's rights cannot be checked",
            );
        }
    }

    #[test]
    fn a_failed_first_move_says_nothing_was_written() {
        let root = folder(&[("a.py", "f\n"), ("b.py", "f()\n")]);
        let expected = map(&[("a.py", "f\n"), ("b.py", "f()\n")]);
        let contents = map(&[("a.py", "g\n"), ("b.py", "g()\n")]);
        let prepared = prepare(root.path(), &expected, &contents).unwrap();
        // A directory, not empty, in place of the first file's name.
        fs::remove_file(root.path().join("a.py")).unwrap();
        fs::create_dir(root.path().join("a.py")).unwrap();
        fs::write(root.path().join("a.py/inside"), "x\n").unwrap();
        let message = prepared.place(&expected).unwrap_err().message();
        assert!(
            message.starts_with("leyline: cannot move the new content of a.py into place: "),
            "{message}"
        );
        assert!(message.ends_with("; nothing written"), "{message}");
        assert_eq!(
            listing(root.path()),
            owned(&[("a.py/inside", "x\n"), ("b.py", "f()\n")])
        );
    }

    #[test]
    fn a_temporary_file_that_cannot_be_written_leaves_none() {
        let root = folder(&[("a.py", "f\n"), ("locked/b.py", "f\n"), ("z.py", "f\n")]);
        let locked = root.path().join("locked");
        if let Err(e) = testing::forbid_writing(&locked) {
            // The one error that says the system cannot; any other is a failure.
            assert_eq!(e.kind(), std::io::ErrorKind::Unsupported, "{e}");
            testing::cannot_here(
                "a_temporary_file_that_cannot_be_written_leaves_none",
                &format!("a folder cannot be closed to writing ({e})"),
            );
            return;
        }
        let expected = map(&[("a.py", "f\n"), ("locked/b.py", "f\n"), ("z.py", "f\n")]);
        let contents = map(&[("a.py", "g\n"), ("locked/b.py", "g\n"), ("z.py", "g\n")]);
        let failure = write_all(root.path(), &expected, &contents);
        testing::allow_writing(&locked).unwrap();
        let Err(WriteFailure::NotWritten { path, .. }) = &failure else {
            panic!("{failure:?}");
        };
        assert_eq!(path, "locked/b.py");
        assert!(
            failure
                .unwrap_err()
                .message()
                .ends_with("; nothing written"),
            "the message says nothing written"
        );
        assert_eq!(
            listing(root.path()),
            owned(&[("a.py", "f\n"), ("locked/b.py", "f\n"), ("z.py", "f\n")])
        );
    }

    #[test]
    fn a_file_changed_after_the_temporary_files_are_written_stops_the_write() {
        let root = folder(&[("a.py", "f\n"), ("b.py", "f()\n")]);
        let expected = map(&[("a.py", "f\n"), ("b.py", "f()\n")]);
        let contents = map(&[("a.py", "g\n"), ("b.py", "g()\n")]);
        let prepared = prepare(root.path(), &expected, &contents).unwrap();
        // A save to the first file once every temporary file exists.
        fs::write(root.path().join("a.py"), "f\nsaved\n").unwrap();
        let failure = prepared.verify(&expected).err().expect("the write stops");
        assert_eq!(
            failure,
            WriteFailure::Changed {
                path: "a.py".to_string()
            }
        );
        // Nothing written, no temporary file, and the save as it was made.
        assert_eq!(
            listing(root.path()),
            owned(&[("a.py", "f\nsaved\n"), ("b.py", "f()\n")])
        );
    }

    #[test]
    fn a_put_back_that_fails_names_the_file() {
        let root = folder(&[("a.py", "f\n"), ("b.py", "f()\n")]);
        let expected = map(&[("a.py", "f\n"), ("b.py", "f()\n")]);
        let permissions = fs::metadata(root.path().join("a.py"))
            .unwrap()
            .permissions();
        // The new contents, staged under names of the test's own.
        fs::write(root.path().join("a.py.staged"), "g\n").unwrap();
        fs::write(root.path().join("b.py.staged"), "g()\n").unwrap();
        let prepared = Prepared {
            root: root.path().to_path_buf(),
            files: ["a.py", "b.py"]
                .map(|path| Staged {
                    path: path.to_string(),
                    full: root.path().join(path),
                    temporary: root.path().join(format!("{path}.staged")),
                    permissions: permissions.clone(),
                })
                .into(),
        };
        // Every name the put-back of the first file could take, already taken.
        for n in 0..TRIES {
            let name = format!("a.py.{TEMPORARY}-{}-{n}", std::process::id());
            fs::write(root.path().join(name), "taken\n").unwrap();
        }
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
        assert_eq!(
            not_put_back
                .iter()
                .map(|(p, _)| p.as_str())
                .collect::<Vec<_>>(),
            ["a.py"]
        );
        let message = failure.message();
        assert!(
            message.contains("could not be put back: a.py ("),
            "{message}"
        );
        assert_eq!(fs::read_to_string(root.path().join("a.py")).unwrap(), "g\n");
        assert!(!root.path().join("b.py.staged").exists());
    }
}
