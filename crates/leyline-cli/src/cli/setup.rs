//! `leyline setup`: installs each language's pinned indexer into the user's folder
//! (design 6.2), writing each line to standard output as it goes.

use crate::adapters::deps_installer::DepsInstaller;
use crate::adapters::process_environment::ProcessEnvironment;
use crate::adapters::stdout_lines::StdoutLines;
use crate::cli::failure::Failure;
use crate::usecases::setup::setup;

/// Runs the use case over the dependency crate's installer, the process's environment
/// and standard output, which it writes itself: there is nothing more to print.
pub(crate) fn run() -> Result<String, Failure> {
    setup(&DepsInstaller, &ProcessEnvironment, &StdoutLines::default())?;
    Ok(String::new())
}
