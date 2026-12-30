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

/// Makes the folder `dir`, for its owner alone. The one it goes in must be there. It fails
/// with `AlreadyExists` when anything is at `dir`.
///
/// On Unix it has mode `0700`. On Windows it has the rights that the folder it is in gives.
///
/// Example: `create_private_directory(&data.join("leyline"))`.
pub fn create_private_directory(dir: &Path) -> io::Result<()> {
    create_directory_here(dir)
}

#[cfg(unix)]
fn create_directory_here(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).create(dir)
}

#[cfg(windows)]
fn create_directory_here(dir: &Path) -> io::Result<()> {
    std::fs::create_dir(dir)
}

/// What a file or a folder keeps when it is renamed or moved on its disk, and what no copy of
/// it has: its number there, and when it was made. `None` where the system does not say both.
///
/// The disk is not part of it, as a disk can get another number each time it is put in. A
/// copy of a whole disk has the same numbers and times as the first.
///
/// On Unix it is the inode and the time of birth, on Windows the file's index and the time of
/// creation.
///
/// Example: after `rename(a, b)`, `identity_of(b)` is what `identity_of(a)` was; after
/// `cp -R b c`, that of `c` is another.
pub fn identity_of(path: &Path) -> Option<u128> {
    let (number, made) = number_and_birth(path)?;
    (number != 0 && made != 0).then(|| u128::from(number) << 64 | u128::from(made))
}

#[cfg(unix)]
fn number_and_birth(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).ok()?;
    let made = meta.created().ok()?;
    let made = made.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some((meta.ino(), u64::try_from(made.as_nanos()).ok()?))
}

#[cfg(windows)]
fn number_and_birth(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, GetFileInformationByHandle,
    };
    // No right is asked for, so one that another program holds is told too. The flag is what
    // opens a folder.
    let mut options = OpenOptions::new();
    options.access_mode(0);
    options.custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    let file = options.open(path).ok()?;
    let mut told = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open until `file` is dropped, and `told` is what the call fills.
    let is_told = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut told) } != 0;
    let whole = |high: u32, low: u32| u64::from(high) << 32 | u64::from(low);
    let made = told.ftCreationTime;
    is_told.then(|| {
        (
            whole(told.nFileIndexHigh, told.nFileIndexLow),
            whole(made.dwHighDateTime, made.dwLowDateTime),
        )
    })
}

/// Has the names in `dir` on the disk when it returns, so that a file made or renamed there
/// keeps its name when the power fails.
///
/// On Windows it does nothing: a directory is flushed there only by a program with an
/// administrator's rights, and the file system keeps a log of its names itself.
pub fn sync_directory(dir: &Path) -> io::Result<()> {
    sync_names(dir)
}

