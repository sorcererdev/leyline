//! `leyline setup`: installs each language's pinned indexer into the user's folder
//! (design 6.2), writing each line to standard output as it goes.

use sorcerer_leyline_lang::domain::registry::{Language, all};

use crate::adapters::deps_installer::DepsInstaller;
use crate::adapters::process_environment::ProcessEnvironment;
use crate::adapters::stdout_lines::StdoutLines;
use crate::cli::failure::Failure;
use crate::usecases::setup::{Request, setup};

/// Runs the use case over every registered language in name order, the dependency
/// crate's installer, the process's environment and standard output, which it writes
/// itself: there is nothing more to print.
pub(crate) fn run() -> Result<String, Failure> {
    let mut languages: Vec<&'static Language> = all().iter().collect();
    languages.sort_by_key(|l| l.name);
    let request = Request { languages };
    setup(
        &request,
        &DepsInstaller,
        &ProcessEnvironment,
        &StdoutLines::default(),
    )?;
    Ok(String::new())
}
