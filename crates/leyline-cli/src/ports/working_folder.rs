//! The folder a repository is checked out in, as the questions asked of it read it.

use sorcerer_leyline_history::domain::git::CommitId;

use crate::error::Error;

/// The working folder of the repository a command runs in: what of it is read from the
/// disk after the folder's reading, which the repository holds (`Repository::folder`).
pub(crate) trait WorkingFolder {
    /// The paths `shown` accepts and no language claims whose file in the folder differs
    /// from the one at `base`, the folder's HEAD: changed, new or gone, sorted. They are
    /// compared by the hash of their bytes, under the folder's rules (links, the size
    /// limit, git's ignore rules and the engine's); none is parsed. With `shown` taking
    /// what an indexer is shown, a configuration file of its edited since HEAD is one.
    fn inputs_changed(
        &self,
        base: &CommitId,
        shown: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<String>, Error>;
}
