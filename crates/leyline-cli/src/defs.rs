//! `leyline defs`.

use std::path::{Component, Path};

use crate::adapters::env::{Env, Indexed};
use crate::cli::failure::Failure;
use crate::cli::render::{DefJson, DefsJson, Skipped, clean, defs_table, json};
use crate::error::Error;

/// `path` itself, or a file below it; every file when `path` is empty (the root).
pub fn within(file: &str, path: &str) -> bool {
    path.is_empty()
        || file == path
        || file
            .strip_prefix(path)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Where the command runs from, as a `/`-separated path from the root of the working
/// tree: empty at the root, in a bare repository, or outside the working tree.
fn prefix(env: &Env) -> String {
    let Some(work) = env.repo.work_dir() else {
        return String::new();
    };
    let start = sorcerer_leyline_platform::paths::canonical(&env.start)
        .unwrap_or_else(|_| env.start.clone());
    let Ok(rel) = start.strip_prefix(&work) else {
        return String::new();
    };
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.first().is_some_and(|p| p == ".git") {
        return String::new();
    }
    parts.join("/")
}

/// `path` joined to `base`, both `/`-separated, with `.`, `..`, empty components and a
/// trailing `/` resolved; `None` if it climbs above the root.
fn join(base: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// `path` with symlinks resolved as far as it exists: the longest existing ancestor is
/// canonicalised and the rest, which may be a file that is in a commit but not on disk,
/// is appended as written.
fn canonical(path: &Path) -> std::path::PathBuf {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(done) = sorcerer_leyline_platform::paths::canonical(at) {
            return rest.iter().rev().fold(done, |p, c| p.join(c));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                at = parent;
            }
            // `..` at the end, or the root itself: nothing more to resolve.
            _ => return path.to_path_buf(),
        }
    }
}

/// PATH as typed, resolved to a path from the root of the repository: relative to the
/// directory the command runs from when that is inside the working tree, else to the
/// root. An absolute PATH must be inside the working tree.
pub fn repo_path(env: &Env, path: &str) -> Result<String, Error> {
    let outside = || Error::PathOutside {
        path: path.to_string(),
    };
    let as_path = Path::new(path);
    if as_path.is_absolute() {
        let work = env.repo.work_dir().ok_or_else(outside)?;
        let full = canonical(as_path);
        let rel = full.strip_prefix(&work).map_err(|_| outside())?;
        let mut parts = Vec::new();
        for c in rel.components() {
            match c {
                Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
                _ => return Err(outside()),
            }
        }
        return join("", &parts.join("/")).ok_or_else(outside);
    }
    join(&prefix(env), path).ok_or_else(outside)
}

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
        eprintln!("leyline: no indexed file matches {}", clean(path));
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
