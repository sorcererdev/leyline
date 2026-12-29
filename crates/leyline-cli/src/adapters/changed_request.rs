//! What `changed` is asked, read in the environment a command runs in: as `changed` and
//! `city` ask it.

use crate::adapters::env::Env;
use crate::adapters::typed_path::repo_path;
use crate::domain::folder_keys::refuse_worktree;
use crate::domain::paths::PathAsked;
use crate::domain::revision::Revision;
use crate::error::Error;
use crate::usecases::changed;

/// What `changed A B [PATH]` is asked, as `city` asks it too: `WORKTREE` as `a` refused,
/// then the path made one from the root (the root is as no path), then `a` resolved, then
/// `b` (at `WORKTREE`, the folder read and said).
pub(crate) fn asked(
    env: &mut Env,
    a: &str,
    b: &str,
    path: Option<&str>,
) -> Result<changed::Request, Error> {
    refuse_worktree(a)?;
    let under = match path {
        Some(typed) => PathAsked::narrowing(typed, repo_path(env, typed)?),
        None => None,
    };
    let from = Revision {
        commit: env.resolve(a)?,
        typed: a.to_string(),
    };
    let to = Revision {
        commit: env.resolve(b)?,
        typed: b.to_string(),
    };
    Ok(changed::Request { from, to, under })
}
