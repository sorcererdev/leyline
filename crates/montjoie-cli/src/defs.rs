//! `montjoie defs`.

use crate::render::{DefJson, DefsJson, Skipped, defs_table, json};
use crate::{Failure, Indexed};

/// `path` itself, or a file below it.
fn within(file: &str, path: &str) -> bool {
    let path = path.trim_end_matches('/');
    path.is_empty()
        || file == path
        || file
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
}

pub fn run(ix: Indexed, path: Option<&str>, as_json: bool) -> Result<String, Failure> {
    let defs: Vec<_> = ix
        .defs
        .iter()
        .filter(|d| path.is_none_or(|p| within(&d.path, p)))
        .collect();
    if !as_json {
        return Ok(defs_table(&defs));
    }
    Ok(json(&DefsJson {
        commit: ix.commit.0.clone(),
        definitions: defs.iter().map(|d| DefJson::new(d)).collect(),
        skipped: Skipped {
            large: ix.summary.skipped_large,
            non_utf8_paths: ix.summary.skipped_non_utf8,
            symlinks: ix.summary.skipped_symlinks,
            submodules: ix.summary.skipped_submodules,
        },
    })?)
}
