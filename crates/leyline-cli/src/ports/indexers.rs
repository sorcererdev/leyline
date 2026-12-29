//! Where a language's indexer is, its helpers, and `setup`'s copy of it.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use sorcerer_leyline_deps::domain::config::{DepsConfig, Helper, SetupConfig};
use sorcerer_leyline_deps::domain::unavailable::{Found, Unavailable};
use sorcerer_leyline_lang::domain::registry::Language;

use crate::domain::reports::doctor::SetupCopy;

/// Finds a language's indexer: its program, version and helpers, or why it cannot be had
/// (not found, or a variable that names a file that cannot be run).
pub(crate) trait Indexers {
    /// The indexer `config` names, as the dependency crate's `Ask::find` is given it.
    fn find(&self, config: &DepsConfig) -> Result<Found, Unavailable>;

    /// Where `helper` is: what its variable names, read through `env`, when that is set
    /// and not empty and can be run; else the first program of its name on `path`. None
    /// when it is found neither way.
    fn helper(
        &self,
        helper: &Helper,
        env: &dyn Fn(&str) -> Option<OsString>,
        path: Option<&OsStr>,
    ) -> Option<PathBuf>;

    /// `setup`'s copy of `language`'s indexer, as `config` and its recipe name it, under
    /// the user's folder `home`: its folder, and whether a whole copy is there. Looks, and
    /// makes nothing.
    fn setup_copy(
        &self,
        home: &Path,
        language: &'static Language,
        config: &DepsConfig,
        recipe: &SetupConfig,
    ) -> SetupCopy;
}
