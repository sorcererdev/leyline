//! Helpers for the tests of any crate, so that no test holds code for one system only.

use std::io;
use std::path::Path;

/// Makes `link` a symbolic link to `target`.
///
/// On Unix `target` may be anything, even a path that does not exist. On Windows a link
/// to a directory and a link to a file are different kinds, so `target` must exist when
/// this is called; making either needs a right the machine may lack (Developer Mode, or
/// an administrator), and then this answers the system's error.
///
/// Example: `link_to(&dir.join("real.txt"), &dir.join("link.txt"))` makes `link.txt` a
/// link that reads as `real.txt`.
pub fn link_to(target: &Path, link: &Path) -> io::Result<()> {
    make_link(target, link)
}

#[cfg(unix)]
fn make_link(target: &Path, link: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn make_link(target: &Path, link: &Path) -> io::Result<()> {
    if target.is_dir() {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    }
}

/// Says why `test` does not run on this machine, or fails when `LEYLINE_REQUIRE_TOOLS`
/// is set: what a machine merely lacks must not pass unseen where it is required.
#[cfg(test)]
pub(crate) fn not_run(test: &str, why: &str) {
    assert!(
        std::env::var_os("LEYLINE_REQUIRE_TOOLS").is_none(),
        "{test} cannot run and LEYLINE_REQUIRE_TOOLS is set: {why}"
    );
    eprintln!("{test}: not run on this machine: {why}");
}
