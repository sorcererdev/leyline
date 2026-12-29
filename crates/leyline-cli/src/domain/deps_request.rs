//! How the dependency half is asked: whether the indexer may run and for how long, and
//! how the command goes without the half when it cannot be had.

/// How the dependency half is asked for.
#[derive(Clone)]
pub(crate) struct DepsArgs {
    /// Whether the indexer may run when nothing is stored for the tree.
    pub(crate) run: bool,
    /// How long one run of the indexer may take: `--indexer-budget`.
    pub(crate) budget_seconds: u64,
    /// Whether to name on stderr the file that keeps the indexer's error output, after
    /// a run that failed or left a file out: `index --deps` does.
    pub(crate) errors_file: bool,
}

/// How a command goes without the dependency half, which ends the advice of a failure.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Without {
    /// `diff`: `--no-deps`.
    NoDeps,
    /// `show` and `index`: leaving out `--deps`.
    LeaveOutDeps,
    /// The questions (`users`, `uses`, `reach`): there is no way to go without it.
    NoWay,
}
