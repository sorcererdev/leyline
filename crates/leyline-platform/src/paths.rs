//! Paths as each system wants them.

use std::io;
use std::path::{Path, PathBuf};

/// The absolute path with every link and `..` resolved, as the system's own tools write it.
///
/// On Unix this is the standard `canonicalize`. On Windows the standard one answers
/// `\\?\C:\Users\x`, which most programs do not accept; this answers `C:\Users\x`,
/// unless the path cannot be written without that prefix: one longer than 260
/// characters, one with a part that is a reserved name such as `con` or that ends in a dot
/// or a space, or one on a network share. Those keep the prefix, as the `dunce` crate it
/// uses keeps it.
///
/// Example: in a directory reached through the link `/tmp`, `canonical(Path::new("/tmp/x"))`
/// on macOS is `/private/tmp/x`.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    dunce::canonicalize(path)
}

/// Sets a directory's time of last change to `time`, for tests that make a folder look
/// old.
///
/// On Unix the directory is opened for reading and its time set through that handle. On
/// Windows a directory opens only with the backup-semantics flag, and setting a time needs
/// the right to write its attributes: it is opened with both.
///
/// Example: `set_directory_modified(&root.join("src"), UNIX_EPOCH + one_day)`.
pub fn set_directory_modified(dir: &Path, time: std::time::SystemTime) -> io::Result<()> {
    open_directory_for_times(dir)?.set_modified(time)
}

#[cfg(unix)]
fn open_directory_for_times(dir: &Path) -> io::Result<std::fs::File> {
    std::fs::File::open(dir)
}

#[cfg(windows)]
fn open_directory_for_times(dir: &Path) -> io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    // `FILE_WRITE_ATTRIBUTES` of the Windows header `winnt.h`.
    const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
    // `FILE_FLAG_BACKUP_SEMANTICS` of the Windows header `WinBase.h`.
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    std::fs::OpenOptions::new()
        .access_mode(FILE_WRITE_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_with_dotdot_is_resolved() {
        let dir = tempfile::TempDir::new().unwrap();
        // Through `canonical`, not std's: on Windows std's answer has the `\\?\` prefix.
        let real = canonical(dir.path()).unwrap();
        std::fs::create_dir_all(real.join("a").join("b")).unwrap();
        let odd = real.join("a").join("b").join("..").join("b");
        assert_eq!(canonical(&odd).unwrap(), real.join("a").join("b"));
    }

    #[test]
    fn a_missing_path_is_an_error() {
        let dir = tempfile::TempDir::new().unwrap();
        assert!(canonical(&dir.path().join("nope")).is_err());
    }

    #[test]
    fn a_path_through_a_link_is_the_targets_path() {
        let dir = tempfile::TempDir::new().unwrap();
        let target = dir.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("f"), "x").unwrap();
        let link = dir.path().join("link");
        if let Err(e) = crate::testing::link_to(&target, &link) {
            crate::testing::not_run(
                "a_path_through_a_link_is_the_targets_path",
                &format!("cannot make a link: {e}"),
            );
            return;
        }
        // Through `canonical`, not std's: on Windows std's answer has the `\\?\` prefix.
        let real = canonical(&target).unwrap();
        let through = link.join("f");
        assert_eq!(canonical(&through).unwrap(), real.join("f"));
        assert_eq!(canonical(&link).unwrap(), real);
    }

    #[cfg(windows)]
    #[test]
    fn the_answer_has_no_verbatim_prefix() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = canonical(dir.path()).unwrap();
        assert!(path.is_absolute(), "{}", path.display());
        assert!(
            !path.to_string_lossy().starts_with(r"\\?\"),
            "{}",
            path.display()
        );
    }

    #[test]
    fn a_directory_takes_the_time_it_is_given() {
        let dir = tempfile::TempDir::new().unwrap();
        let folder = dir.path().join("old");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("f"), "x").unwrap();
        let two_days = std::time::Duration::from_secs(2 * 24 * 60 * 60);
        let then = std::time::SystemTime::now() - two_days;
        set_directory_modified(&folder, then).unwrap();
        let got = std::fs::metadata(&folder).unwrap().modified().unwrap();
        let off = got.duration_since(then).unwrap_or_else(|e| e.duration());
        assert!(off < std::time::Duration::from_secs(1), "{got:?} {then:?}");
        // A missing directory is an error.
        assert!(set_directory_modified(&dir.path().join("nope"), then).is_err());
    }
}
