//! What Git knows of a working folder: where the marks go, its first commit and where it was
//! cloned from.

use std::cell::OnceCell;
use std::path::{Path, PathBuf};

use sorcerer_leyline_platform::paths::canonical;

use super::address::mark_of;
use super::marks::Marks;
use super::place::Place;
use crate::domain::ids::RecordId;
use crate::error::RecordError;

pub(super) struct Git {
    repository: gix::Repository,
    /// The folder that all working folders of the repository share, a canonical path.
    pub common_dir: PathBuf,
    pub place: Place,
    first_commit: OnceCell<Option<String>>,
}

impl Git {
    /// The repository whose working folder is `root` itself, a canonical path. A folder inside
    /// another's has none: where the user's home is a repository, each project would be one
    /// with all others. A bare repository has no files of its commits, so none either.
    pub fn of(root: &Path) -> Result<Option<Git>, RecordError> {
        if !has_git(root)? {
            return Ok(None);
        }
        // The repository's own configuration is enough here.
        let options = gix::open::Options::isolated();
        let repository = gix::open_opts(root, options).map_err(|_| unreadable(root))?;
        let is_of_root = repository
            .workdir()
            .is_some_and(|dir| canonical(dir).is_ok_and(|dir| dir == root));
        if !is_of_root {
            return Ok(None);
        }
        let common_dir = canonical(repository.common_dir())?;
        Ok(Some(Git {
            place: Place::of(&common_dir),
            common_dir,
            repository,
            first_commit: OnceCell::new(),
        }))
    }

    /// The commit that the history of `HEAD` begins with, along the first parents: a history
    /// that was merged into it changes nothing. `None` where there is no commit, and in a
    /// shallow clone, whose oldest commit is not the first.
    pub fn first_commit(&self) -> Option<&str> {
        let first = self.first_commit.get_or_init(|| self.look_for_the_first());
        first.as_deref()
    }

    /// The first commit, if it was looked for by now.
    pub fn first_commit_if_known(&self) -> Option<&str> {
        self.first_commit.get()?.as_deref()
    }

    fn look_for_the_first(&self) -> Option<String> {
        if self.repository.is_shallow().unwrap_or(true) {
            return None;
        }
        let head = self.repository.head_commit().ok()?.id;
        let walk = self.repository.rev_walk([head]).first_parent_only();
        // One that cannot be read ends the walk too soon, so nothing is known then.
        let first = walk
            .all()
            .ok()?
            .try_fold(head, |_, commit| commit.map(|commit| commit.id));
        Some(first.ok()?.to_hex().to_string())
    }

    pub fn address(&self) -> Option<String> {
        address_of(&self.repository)
    }

    pub fn marks(&self) -> Result<Marks, RecordError> {
        Marks::in_folder(&self.common_dir)
    }

    pub fn add_mark(&self, record: &RecordId) -> Result<std::io::Result<()>, RecordError> {
        Ok(self.marks()?.add(&self.common_dir, record, &self.place))
    }
}

/// The address of the repository whose common folder is there now.
pub(super) fn address_at(common_dir: &Path) -> Option<String> {
    let options = gix::open::Options::isolated().open_path_as_is(true);
    address_of(&gix::open_opts(common_dir, options).ok()?)
}

/// The mark of the address of the remote `origin`, or of the only remote. Of several others
/// none is taken: a fork has what it was forked from beside its own.
fn address_of(repository: &gix::Repository) -> Option<String> {
    let config = repository.config_snapshot();
    let address = match config.string("remote.origin.url") {
        Some(address) => address,
        None => {
            let mut names = repository.remote_names().into_iter();
            let only = names.next().filter(|_| names.next().is_none())?;
            config.string(format!("remote.{only}.url").as_str())?
        }
    };
    mark_of(address.as_ref())
}

/// The error of a folder whose repository cannot be opened: a `.git` that is a file leads to a
/// folder that may be away for now.
fn unreadable(root: &Path) -> RecordError {
    let leads_to = std::fs::read_to_string(root.join(".git"));
    let leads_to = leads_to.ok().and_then(|text| {
        let path = text.strip_prefix("gitdir:")?.trim();
        Some(root.join(path))
    });
    let root = root.display().to_string();
    match leads_to {
        Some(dir) if !dir.exists() => RecordError::GitAway(root),
        _ => RecordError::Git(root),
    }
}

/// Whether there is a `.git` that can be a repository. One without a `HEAD`, as an empty
/// folder, is none to Git either.
fn has_git(root: &Path) -> Result<bool, RecordError> {
    let is_there = |path: &Path| match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    };
    let git = root.join(".git");
    Ok(is_there(&git)? && (!git.is_dir() || is_there(&git.join("HEAD"))?))
}
