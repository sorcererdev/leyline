//! The target of a rename: the definitions that share its address, and the refusals of
//! its file.

use sorcerer_leyline_deps::domain::config::DepsConfig;
use sorcerer_leyline_deps::domain::lists::without_ordinals;
use sorcerer_leyline_deps::domain::tree::{NotCovered, TreeDeps};
use sorcerer_leyline_history::domain::git::TreeFile;
use sorcerer_leyline_lang::domain::registry::for_path;

use crate::domain::rename::edits::Refusal;

/// Refuses the rename when the indexer did not read the target's file, `path`, for the
/// reason `not_covered` gives.
pub(crate) fn read_by_the_indexer(not_covered: &[NotCovered], path: &str) -> Result<(), Refusal> {
    match not_covered.iter().find(|n| n.path == path) {
        Some(n) => Err(Refusal::NotCovered {
            path: n.path.clone(),
            why: n.why.clone(),
        }),
        None => Ok(()),
    }
}

/// Refuses the rename when a stub is beside the target's file, `path`, among `files`,
/// HEAD's files.
pub(crate) fn no_stub_beside(
    files: &[TreeFile],
    config: &DepsConfig,
    path: &str,
) -> Result<(), Refusal> {
    match stub_beside(files, config, path) {
        Some(stub) => Err(Refusal::Stub {
            stub,
            path: path.to_string(),
        }),
        None => Ok(()),
    }
}

/// Every definition of the graph that shares the target's address.
pub(crate) fn sharing_the_address(deps: &TreeDeps, target_address: &str) -> Vec<u32> {
    (0..deps.graph.defs.len() as u32)
        .filter(|&d| without_ordinals(&deps.graph.defs[d as usize].address) == target_address)
        .collect()
}

/// The path of a stub beside `path` among `files`: a file of the tree with the same path
/// but for its extension, that the indexer is shown and that the engine does not read.
fn stub_beside(files: &[TreeFile], config: &DepsConfig, path: &str) -> Option<String> {
    let shown = config.export_set();
    files
        .iter()
        .map(|f| &f.path)
        .find(|p| *p != path && stem(p) == stem(path) && shown.is_match(p) && for_path(p).is_none())
        .cloned()
}

/// `path` without the extension of its last component, if it has one.
fn stem(path: &str) -> &str {
    let name = path.rfind('/').map_or(0, |i| i + 1);
    match path[name..].rfind('.') {
        Some(dot) if dot > 0 => &path[..name + dot],
        _ => path,
    }
}
