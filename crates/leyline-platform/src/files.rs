//! Files: making new ones, opening one without following a link, finding programs, and
//! names made from bytes.

use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};

/// A new file at `path`, open for writing, that its owner alone may read and write.
/// It fails with `AlreadyExists` when anything is at `path`, a link included, so an
/// existing file is never followed or replaced.
///
/// On Unix the file has mode `0600`. On Windows it has no more rights than its folder
/// gives.
///
/// Example: `create_new_private(&dir.join("a.py.tmp"))` makes the file once; a second
/// call fails.
pub fn create_new_private(path: &Path) -> io::Result<File> {
    create_new(path, 0o600)
}

/// A new file at `path`, open for writing, readable by all and not a program. It fails
/// with `AlreadyExists` when anything is at `path`, a link included.
///
/// On Unix the file has mode `0644`, less what the process's umask takes away. On
/// Windows it has the rights its folder gives.
///
/// Example: `create_new_plain(&dir.join("a.py"))` makes the file once; a second call
/// fails.
pub fn create_new_plain(path: &Path) -> io::Result<File> {
    create_new(path, 0o644)
}

#[cfg(unix)]
fn create_new(path: &Path, mode: u32) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    options.mode(mode);
    options.open(path)
}

#[cfg(windows)]
fn create_new(path: &Path, _mode: u32) -> io::Result<File> {
    OpenOptions::new().write(true).create_new(true).open(path)
}

/// `path` open for reading, refused when its last component is a link: a link is never
/// read through. [`refused_link`] says whether an error is that refusal.
///
/// On Unix the open is made with `O_NOFOLLOW`, and the system refuses a link.
///
/// On Windows the last component is first opened itself, never what it leads to. It is
/// refused when it is a link: a reparse point that stands for another name, that is a
/// symbolic link or a junction. When it is no reparse point at all, that handle is the
/// answer. Another reparse point (a cloud-storage placeholder, a deduplicated file)
/// cannot be read through that first handle, so the path is opened again in the ordinary
/// way, and the second handle is the answer only when it is the same file as the first
/// (same volume, same file index); if it is another file, a link was put there in
/// between, and it is refused. No test can make such a file on the machines at hand, so
/// this last step rests on reading.
///
/// Example: with `link.txt` a link to `real.txt`, `open_no_link(&dir.join("link.txt"))`
/// is an error for which `refused_link` is true.
pub fn open_no_link(path: &Path) -> io::Result<File> {
    open_no_link_here(path)
}

/// Whether `e`, from [`open_no_link`], is its refusal of a link.
///
/// On Unix that is the system's `ELOOP`. On Windows it is the error `open_no_link`
/// makes when what it opened is a symbolic link or a junction.
///
/// Example: `refused_link(&open_no_link(&link).unwrap_err())` is true; for a missing
/// file it is false.
pub fn refused_link(e: &io::Error) -> bool {
    refused_link_here(e)
}

#[cfg(unix)]
fn open_no_link_here(path: &Path) -> io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut options = OpenOptions::new();
    options.read(true);
    options.custom_flags(libc::O_NOFOLLOW);
    options.open(path)
}

#[cfg(unix)]
fn refused_link_here(e: &io::Error) -> bool {
    e.raw_os_error() == Some(libc::ELOOP)
}

#[cfg(windows)]
fn open_no_link_here(path: &Path) -> io::Result<File> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    // `FILE_FLAG_OPEN_REPARSE_POINT` of the Windows header `WinBase.h`: open a link
    // itself, not what it leads to.
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    // `FILE_ATTRIBUTE_REPARSE_POINT` of the Windows header `winnt.h`.
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
    let itself = OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let meta = itself.metadata()?;
    // On Windows std answers `is_symlink` for a reparse point that stands for another
    // name (a symbolic link, a junction), and not for other kinds.
    if meta.file_type().is_symlink() {
        return Err(io::Error::other(RefusedLink));
    }
    if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
        return Ok(itself);
    }
    // A reparse point that is no link: its content is read through an ordinary open.
    let again = OpenOptions::new().read(true).open(path)?;
    let first = same_file::Handle::from_file(itself)?;
    let second = same_file::Handle::from_file(again.try_clone()?)?;
    if first != second {
        return Err(io::Error::other(RefusedLink));
    }
    Ok(again)
}

