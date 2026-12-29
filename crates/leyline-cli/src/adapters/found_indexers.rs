//! The indexers as the machine has them: by variable, by `leyline setup`'s copy, on PATH.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use sorcerer_leyline_deps::{DepsConfig, Found, Helper, SetupConfig, Unavailable};
use sorcerer_leyline_lang::Language;

use crate::domain::reports::doctor::{CopyState, SetupCopy};
use crate::ports::indexers::Indexers;

/// Finds an indexer as the dependency crate's `find` does, from the process's
/// environment; a helper and `setup`'s copy as its `find_helper`, `copy_dir` and
/// `installed` do.
pub(crate) struct FoundIndexers;

impl Indexers for FoundIndexers {
    fn find(&self, config: &DepsConfig) -> Result<Found, Unavailable> {
        sorcerer_leyline_deps::find(config)
    }

    fn helper(
        &self,
        helper: &Helper,
        env: &dyn Fn(&str) -> Option<OsString>,
        path: Option<&OsStr>,
    ) -> Option<PathBuf> {
        sorcerer_leyline_deps::find_helper(helper, env, path).ok()
    }

    fn setup_copy(
        &self,
        home: &Path,
        language: &'static Language,
        config: &DepsConfig,
        recipe: &SetupConfig,
    ) -> SetupCopy {
        let folder =
            sorcerer_leyline_deps::copy_dir(home, language.name, &config.indexer, &recipe.version);
        let installed = if sorcerer_leyline_deps::installed(home, language, config, recipe) {
            CopyState::Installed
        } else {
            CopyState::NotInstalled
        };
        SetupCopy { folder, installed }
    }
}
