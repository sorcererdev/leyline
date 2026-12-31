//! The second check of a rename: the indexer run once on HEAD's tree with the edited
//! bytes laid over, and what the engine concludes from that run.

use std::time::Duration;

use sorcerer_leyline_deps::domain::config::DepsConfig;
use sorcerer_leyline_deps::domain::tree::TreePositions;
use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_deps::usecases::deps_of_tree::{Ask, edited_tree};
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use super::INDEXER_BUDGET;
use crate::domain::rename::check::{self, CheckFailure, ReadBack};
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::indexers::Indexers;
use crate::ports::reading::RepoView;

/// How the second check went.
pub(super) enum Second {
    /// Both "indexed again" and "resolved again" pass.
    Passed,
    /// Either or both failed.
    Failed(Vec<CheckFailure>),
    /// The indexer's run on the edited tree could not be had, for this reason.
    NotIndexed(Box<Unavailable>),
}

/// The second check: the indexer run once on HEAD's tree with `r.edited` laid over, in
/// the workplace of the half and found as it finds it, shown the files HEAD's run was
/// shown, then "indexed again" and "resolved again" both judged from that one run. The
/// places of files the engine does not read where HEAD's index gives one of the
/// definitions renamed are not compared: they are told as not updated. Nothing is said
/// of the run.
pub(super) fn second_check<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &Asking<'_, D, W, I>,
    commit: &CommitId,
    positions: &TreePositions,
    r: &ReadBack,
) -> Result<Second, Error>
where
    R: Repository,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let find = |config: &DepsConfig| asking.indexers.find(config);
    let ask = Ask {
        run: true,
        budget: Duration::from_secs(INDEXER_BUDGET),
        renames: None,
        find: &find,
        on_run: &|| {},
        on_again: &|_| {},
        leave_out: &[],
    };
    let run = edited_tree(
        view.repo,
        asking.workplace,
        view.grammars,
        commit,
        r.tree.language,
        view.options,
        &ask,
        r.edited,
        &positions.not_covered,
    )?;
    let run = match run {
        Ok(run) => run,
        Err(why) => return Ok(Second::NotIndexed(Box::new(why))),
    };
    let failures: Vec<CheckFailure> = [
        check::indexed_again(
            positions,
            &run.positions,
            r.edits,
            r.old,
            r.new,
            &check::told(r.tree, r.renamed),
        ),
        check::resolved_again(r.tree.deps, &run.graph, r.edits, r.old, r.new),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect();
    Ok(if failures.is_empty() {
        Second::Passed
    } else {
        Second::Failed(failures)
    })
}
