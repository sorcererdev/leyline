//! `leyline rename TARGET NEW`: the use case asked over the repository, the dependency
//! half, the working folder on the disk and the system's clock, and its answer.

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::Env;
use crate::adapters::system_clock::SystemClock;
use crate::cli::failure::Failure;
use crate::cli::format::Format;
use crate::cli::rename::answer;
use crate::domain::reports::rename::Writing;
use crate::domain::revision::Revision;
use crate::usecases::rename::{Request, rename};

/// The revision a rename reads.
const HEAD: &str = "HEAD";

/// `rename TARGET NEW`: the edits renaming `target` to `new`, written in the working
/// folder unless `dry_run`, and the report, in JSON or in text, with its status: 0, or 3
/// when a list of what was not updated holds an item, whether or not the files were
/// written. A rename refused, a check failed or a write that did not happen is a
/// failure, status 1, with nothing written.
pub fn run(
    env: &Env,
    target: &str,
    new: &str,
    dry_run: bool,
    json_out: bool,
) -> Result<(String, u8), Failure> {
    let head = Revision {
        commit: env.repo.resolve(HEAD)?,
        typed: HEAD.to_string(),
    };
    let writing = if dry_run {
        Writing::DryRun
    } else {
        Writing::InTheFolder
    };
    let mut half = env.dependency_half();
    let folder = DiskFolder::new(&env.repo, &env.options);
    let request = Request {
        head,
        target,
        new,
        writing,
    };
    let renamed = rename(
        &env.view(),
        &mut half.asking(),
        &folder,
        &SystemClock,
        &request,
    )?;
    answer(&renamed, Format::from_json_flag(json_out))
}
