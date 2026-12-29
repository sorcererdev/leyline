//! The process's environment, as `doctor` and `setup` read it.

use std::ffi::OsString;
use std::path::PathBuf;

/// The variables a command was started with, and the user's folder they tell.
pub(crate) trait Environment {
    /// The value of the variable `name`; None when it is unset.
    fn var(&self, name: &str) -> Option<OsString>;

    /// The user's folder, where `setup` installs each indexer and `doctor` looks for it:
    /// `LEYLINE_HOME` when set and not empty, else the system's place for a user's caches
    /// with `leyline` under it (`$HOME/.cache/leyline` on Linux). None when neither can be
    /// told.
    fn user_folder(&self) -> Option<PathBuf>;
}