#[cfg(windows)]
fn refused_link_here(e: &io::Error) -> bool {
    e.get_ref().is_some_and(|inner| inner.is::<RefusedLink>())
}

/// The error [`open_no_link`] makes on Windows when the file is a symbolic link or a
/// junction, or became another file between its two opens.
#[cfg(windows)]
#[derive(Debug)]
struct RefusedLink;

#[cfg(windows)]
impl std::fmt::Display for RefusedLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the file is a link, which is not read through")
    }
}

#[cfg(windows)]
impl std::error::Error for RefusedLink {}

/// Whether `path` is a program this process could run.
///
/// On Unix: a regular file (a link to one counts) with an executable bit. On Windows: a
/// regular file whose name ends in one of the extensions of `PATHEXT`, in any case
/// (`.COM;.EXE;.BAT;.CMD` when it is unset or empty).
///
/// Example: `is_executable(Path::new("/bin/sh"))` is true on Unix;
/// `is_executable(Path::new(r"C:\Windows\System32\cmd.exe"))` is true on Windows.
pub fn is_executable(path: &Path) -> bool {
    is_executable_here(path)
}

/// The file `dir` holds for the program `name`, when it is one [`is_executable`] would
/// run; `None` otherwise.
///
/// On Unix that is `dir/name`. On Windows a `name` that already ends in one of the
/// extensions of `PATHEXT` (in any case) and exists is answered as it is; otherwise
/// `name` with each extension of `PATHEXT` added, in its order, and the first that is a
/// regular file wins (`.COM;.EXE;.BAT;.CMD` when `PATHEXT` is unset or empty).
///
/// Example: for a folder holding `x.exe` and `x.cmd`, `program_on(dir, "x")` on Windows
/// is `dir\x.EXE` under the default `PATHEXT`; on Unix, with an executable `x`, it is
/// `dir/x`.
pub fn program_on(dir: &Path, name: &str) -> Option<PathBuf> {
    program_on_here(dir, name)
}

#[cfg(unix)]
fn is_executable_here(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(unix)]
fn program_on_here(dir: &Path, name: &str) -> Option<PathBuf> {
    let candidate = dir.join(name);
    is_executable(&candidate).then_some(candidate)
}

#[cfg(windows)]
fn is_executable_here(path: &Path) -> bool {
    is_program_under(path, &path_extensions())
}

#[cfg(windows)]
fn program_on_here(dir: &Path, name: &str) -> Option<PathBuf> {
    program_in(dir, name, &path_extensions())
}

/// The extensions of this process's `PATHEXT`.
#[cfg(windows)]
fn path_extensions() -> Vec<String> {
    extensions_of(std::env::var_os("PATHEXT").as_deref())
}

/// What Windows takes for `PATHEXT` when it is unset.
#[cfg(any(windows, test))]
const DEFAULT_PATHEXT: [&str; 4] = [".COM", ".EXE", ".BAT", ".CMD"];

