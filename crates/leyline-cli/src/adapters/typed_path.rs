//! A PATH as typed, made a path from the repository's root: relative to the directory
//! the command runs from, with symbolic links resolved as far as the PATH exists on disk.

use std::path::{Component, Path};

use crate::adapters::env::Env;
use crate::domain::paths::join;
use crate::error::Error;
use crate::ports::typed_paths::TypedPaths;

/// [`TypedPaths`] as the environment a command runs in resolves them, by [`repo_path`].
pub(crate) struct EnvTypedPaths<'a> {
    env: &'a Env,
}

impl<'a> EnvTypedPaths<'a> {
    pub(crate) fn new(env: &'a Env) -> EnvTypedPaths<'a> {
        EnvTypedPaths { env }
    }
}

impl TypedPaths for EnvTypedPaths<'_> {
    fn path_from_root(&self, typed: &str) -> Result<String, Error> {
        repo_path(self.env, typed)
    }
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
pub(crate) fn repo_path(env: &Env, path: &str) -> Result<String, Error> {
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
