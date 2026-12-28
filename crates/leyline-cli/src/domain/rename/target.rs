//! The target of a rename: the definitions that share its address, and the refusals of
//! its file.

use sorcerer_leyline_deps::domain::config::DepsConfig;
use sorcerer_leyline_deps::domain::lists::without_ordinals;
use sorcerer_leyline_deps::domain::tree::{NotCovered, TreeDeps};
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_lang::domain::registry::for_path;

use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::domain::rename::edits::Refusal;
use crate::rename::refused;

/// Refuses the rename when the indexer did not read the target's file or a stub is beside it.
pub(crate) fn target_file_is_read(
    env: &Env,
    commit: &CommitId,
    config: &DepsConfig,
    not_covered: &[NotCovered],
    target_path: String,
) -> Result<(), Failure> {
    if let Some(n) = not_covered.iter().find(|n| n.path == target_path) {
        return Err(refused(Refusal::NotCovered {
            path: n.path.clone(),
            why: n.why.clone(),
        }));
    }
    if let Some(stub) = stub_beside(env, commit, config, &target_path)? {
        return Err(refused(Refusal::Stub {
            stub,
            path: target_path,
        }));
    }
    Ok(())
}

/// Every definition of the graph that shares the target's address.
pub(crate) fn sharing_the_address(deps: &TreeDeps, target_address: &str) -> Vec<u32> {
    (0..deps.graph.defs.len() as u32)
        .filter(|&d| without_ordinals(&deps.graph.defs[d as usize].address) == target_address)
        .collect()
}

/// The path of a stub beside `path` at `commit`: a file of the tree with the same path
/// but for its extension, that the indexer is shown and that the engine does not read.
pub(crate) fn stub_beside(
    env: &Env,
    commit: &CommitId,
    config: &DepsConfig,
    path: &str,
) -> Result<Option<String>, Failure> {
    let shown = config.export_set();
    let listing = env.repo.files_at(commit, &env.options.ignore)?;
    Ok(listing
        .files
        .into_iter()
        .map(|f| f.path)
        .find(|p| p != path && stem(p) == stem(path) && shown.is_match(p) && for_path(p).is_none()))
}

/// `path` without the extension of its last component, if it has one.
pub(crate) fn stem(path: &str) -> &str {
    let name = path.rfind('/').map_or(0, |i| i + 1);
    match path[name..].rfind('.') {
        Some(dot) if dot > 0 => &path[..name + dot],
        _ => path,
    }
}
