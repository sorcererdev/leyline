//! A commit's tree with edits laid over it: one run of the indexer under the tree's lock,
//! nothing stored, and the graph derived from the edited bytes.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::options::Options;
use sorcerer_leyline_history::error::Error;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::domain::registry::Language;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use super::deps::Ask;
use super::derive::{Meanings, derive};
use super::indexed::{outside_name, positions_read};
use super::key::{Keyed, keyed};
use crate::domain::config::DepsConfig;
use crate::domain::entry::Entry;
use crate::domain::index::read_scip;
use crate::domain::tree::{Edited, IndexerId, NotCovered, Ran, RunKind, ToRun};
use crate::domain::unavailable::{RunFailure, Unavailable, one_line};
use crate::ports::workplace::Workplace;

/// What the indexer says of `commit`'s tree with `edits` laid over, and the graph the
/// engine derives from it, as [`crate::edited_tree`] says, the indexer run in
/// `workplace` and the files parsed with `grammars`.
#[allow(clippy::too_many_arguments)]
pub fn edited_tree<R: Repository, W: Workplace, G: Grammars + ?Sized>(
    repo: &R,
    workplace: &W,
    grammars: &G,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
    edits: &BTreeMap<String, Vec<u8>>,
    left_out: &[NotCovered],
) -> Result<Result<Edited, Unavailable>, Error> {
    let keyed = match keyed(repo, commit, language, options, ask)? {
        Ok(keyed) => keyed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let Keyed {
        config,
        found,
        by_request,
        key,
    } = &keyed;
    let lock = match workplace.lock(&key.tree) {
        Ok(lock) => lock,
        Err(why) => return Ok(Err(why)),
    };
    let ran = workplace.run(&ToRun {
        tree: &key.tree,
        kind: RunKind::Edited,
        commit,
        config,
        found,
        by_request: &by_request.paths,
        left_out,
        edits,
        budget: ask.budget,
    });
    // The place of the run could not be had: no run.
    let Ran {
        result,
        exported,
        unexported,
        removed,
    } = match ran {
        Ok(ran) => ran,
        Err(why) => return Ok(Err(why)),
    };
    // The directories are removed: deriving the graph needs no lock.
    drop(lock);
    if let Some(path) = unexported {
        return Err(Error::Export(format!(
            "{path} is not a file of the export, so it cannot be edited"
        )));
    }
    if let Err(why) = removed {
        return Ok(Err(why));
    }
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(failure) => return Ok(Err(why_run_failed(failure, &exported, config))),
    };
    let index = match read_scip(&bytes) {
        Ok(index) => index,
        Err(e) => {
            return Ok(Err(Unavailable::Failed {
                indexer: config.indexer.clone(),
                reason: one_line(&e.to_string()),
            }));
        }
    };
    let entry = Entry {
        not_covered: each_once(by_request.recorded.iter().chain(left_out)),
        positions: positions_read(repo, commit, config, &index, edits)?,
    };
    let indexer = IndexerId {
        name: key.indexer.clone(),
        version: key.version.clone(),
        mode: key.mode.clone(),
    };
    let derived = derive(
        repo,
        grammars,
        commit,
        language,
        config,
        options,
        edits,
        Meanings::None,
        &entry,
        indexer,
    )?;
    Ok(derived.map(|deps| Edited {
        positions: entry.positions,
        graph: deps.graph,
    }))
}

/// Why the run gave no index: its own failure, or the file it could not analyse. The
/// workplace gives that file from the export's root when it is under it.
fn why_run_failed(
    failure: RunFailure,
    exported: &BTreeSet<String>,
    config: &DepsConfig,
) -> Unavailable {
    let RunFailure {
        why,
        named,
        signalled,
        engine,
        ..
    } = failure;
    let Some(named) = named.filter(|_| !signalled && !engine) else {
        return why;
    };
    let path = named.path;
    let (files, outside) = if exported.contains(&path) {
        (vec![path], false)
    } else {
        (vec![outside_name(&path)], true)
    };
    Unavailable::CannotAnalyse {
        indexer: config.indexer.clone(),
        files,
        outside,
    }
}

/// `files`, each path once, with the first why given for it, in their order.
fn each_once<'a>(files: impl Iterator<Item = &'a NotCovered>) -> Vec<NotCovered> {
    let mut seen = BTreeSet::new();
    files
        .filter(|f| seen.insert(f.path.as_str()))
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn not_covered(path: &str, why: &str) -> NotCovered {
        NotCovered {
            path: path.to_string(),
            why: why.to_string(),
        }
    }

    /// A file recorded by request and given again among those HEAD's run left out is
    /// listed once.
    #[test]
    fn each_file_not_covered_is_listed_once() {
        let recorded = [not_covered("b.x", "asked"), not_covered("d.x", "asked")];
        let left_out = [
            not_covered("a.x", "failed"),
            not_covered("b.x", "asked"),
            not_covered("d.x", "asked"),
        ];
        assert_eq!(
            each_once(recorded.iter().chain(&left_out)),
            vec![
                not_covered("b.x", "asked"),
                not_covered("d.x", "asked"),
                not_covered("a.x", "failed"),
            ]
        );
    }
}
