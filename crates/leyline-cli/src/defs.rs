//! `leyline defs`.

use crate::adapters::env::Indexed;
use crate::adapters::typed_path::repo_path;
use crate::cli::failure::Failure;
use crate::cli::render::{DefJson, DefsJson, Skipped, defs_table, json};
use crate::domain::paths::within;
use crate::ports::notes::Notes;

pub fn run(ix: Indexed, path: Option<&str>, as_json: bool) -> Result<String, Failure> {
    let wanted = path.map(|p| repo_path(&ix.env, p)).transpose()?;
    let defs: Vec<_> = ix
        .defs
        .iter()
        .filter(|d| wanted.as_deref().is_none_or(|p| within(&d.path, p)))
        .collect();
    if let Some(path) = path
        && defs.is_empty()
    {
        ix.env.notes.no_file_matches(path);
    }
    if !as_json {
        return Ok(defs_table(&defs));
    }
    Ok(json(&DefsJson {
        commit: ix.env.shown(&ix.commit),
        definitions: defs.iter().map(|d| DefJson::new(d)).collect(),
        skipped: Skipped {
            large: ix.summary.skipped_large,
            non_utf8_paths: ix.summary.skipped_non_utf8,
            symlinks: ix.summary.skipped_symlinks,
            submodules: ix.summary.skipped_submodules,
            ignored: ix.summary.skipped_ignored,
        },
        folder: ix.env.folder_keys(),
    })?)
}
