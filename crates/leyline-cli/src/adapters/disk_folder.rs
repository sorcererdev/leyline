//! The working folder on the disk, where the repository a command runs in is checked out.

use sorcerer_leyline_history::{CommitId, Options, Repo, inputs_changed};

use crate::error::Error;
use crate::ports::working_folder::WorkingFolder;

/// [`WorkingFolder`] as the history library reads the folder of `repo` from the disk,
/// under `options`.
pub(crate) struct DiskFolder<'a> {
    repo: &'a Repo,
    options: &'a Options,
}

impl<'a> DiskFolder<'a> {
    pub(crate) fn new(repo: &'a Repo, options: &'a Options) -> DiskFolder<'a> {
        DiskFolder { repo, options }
    }
}

impl WorkingFolder for DiskFolder<'_> {
    fn inputs_changed(
        &self,
        base: &CommitId,
        shown: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<String>, Error> {
        Ok(inputs_changed(self.repo, base, self.options, shown)?)
    }
}
