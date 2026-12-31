//! What `doctor` answers: the repository's git directory, the store and the dependency
//! file as they are, and every language's indexer as it is found and its grammar as it is
//! on the machine.

use std::path::PathBuf;

use sorcerer_leyline_deps::domain::unavailable::{Found, Unavailable};
use sorcerer_leyline_store::domain::state::StoreState;

/// What leyline finds, without creating or changing anything.
pub(crate) struct Doctor {
    /// The git common directory.
    pub(crate) repository: PathBuf,
    pub(crate) store: FileState,
    pub(crate) dependency_file: FileState,
    /// Every registered language, in name order.
    pub(crate) languages: Vec<LanguageFound>,
}

/// A file's path and what is there, as looked at without opening it for writing.
#[derive(Clone)]
pub(crate) struct FileState {
    pub(crate) path: PathBuf,
    pub(crate) state: StoreState,
}

/// A language, its indexer as found, and its grammar as it is on the machine; `indexer`
/// is None when the language has none.
pub(crate) struct LanguageFound {
    pub(crate) language: &'static str,
    pub(crate) indexer: Option<IndexerFound>,
    pub(crate) grammar: GrammarFound,
}

/// Where a language's grammar library is, and whether it is on the machine, as looked at
/// without fetching it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GrammarFound {
    /// The library is on the disk, at this path.
    There(PathBuf),
    /// The library is not on the disk; `path` is where it would be. `only_in` is the
    /// folder grammars are loaded from, and only from, when one is named; None when they
    /// come from the user's cache, fetched into at first use.
    Absent {
        path: PathBuf,
        only_in: Option<PathBuf>,
    },
    /// Where the library would be cannot be told: why (no cache folder, or a language the
    /// grammars do not have).
    Unknown(String),
}

/// A language's indexer: found, by the same lookup the other commands make, or why not;
/// `setup`'s copy of it; and each helper.
pub(crate) struct IndexerFound {
    /// The indexer's name, from the language's `deps.toml`.
    pub(crate) indexer: String,
    /// The variable that can name its program.
    pub(crate) program_env: String,
    pub(crate) found: Result<Found, Unavailable>,
    /// What `setup` installs; None when the language has no recipe.
    pub(crate) recipe: Option<RecipeCopy>,
    /// Each helper, in the order of the `deps.toml`.
    pub(crate) helpers: Vec<HelperFound>,
}

/// The version `setup` installs, and its copy: None when no user's folder can be told.
pub(crate) struct RecipeCopy {
    pub(crate) pinned: String,
    pub(crate) copy: Option<SetupCopy>,
}

/// Where `setup`'s copy goes, and whether a whole copy is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SetupCopy {
    pub(crate) folder: PathBuf,
    pub(crate) installed: CopyState,
}

/// Whether a whole copy is in `setup`'s folder: its program there and runnable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CopyState {
    Installed,
    NotInstalled,
}

/// A helper's name, and where it was found; None when it was not.
pub(crate) struct HelperFound {
    pub(crate) program: String,
    pub(crate) found: Option<PathBuf>,
}

impl LanguageFound {
    /// Why the language's indexer cannot be had, as the answer's `reason` says it: `no
    /// indexer`; `unavailable: REASON` when it or a helper was not found or its variable
    /// names what cannot be run; `failed: REASON` when it was found and did not give its
    /// version. None when it was found.
    pub(crate) fn reason(&self) -> Option<String> {
        let Some(indexer) = &self.indexer else {
            return Some("no indexer".to_string());
        };
        match &indexer.found {
            Ok(_) => None,
            Err(missing @ (Unavailable::Unusable { .. } | Unavailable::NotFound { .. })) => {
                Some(format!("unavailable: {}", missing.reason()))
            }
            Err(Unavailable::Failed { reason, .. }) => Some(format!("failed: {reason}")),
            Err(other) => Some(other.reason()),
        }
    }
}
