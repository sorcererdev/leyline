//! What `dupes` answers: the families of copies at a commit, outside tests and in tests,
//! those with a member under a path when one was given.

use sorcerer_leyline_dupes::domain::def::Def;
use sorcerer_leyline_dupes::domain::report::Section;
use sorcerer_leyline_history::domain::git::CommitId;

/// The families found among a commit's definitions, in report order, with the
/// definitions their members point into.
pub(crate) struct Dupes {
    /// The commit asked: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The definitions the families were found among, in the order gathered; a family's
    /// member is an index into them. Those of data and prose languages are left out
    /// unless they were asked for.
    pub(crate) definitions: Vec<Def>,
    /// The families outside tests with a member under the path (every one without a
    /// path), counted again.
    pub(crate) code: Section,
    /// The families whose every member is test code, kept and counted as `code` is.
    pub(crate) tests: Section,
    /// The whole size of each definition in items, in the order of `definitions`; only
    /// when it was asked for.
    pub(crate) whole_sizes: Option<Vec<u64>>,
}
