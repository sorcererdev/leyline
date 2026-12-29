//! Installing a language's pinned indexer into the user's folder: what `setup` asks of
//! one language, and what comes of it.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use sorcerer_leyline_deps::domain::config::{DepsConfig, SetupConfig};
use sorcerer_leyline_lang::domain::registry::Language;

/// Installs a language's indexer and proves the copy (design 6.2).
pub(crate) trait Installer {
    /// Installs the indexer of `asked.language` under `asked.home` and proves it, as its
    /// recipe says; `say` is given each line for the user before the step it describes,
    /// and nothing when a proved copy is already there. What was done, and where.
    fn setup(&self, asked: &Install<'_>, say: &dyn Fn(&str)) -> Result<Installed, InstallFailure>;
}

/// One language to install, and where the helpers and the installer are looked for.
pub(crate) struct Install<'a> {
    pub(crate) language: &'static Language,
    /// The language's `deps.toml`: its indexer and helpers.
    pub(crate) config: &'static DepsConfig,
    /// The language's `setup.toml`: the version, the installer and its files.
    pub(crate) recipe: &'static SetupConfig,
    /// The user's folder.
    pub(crate) home: &'a Path,
    /// The variables a helper or the installer is found by first.
    pub(crate) env: &'a dyn Fn(&str) -> Option<OsString>,
    /// `PATH`, where they are looked for after.
    pub(crate) path: Option<&'a OsStr>,
}

/// A copy in place: whether it was installed now or already there, and its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Installed {
    pub(crate) done: SetupDone,
    pub(crate) folder: PathBuf,
}

/// What was done of a language's indexer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SetupDone {
    /// A copy was installed and proved.
    Installed,
    /// A proved copy was already there: nothing was fetched.
    AlreadyInstalled,
}

/// Why an indexer could not be installed. Whatever it is, the new folder is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InstallFailure {
    /// A helper or the installer was found neither by its variable nor on `PATH`: its
    /// name, and the variable that can name it.
    Missing {
        program: String,
        program_env: String,
    },
    /// The variable of a helper or of the installer names what cannot be run.
    Unusable {
        program: String,
        program_env: String,
    },
    /// The installer ran and failed, or ran past its budget: one line.
    Installer { reason: String },
    /// The copy is not the pinned version, or did not index the sample: one line.
    NotProved { reason: String },
    /// A folder or file could not be made, written or renamed: one line.
    Local { reason: String },
}
