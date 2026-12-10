//! The user's folder, where `montjoie setup` installs indexers (design 6.3).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The user's folder: `MONTJOIE_HOME` when set and not empty (made absolute); else the
/// platform's place for a user's caches with `montjoie` under it; None when neither
/// can be told.
///
/// The platform's place is `$HOME/Library/Caches` on macOS; elsewhere
/// `$XDG_CACHE_HOME` when it is an absolute path, else `$HOME/.cache`. A `HOME` that is
/// unset, empty or relative tells nothing.
pub fn home(env: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let set = |name: &str| env(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(given) = set("MONTJOIE_HOME") {
        return std::path::absolute(given).ok();
    }
    let user = set("HOME").filter(|h| h.is_absolute());
    let caches = if cfg!(target_os = "macos") {
        user?.join("Library").join("Caches")
    } else {
        match set("XDG_CACHE_HOME").filter(|x| x.is_absolute()) {
            Some(xdg) => xdg,
            None => user?.join(".cache"),
        }
    };
    Some(caches.join("montjoie"))
}

/// `<home>/indexers/<language>/<indexer>-<version>`.
pub fn copy_dir(home: &Path, language: &str, indexer: &str, version: &str) -> PathBuf {
    home.join("indexers")
        .join(language)
        .join(format!("{indexer}-{version}"))
}
