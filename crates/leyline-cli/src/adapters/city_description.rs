//! What `city` is asked, read in the environment a command runs in, then the store
//! opened and the use case asked for the description: as `city` and the live city's
//! answers ask it.

use sorcerer_leyline_city::domain::describe::Description;

use crate::adapters::changed_request::asked;
use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::Env;
use crate::domain::deps_request::DepsArgs;
use crate::domain::folder_keys::refuse_worktree;
use crate::error::Error;
use crate::usecases::city::{self, CodeLimit, city};

/// What `city` is asked, but for the two revisions and where a page goes.
pub(crate) struct Asked<'a> {
    /// Only definitions whose file, at either revision, is this file or under this
    /// directory, as typed.
    pub(crate) path: Option<&'a str>,
    /// How the reach is asked (`--deps`); none when it is not.
    pub(crate) deps: Option<&'a DepsArgs>,
    /// Whether the code is carried (`--no-code`), and up to how many bytes.
    pub(crate) code_limit: CodeLimit,
}

/// What the use case is asked ([`request`]), then the store opened, then the description
/// it makes with the dependency half and the working folder on the disk.
pub(crate) fn described(
    env: &mut Env,
    a: &str,
    b: &str,
    asked: &Asked<'_>,
) -> Result<Description, Error> {
    let request = request(env, a, b, asked)?;
    let mut store = env.open_store()?;
    let mut half = env.dependency_half();
    let folder = DiskFolder::new(&env.repo, &env.options);
    city(
        &mut env.reading(&mut store),
        &mut half.asking(),
        &folder,
        &request,
    )
}

/// What `city` is asked. With `--deps`, before the store or an indexer is asked
/// anything: `WORKTREE` as `a` refused, `a` resolved, then `b` (at `WORKTREE` the folder
/// read and said), and the folder refused unless `a` is the commit it stands on. Then
/// what `changed` is asked ([`asked`]: the path first, then the revisions).
fn request<'a>(
    env: &mut Env,
    a: &str,
    b: &str,
    asked_of_city: &Asked<'a>,
) -> Result<city::Request<'a>, Error> {
    if asked_of_city.deps.is_some() {
        refuse_worktree(a)?;
        let from = env.resolve(a)?;
        env.resolve(b)?;
        if env.repo.folder().is_some_and(|folder| folder.base != from) {
            return Err(Error::FolderNotOn);
        }
    }
    Ok(city::Request {
        changed: asked(env, a, b, asked_of_city.path)?,
        deps: asked_of_city.deps,
        code_limit: asked_of_city.code_limit,
    })
}
