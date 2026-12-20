//! Paths as each system wants them.

use std::io;
use std::path::{Path, PathBuf};

/// The absolute path with every link and `..` resolved, as the system's own tools write it.
///
/// On Unix this is the standard `canonicalize`. On Windows the standard one answers
/// `\\?\C:\Users\x`, which most programs do not accept; this answers `C:\Users\x`.
///
/// Example: in a directory reached through the link `/tmp`, `canonical(Path::new("/tmp/x"))`
/// on macOS is `/private/tmp/x`.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    dunce::canonicalize(path)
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
}
