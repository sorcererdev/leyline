//! The dependency crate's `setup`, which installs and proves a language's indexer.

use sorcerer_leyline_deps::{SetupDone as Done, SetupError};

use crate::ports::installer::{Install, InstallFailure, Installed, Installer, SetupDone};

/// Installs with the dependency crate's `setup`: the helpers and the installer found by
/// their variables, then on `PATH`; the installer run in a new folder beside the copy's
/// and stopped after ten minutes; the copy proved before it takes its name.
pub(crate) struct DepsInstaller;

impl Installer for DepsInstaller {
    fn setup(&self, asked: &Install<'_>, say: &dyn Fn(&str)) -> Result<Installed, InstallFailure> {
        let done = sorcerer_leyline_deps::setup(
            asked.language,
            asked.config,
            asked.recipe,
            asked.home,
            asked.env,
            asked.path,
            say,
        )
        .map_err(failure_of)?;
        let folder = sorcerer_leyline_deps::copy_dir(
            asked.home,
            asked.language.name,
            &asked.config.indexer,
            &asked.recipe.version,
        );
        let done = match done {
            Done::Installed => SetupDone::Installed,
            Done::AlreadyInstalled => SetupDone::AlreadyInstalled,
        };
        Ok(Installed { done, folder })
    }
}

/// The dependency crate's reason, as data of the port.
fn failure_of(error: SetupError) -> InstallFailure {
    match error {
        SetupError::Missing {
            program,
            program_env,
        } => InstallFailure::Missing {
            program,
            program_env,
        },
        SetupError::Unusable {
            program,
            program_env,
        } => InstallFailure::Unusable {
            program,
            program_env,
        },
        SetupError::Installer { reason } => InstallFailure::Installer { reason },
        SetupError::NotProved { reason } => InstallFailure::NotProved { reason },
        SetupError::Local { reason } => InstallFailure::Local { reason },
    }
}