#[cfg(unix)]
fn sync_names(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

#[cfg(windows)]
fn sync_names(_dir: &Path) -> io::Result<()> {
    Ok(())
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

/// Whether `e`, from opening or reading a file, says that another program holds the file
/// so that it cannot be read now; it may be read once that program lets it go.
///
/// On Windows that is the system's `ERROR_SHARING_VIOLATION` (32), the file open in a
/// program that shares it with no reader, as some editors save, and
/// `ERROR_LOCK_VIOLATION` (33), a part of the file locked. Both are matched by their
/// numbers: std's table of error kinds gives them none of their own. On Unix a program's
/// open file or its lock stops no reader, so no error means this: always false.
///
/// Example: with the file open in a program that shares it with no one, the error of
/// `open_no_link` on it is held on Windows; `held_by_another_program` of a missing
/// file's error is false everywhere.
pub fn held_by_another_program(e: &io::Error) -> bool {
    held_here(e)
}

#[cfg(unix)]
fn held_here(_: &io::Error) -> bool {
    false
}

#[cfg(windows)]
fn held_here(e: &io::Error) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
    e.raw_os_error().is_some_and(|code| {
        [ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION].contains(&(code as u32))
    })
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
/// extensions of `PATHEXT` (in any case) and exists is the file; otherwise `name` with
/// each extension of `PATHEXT` added, in its order, and the first that is a regular file
/// wins (`.COM;.EXE;.BAT;.CMD` when `PATHEXT` is unset or empty). The answer is `dir` as
/// given, joined with the file's name as the folder holds it (`x.exe` for a file written
/// so, whatever the case of `PATHEXT` or of `name`); when the folder cannot be listed, or
/// holds no such name, it is the name as built.
///
/// Example: for a folder holding `x.exe` and `x.cmd`, `program_on(dir, "x")` on Windows
/// is `dir\x.exe` under the default `PATHEXT`; on Unix, with an executable `x`, it is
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
    let as_given = ends_in_one_of(OsStr::new(name), extensions).then(|| name.to_string());
    let file = as_given
        .into_iter()
        .chain(extensions.iter().map(|e| format!("{name}{e}")))
        .find(|file| dir.join(file).is_file())?;
    Some(as_the_folder_spells(dir, &file))
}

/// `dir` joined with the entry of `dir` whose name is `file` without regard to case, as
/// the folder spells it: `file` itself when the folder holds it so, else the first entry
/// equal to it in any case; `dir` joined with `file` when there is none, or the folder
/// cannot be listed.
#[cfg(any(windows, test))]
fn as_the_folder_spells(dir: &Path, file: &str) -> PathBuf {
    let folded = file.to_lowercase();
    let mut other_case = None;
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let held = entry.file_name();
        if held == OsStr::new(file) {
            return dir.join(file);
        }
        if other_case.is_none() && held.to_str().is_some_and(|h| h.to_lowercase() == folded) {
            other_case = Some(held);
        }
    }
    dir.join(other_case.as_deref().unwrap_or(OsStr::new(file)))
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

/// Whether this system keeps a file or folder called `name` (one part of a path) under
/// that very name: a name it would write under another name, or that it would take for a
/// device, is not kept. A name the file system refuses outright is not judged here: the
/// write says so.
///
/// On Unix it is always `true`. On Windows it is `false` for a name that ends in a dot or
/// a space (Windows drops them), that holds a `:` (Windows writes to a stream of the file
/// named before it), or whose part before its first dot, without the spaces at its end,
/// is a reserved device name in any letter case: `CON`, `PRN`, `AUX`, `NUL`, `COM0` to
/// `COM9`, `LPT0` to `LPT9`, and `COM` or `LPT` with a superscript one, two or three (the
/// list of Microsoft's "Naming Files, Paths, and Namespaces"). A name that is not text is
/// not kept there either.
///
/// Example: `keeps_name(OsStr::new("con.py"))` is `true` on Unix and `false` on Windows;
/// `keeps_name(OsStr::new("a.py"))` is `true` on both.
pub fn keeps_name(name: &OsStr) -> bool {
    keeps_name_here(name)
}

#[cfg(unix)]
fn keeps_name_here(_name: &OsStr) -> bool {
    true
}

#[cfg(windows)]
fn keeps_name_here(name: &OsStr) -> bool {
    name.to_str().is_some_and(windows_keeps_name)
}

/// The rule of [`keeps_name`] on Windows, as plain text logic, so that it is tested on
/// every system.
#[cfg(any(windows, test))]
fn windows_keeps_name(name: &str) -> bool {
    const DEVICES: [&str; 30] = [
        "CON",
        "PRN",
        "AUX",
        "NUL",
        "COM0",
        "COM1",
        "COM2",
        "COM3",
        "COM4",
        "COM5",
        "COM6",
        "COM7",
        "COM8",
        "COM9",
        "COM\u{b9}",
        "COM\u{b2}",
        "COM\u{b3}",
        "LPT0",
        "LPT1",
        "LPT2",
        "LPT3",
        "LPT4",
        "LPT5",
        "LPT6",
        "LPT7",
        "LPT8",
        "LPT9",
        "LPT\u{b9}",
        "LPT\u{b2}",
        "LPT\u{b3}",
    ];
    if name.ends_with('.') || name.ends_with(' ') || name.contains(':') {
        return false;
    }
    let base = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    !DEVICES
        .iter()
        .any(|device| device.eq_ignore_ascii_case(base))
}

/// Puts at `at` a way to run the helper program `target` by the name `at` gives, and
/// answers the path of what it made. `target` is named as given: give an absolute path.
/// It fails when anything is at that path already.
///
/// On Unix `at` is made a symbolic link to `target`, and `at` is answered. On Windows an
/// ordinary user may not make a symbolic link, and a hard link cannot reach another drive,
/// so it always writes a command file `at.cmd` (the name `at` with `.cmd` added), which
/// runs `target` by its full path with every argument it was given and ends with its exit
/// code; `at.cmd` is answered. A program that looks for the helper's bare name with the
/// extensions of `PATHEXT`, as `cmd.exe` and [`program_on`] do, finds it there. The file
/// is read by `cmd.exe` in the console's code page, so a `target` whose path is not ASCII
/// is refused with an error of kind `InvalidInput` that says so. Known limits of the
/// command file: under a `cmd.exe` with delayed expansion turned on, an `!` in the
/// helper's path is read as the start of a variable; when the tree the helper is run in
/// is on a network path (`\\server\share`), `cmd.exe` cannot take it as its current folder
/// and runs in the Windows folder instead; and when the write fails part way, the part
/// written is left at `at.cmd`.
///
/// Example: `link_helper(Path::new("/usr/bin/node"), &bin.join("node"))` is
/// `Ok(bin/node)` on Unix; `link_helper(Path::new(r"C:\node\node.exe"), &bin.join("node"))`
/// is `Ok(bin\node.cmd)` on Windows.
pub fn link_helper(target: &Path, at: &Path) -> io::Result<PathBuf> {
    link_helper_here(target, at)
}

#[cfg(unix)]
fn link_helper_here(target: &Path, at: &Path) -> io::Result<PathBuf> {
    std::os::unix::fs::symlink(target, at)?;
    Ok(at.to_path_buf())
}

#[cfg(windows)]
fn link_helper_here(target: &Path, at: &Path) -> io::Result<PathBuf> {
    use std::io::Write;
    let text = helper_command_file(target)?;
    let mut name = at.as_os_str().to_owned();
    name.push(".cmd");
    let made = PathBuf::from(name);
    create_new_plain(&made)?.write_all(text.as_bytes())?;
    Ok(made)
}

/// The text of the command file [`link_helper`] writes on Windows for `target`: one line,
/// `@"<target>" %*`, ended by `\r\n`, each `%` of the path written `%%` so that `cmd.exe`
/// reads it as itself. An error of kind `InvalidInput` when the path is not ASCII, or holds
/// what no path of Windows holds and the line could not keep (`"`, a line break).
#[cfg(any(windows, test))]
fn helper_command_file(target: &Path) -> io::Result<String> {
    let refused = |why: &str| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "a command file cannot name the helper {}: {why}",
                target.display()
            ),
        )
    };
    let path = target
        .to_str()
        .filter(|p| p.is_ascii())
        .ok_or_else(|| refused("its path is not ASCII"))?;
    if path.contains(['"', '\r', '\n']) {
        return Err(refused("its path holds a quote or a line break"));
    }
    Ok(format!("@\"{}\" %*\r\n", path.replace('%', "%%")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{link_to, not_run};
    use std::ffi::OsStr;
    use std::io::Read;

    #[test]
    fn a_directory_is_synced() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("made"), "").unwrap();
        sync_directory(dir.path()).unwrap();
    }

    #[test]
    fn a_moved_folder_keeps_its_identity_and_a_new_one_has_another() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        std::fs::create_dir(&a).unwrap();
        let Some(identity) = identity_of(&a) else {
            let test = "a_moved_folder_keeps_its_identity_and_a_new_one_has_another";
            return not_run(test, "the file system does not say when a folder was made");
        };
        std::fs::write(a.join("inside"), "").unwrap();
        std::fs::rename(&a, &b).unwrap();
        assert_eq!(identity_of(&b), Some(identity));
        std::fs::create_dir(&a).unwrap();
        assert_ne!(identity_of(&a), Some(identity));
        assert_eq!(identity_of(&dir.path().join("none")), None);
    }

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
        // Named as the folder holds it, whatever the case of `PATHEXT`.
        assert!(
            found == dir.path().join("x.exe") || found == dir.path().join("x.cmd"),
            "{}",
            found.display()
        );
        assert_eq!(
            program_on(dir.path(), "X.CMD"),
            Some(dir.path().join("x.cmd"))
        );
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
    fn a_helper_is_put_where_its_bare_name_finds_it() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir
            .path()
            .join(format!("helper{}", std::env::consts::EXE_SUFFIX));
        std::fs::write(&real, "x").unwrap();
        crate::testing::set_mode(&real, 0o755).unwrap();
        let bin = dir.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let made = link_helper(&real, &bin.join("node")).unwrap();
        assert_eq!(made.parent(), Some(bin.as_path()));
        assert_eq!(program_on(&bin, "node"), Some(made.clone()));
        if std::fs::symlink_metadata(&made)
            .unwrap()
            .file_type()
            .is_symlink()
        {
            assert_eq!(std::fs::read_link(&made).unwrap(), real);
        } else {
            assert_eq!(
                std::fs::read_to_string(&made).unwrap(),
                helper_command_file(&real).unwrap()
            );
        }
        // Nothing already there is replaced.
        assert!(link_helper(&real, &bin.join("node")).is_err());
    }

    #[test]
    fn a_helpers_command_file_runs_it_by_its_full_path_with_every_argument() {
        assert_eq!(
            helper_command_file(Path::new(r"C:\Program Files\nodejs\node.exe")).unwrap(),
            "@\"C:\\Program Files\\nodejs\\node.exe\" %*\r\n"
        );
        // `cmd.exe` reads `%%` as `%`.
        assert_eq!(
            helper_command_file(Path::new(r"D:\a%b%\node.exe")).unwrap(),
            "@\"D:\\a%%b%%\\node.exe\" %*\r\n"
        );
        for refused in [r"C:\données\node.exe", "C:\\a\"b\\node.exe", "C:\\a\nb"] {
            let e = helper_command_file(Path::new(refused)).unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput, "{refused}: {e}");
            assert!(
                e.to_string()
                    .starts_with("a command file cannot name the helper"),
                "{e}"
            );
        }
    }

    #[test]
    fn a_program_found_is_named_as_its_folder_spells_it() {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("indexer.exe"), "").unwrap();
        // The folder's spelling, with the folder as given; the name as built when the
        // folder holds no such name or cannot be listed.
        assert_eq!(
            as_the_folder_spells(dir.path(), "indexer.EXE"),
            dir.path().join("indexer.exe")
        );
        assert_eq!(
            as_the_folder_spells(dir.path(), "indexer.exe"),
            dir.path().join("indexer.exe")
        );
        assert_eq!(
            as_the_folder_spells(dir.path(), "node.EXE"),
            dir.path().join("node.EXE")
        );
        let missing = dir.path().join("missing");
        assert_eq!(
            as_the_folder_spells(&missing, "x.EXE"),
            missing.join("x.EXE")
        );
    }

    #[test]
    fn windows_keeps_a_name_unless_it_would_write_another_or_a_device() {
        let kept = [
            "a.py",
            "con2.py",
            "console.py",
            "nul_check.py",
            "com10",
            "lpt",
            "a.b.c",
            ".hidden",
            "aux_",
            "x con",
            "com\u{b9}x",
        ];
        for name in kept {
            assert!(windows_keeps_name(name), "{name:?}");
        }
        let not_kept = [
            "a.",
            "a ",
            "a. ",
            "..",
            "a:b",
            ":",
            "a.py:stream",
            "con",
            "CON",
            "Con.py",
            "nul.tar.gz",
            "aux .py",
            "prn",
            "com1",
            "COM9.txt",
            "lpt0",
            "Lpt5.md",
            "com\u{b9}",
            "LPT\u{b3}.py",
            "com0",
        ];
        for name in not_kept {
            assert!(!windows_keeps_name(name), "{name:?}");
        }
    }

    #[test]
    fn a_name_is_kept_as_given_unless_this_system_would_change_it() {
        assert!(keeps_name(OsStr::new("a.py")));
        for name in ["con.py", "a.", "a ", "a:b", "LPT1"] {
            // Unix keeps every name; Windows keeps none of these.
            assert_eq!(keeps_name(OsStr::new(name)), cfg!(unix), "{name:?}");
        }
    }

    /// A file open in a program that shares it with no one: where the system then refuses
    /// to open it, the refusal is said to be the other program's hold. A missing file's
    /// error never is.
    #[test]
    fn a_file_held_by_another_program_is_said_to_be() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.py");
        let mut options = OpenOptions::new();
        options.write(true).create(true).truncate(true);
        // Shared with no one, as the stand-in's `save_holding` opens it.
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut options, 0);
        let saving = options.open(&path).unwrap();
        // Windows refuses a file another program holds unshared; Unix shares every file.
        let opened = open_no_link(&path);
        assert_eq!(
            opened.is_err(),
            cfg!(windows),
            "{:?}",
            opened.as_ref().err()
        );
        if let Err(e) = opened {
            assert!(held_by_another_program(&e), "{e}");
        }
        drop(saving);
        assert!(open_no_link(&path).is_ok());
        let missing = open_no_link(&dir.path().join("none")).unwrap_err();
        assert!(!held_by_another_program(&missing));
    }
}
