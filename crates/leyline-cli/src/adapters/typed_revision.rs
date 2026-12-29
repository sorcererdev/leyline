//! A revision as typed, resolved in the repository the command runs in.

use sorcerer_leyline_history::CommitId;

use crate::adapters::env::Env;
use crate::error::Error;
use crate::ports::typed_revisions::TypedRevisions;

/// [`TypedRevisions`] as git resolves them in the environment's repository.
pub(crate) struct EnvTypedRevisions<'a> {
    env: &'a Env,
}

impl<'a> EnvTypedRevisions<'a> {
    pub(crate) fn new(env: &'a Env) -> EnvTypedRevisions<'a> {
        EnvTypedRevisions { env }
    }
}

impl TypedRevisions for EnvTypedRevisions<'_> {
    fn commit_of(&self, typed: &str) -> Result<CommitId, Error> {
        Ok(self.env.repo.resolve(typed)?)
    }
}