/// The extensions a `PATHEXT` value lists, in its order; [`DEFAULT_PATHEXT`] when it is
/// unset or lists none.
#[cfg(any(windows, test))]
fn extensions_of(value: Option<&OsStr>) -> Vec<String> {
    let listed: Vec<String> = value
        .map(|v| {
            v.to_string_lossy()
                .split(';')
                .map(str::trim)
                .filter(|e| !e.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    if listed.is_empty() {
        DEFAULT_PATHEXT.iter().map(|e| e.to_string()).collect()
    } else {
        listed
    }
}

/// Whether `name` ends in one of `extensions`, in any case.
#[cfg(any(windows, test))]
fn ends_in_one_of(name: &OsStr, extensions: &[String]) -> bool {
    let name = name.to_string_lossy().to_ascii_lowercase();
    extensions
        .iter()
        .any(|e| name.ends_with(&e.to_ascii_lowercase()))
}

/// Windows' rule for a program: a regular file whose name ends in one of `extensions`.
#[cfg(any(windows, test))]
fn is_program_under(path: &Path, extensions: &[String]) -> bool {
    path.is_file()
        && path
            .file_name()
            .is_some_and(|n| ends_in_one_of(n, extensions))
}

/// Windows' rule for finding the program `name` in `dir` under `extensions`, as
/// [`program_on`] says.
#[cfg(any(windows, test))]
fn program_in(dir: &Path, name: &str, extensions: &[String]) -> Option<PathBuf> {
    if ends_in_one_of(OsStr::new(name), extensions) {
        let as_given = dir.join(name);
        if as_given.is_file() {
            return Some(as_given);
        }
    }
    extensions
        .iter()
        .map(|e| dir.join(format!("{name}{e}")))
        .find(|candidate| candidate.is_file())
}

/// `bytes` as a name the system can give a file, or `None` when it cannot.
///
/// On Unix any bytes are a name. On Windows only UTF-8 is taken.
///
/// Example: `os_str_of(b"a\xff")` is `Some` on Unix and `None` on Windows;
/// `os_str_of(b"a.py")` is `Some("a.py")` on both.
pub fn os_str_of(bytes: &[u8]) -> Option<&OsStr> {
    os_str_of_here(bytes)
}

#[cfg(unix)]
fn os_str_of_here(bytes: &[u8]) -> Option<&OsStr> {
    use std::os::unix::ffi::OsStrExt;
    Some(OsStr::from_bytes(bytes))
}

#[cfg(windows)]
fn os_str_of_here(bytes: &[u8]) -> Option<&OsStr> {
    std::str::from_utf8(bytes).ok().map(OsStr::new)
}

/// Puts at `at` a way to run the helper program `target` by the name `at` gives; the
/// path made.
///
/// On Unix `at` is made a symbolic link to `target`, and `at` is answered. On Windows
/// this is not done yet: it answers an error of kind `Unsupported`.
///
/// Example: `link_helper(Path::new("/usr/bin/node"), &bin.join("node"))` is
/// `Ok(bin/node)` on Unix.
pub fn link_helper(target: &Path, at: &Path) -> io::Result<PathBuf> {
    link_helper_here(target, at)
}

#[cfg(unix)]
fn link_helper_here(target: &Path, at: &Path) -> io::Result<PathBuf> {
    std::os::unix::fs::symlink(target, at)?;
    Ok(at.to_path_buf())
}

#[cfg(windows)]
fn link_helper_here(_target: &Path, _at: &Path) -> io::Result<PathBuf> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "linking a helper is not done on this system yet",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{link_to, not_run};
    use std::ffi::OsStr;
    use std::io::Read;

    #[test]
    fn a_private_file_is_made_once() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("a");
        let mut file = create_new_private(&path).unwrap();
        std::io::Write::write_all(&mut file, b"x").unwrap();
        drop(file);
        let again = create_new_private(&path).unwrap_err();
        assert_eq!(again.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read(&path).unwrap(), b"x");
    }

    #[test]
    fn a_plain_file_is_made_once() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("a");
        drop(create_new_plain(&path).unwrap());
        let again = create_new_plain(&path).unwrap_err();
        assert_eq!(again.kind(), std::io::ErrorKind::AlreadyExists);
    }

    #[cfg(unix)]
    #[test]
    fn a_private_file_is_its_owners_alone_and_a_plain_one_is_not_a_program() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::TempDir::new().unwrap();
        let private = create_new_private(&dir.path().join("a")).unwrap();
        assert_eq!(
            private.metadata().unwrap().permissions().mode() & 0o7777,
            0o600
        );
        let plain = create_new_plain(&dir.path().join("b")).unwrap();
        let mode = plain.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o600, 0o600);
        assert_eq!(mode & 0o111, 0);
    }

    #[test]
    fn a_file_is_read_and_a_link_to_one_is_refused() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("real.txt");
        std::fs::write(&real, "hi").unwrap();
        let mut text = String::new();
        open_no_link(&real)
            .unwrap()
            .read_to_string(&mut text)
            .unwrap();
        assert_eq!(text, "hi");
        let link = dir.path().join("link.txt");
        if let Err(e) = link_to(&real, &link) {
            not_run(
                "a_file_is_read_and_a_link_to_one_is_refused",
                &format!("cannot make a link: {e}"),
            );
            return;
        }
        let refused = open_no_link(&link).unwrap_err();
        assert!(refused_link(&refused), "{refused:?}");
        let other = open_no_link(&dir.path().join("missing")).unwrap_err();
        assert!(!refused_link(&other), "{other:?}");
    }

    #[cfg(unix)]
    #[test]
    fn a_program_is_a_file_with_an_executable_bit() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::TempDir::new().unwrap();
        let mode = |name: &str, mode: u32| {
            let path = dir.path().join(name);
            std::fs::write(&path, "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
            path
        };
        let x = mode("x", 0o755);
        let y = mode("y", 0o644);
        assert!(is_executable(&x));
        assert!(!is_executable(&y));
        assert!(!is_executable(dir.path()));
        assert_eq!(program_on(dir.path(), "x"), Some(x));
        assert_eq!(program_on(dir.path(), "y"), None);
        assert_eq!(program_on(dir.path(), "z"), None);
    }

    #[cfg(windows)]
    #[test]
    fn a_program_is_a_file_with_an_extension_of_pathext() {
        let dir = tempfile::TempDir::new().unwrap();
        for name in ["x", "x.exe", "x.cmd"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        assert!(is_executable(&dir.path().join("x.exe")));
        assert!(!is_executable(&dir.path().join("x")));
        let found = program_on(dir.path(), "x").expect("x.exe or x.cmd");
        assert!(is_executable(&found), "{}", found.display());
        assert_eq!(found.file_stem(), Some(OsStr::new("x")));
        assert_eq!(program_on(dir.path(), "z"), None);
    }

    /// Review focus 1: with `x.exe` and `x.cmd` both there, the first extension in
    /// `PATHEXT`'s order is the program, as the system would run it.
    #[test]
    fn under_a_given_pathext_the_first_extension_in_its_order_wins() {
        let dir = tempfile::TempDir::new().unwrap();
        for name in ["x", "x.exe", "x.cmd"] {
            std::fs::write(dir.path().join(name), "").unwrap();
        }
        std::fs::create_dir(dir.path().join("d.exe")).unwrap();
        let exts = |value: &str| extensions_of(Some(OsStr::new(value)));
        let found = |name: &str, value: &str| program_in(dir.path(), name, &exts(value));
        assert_eq!(found("x", ".exe;.cmd"), Some(dir.path().join("x.exe")));
        assert_eq!(found("x", ".cmd;.exe"), Some(dir.path().join("x.cmd")));
        // A name that already ends in one of the extensions, in any case, is the file.
        assert_eq!(found("x.cmd", ".exe;.cmd"), Some(dir.path().join("x.cmd")));
        assert_eq!(found("x.cmd", ".EXE;.CMD"), Some(dir.path().join("x.cmd")));
        // `x` itself has no extension of the list; a directory is not a program.
        assert_eq!(found("x", ".bat"), None);
        assert_eq!(found("d", ".exe"), None);
        assert_eq!(found("z", ".exe;.cmd"), None);
        let program =
            |name: &str, value: &str| is_program_under(&dir.path().join(name), &exts(value));
        assert!(program("x.cmd", ".EXE;.CMD"));
        assert!(!program("x", ".EXE;.CMD"));
        assert!(!program("x.exe", ".CMD"));
        assert!(!program("d.exe", ".EXE"));
    }

    #[test]
    fn pathext_unset_or_empty_is_the_systems_default() {
        let default = [".COM", ".EXE", ".BAT", ".CMD"];
        assert_eq!(extensions_of(None), default);
        assert_eq!(extensions_of(Some(OsStr::new(""))), default);
        assert_eq!(
            extensions_of(Some(OsStr::new(".EXE;;.PY;"))),
            [".EXE", ".PY"]
        );
    }

    #[test]
    fn bytes_not_utf8_are_a_name_only_where_names_are_bytes() {
        assert_eq!(os_str_of(b"a"), Some(OsStr::new("a")));
        assert_eq!(os_str_of(b"a\xff").is_some(), cfg!(unix));
    }

    #[test]
    fn a_helper_is_linked_where_links_can_be_made() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("helper");
        std::fs::write(&real, "x").unwrap();
        let at = dir.path().join("bin-helper");
        match link_helper(&real, &at) {
            Ok(made) => {
                assert_eq!(made, at);
                assert_eq!(std::fs::read_to_string(&made).unwrap(), "x");
            }
            Err(e) => assert_eq!(e.kind(), std::io::ErrorKind::Unsupported, "{e}"),
        }
    }
}
