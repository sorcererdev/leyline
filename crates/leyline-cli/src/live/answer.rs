//! One answer: what `leyline city HEAD WORKTREE --json` prints for the folder as it
//! stands, worked out on a fresh reading of it.

use sorcerer_leyline_history::CommitId;

use super::Wanted;
use crate::{Cli, Env, Failure, WORKTREE, city};

/// An answer, and the commit the folder stood on when it was made.
pub(crate) struct Answer {
    #[expect(dead_code, reason = "read once the folder is watched against HEAD")]
    pub head: CommitId,
    /// The description, as `city --json` prints it.
    pub text: String,
}

/// The answer for the folder as it stands now. Each answer reads the repository and the
/// folder afresh, and says nothing on stderr; the reach is asked only `with_reach`.
pub(crate) fn make(cli: &Cli, wanted: &Wanted, with_reach: bool) -> Result<Answer, Failure> {
    let mut env = Env::new(cli)?;
    env.quiet = true;
    let asked = city::Wanted {
        path: wanted.path,
        out: None,
        as_json: true,
        deps: if with_reach {
            wanted.deps.as_ref()
        } else {
            None
        },
        code_limit: wanted.code_limit,
    };
    let text = city::run(&mut env, "HEAD", WORKTREE, &asked)?;
    let head = env
        .repo
        .folder()
        .map(|folder| folder.base.clone())
        .expect("the answer read the working folder");
    Ok(Answer { head, text })
}
