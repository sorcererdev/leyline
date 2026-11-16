//! Repository access: discovery, revision parsing, tree listing, blob reads.

use std::path::{Path, PathBuf};

use gix::objs::tree::EntryKind;

use montjoie_store::Oid;

use crate::{Error, IgnoreSet, MAX_FILE_BYTES, git_err};

/// A commit's object id.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CommitId(pub Oid);

/// A blob's object id.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BlobId(pub Oid);

pub(crate) fn to_gix(oid: &Oid) -> Result<gix::ObjectId, Error> {
    gix::ObjectId::try_from(oid.0.as_slice()).map_err(git_err)
}

pub(crate) fn from_gix(id: impl AsRef<gix::oid>) -> Oid {
    Oid(id.as_ref().as_bytes().to_vec())
}

/// A regular file that differs between two trees.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Change {
    pub path: String,
    /// The blob before, if the file existed.
    pub old: Option<BlobId>,
    /// The blob after, if the file exists.
    pub new: Option<BlobId>,
}

thread_local! {
    static TREE_READS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many tree objects `changed_paths` and `blob_at` have read on this thread. For
/// tests that check unchanged subtrees are never opened.
#[doc(hidden)]
pub fn tree_reads_on_this_thread() -> u64 {
    TREE_READS.with(std::cell::Cell::get)
}

/// What one tree entry is, for comparing trees: regular files and subtrees only;
/// symlinks and submodules count as absent.
#[derive(Clone, Copy)]
enum Slot {
    File(gix::ObjectId),
    Dir(gix::ObjectId),
}

/// The entries of a tree by name; names that are not regular files or directories are
/// left out.
fn read_tree(
    repo: &gix::Repository,
    id: gix::ObjectId,
) -> Result<std::collections::BTreeMap<Vec<u8>, Slot>, Error> {
    TREE_READS.with(|c| c.set(c.get() + 1));
    let object = repo.find_object(id).map_err(git_err)?;
    let tree = object.into_tree();
    let decoded = tree.decode().map_err(git_err)?;
    let mut map = std::collections::BTreeMap::new();
    for e in decoded.entries.iter() {
        let slot = match e.mode.kind() {
            EntryKind::Tree => Slot::Dir(e.oid.to_owned()),
            EntryKind::Blob | EntryKind::BlobExecutable => Slot::File(e.oid.to_owned()),
            EntryKind::Link | EntryKind::Commit => continue,
        };
        map.insert(e.filename.to_vec(), slot);
    }
    Ok(map)
}

fn tree_of(repo: &gix::Repository, commit: &CommitId) -> Result<gix::ObjectId, Error> {
    let id = to_gix(&commit.0)?;
    Ok(repo
        .find_object(id)
        .map_err(git_err)?
        .peel_to_commit()
        .map_err(git_err)?
        .tree_id()
        .map_err(git_err)?
        .detach())
}

pub struct TreeFile {
    pub path: String,
    pub blob: BlobId,
    pub size: u64,
}

pub struct TreeListing {
    /// Regular files only, sorted by path bytes.
    pub files: Vec<TreeFile>,
    /// Regular files whose paths are not UTF-8.
    pub skipped_non_utf8: u32,
    /// Symbolic links, which are never followed or read.
    pub skipped_symlinks: u32,
    /// Submodule entries, whose trees belong to another repository.
    pub skipped_submodules: u32,
    /// Regular files whose paths the ignore set matches.
    pub skipped_ignored: u32,
}

pub struct Repo {
    inner: gix::ThreadSafeRepository,
}

impl Repo {
    /// The repository at or above `start`. Only finding none is `NotARepository`; a
    /// repository that is found but cannot be opened is a `Git` error with gix's text.
    pub fn discover(start: &Path) -> Result<Repo, Error> {
        use gix::discover::upwards::Error as Upwards;
        match gix::ThreadSafeRepository::discover(start) {
            Ok(inner) => Ok(Repo { inner }),
            Err(e) => match e.downcast_any_ref::<Upwards>() {
                Some(
                    Upwards::NoGitRepository { .. }
                    | Upwards::NoGitRepositoryWithinCeiling { .. }
                    | Upwards::NoGitRepositoryWithinFs { .. },
                ) => Err(Error::NotARepository(start.to_path_buf())),
                _ => Err(git_err(one_line(&e))),
            },
        }
    }

    /// The shared git directory, as a canonical path.
    pub fn common_dir(&self) -> PathBuf {
        let dir = self.local().common_dir().to_path_buf();
        // A linked worktree reports the shared directory through `..` segments.
        dir.canonicalize().unwrap_or(dir)
    }

    /// The root of the working tree, as a canonical path; `None` for a bare repository.
    pub fn work_dir(&self) -> Option<PathBuf> {
        let dir = self.local().workdir()?.to_path_buf();
        Some(dir.canonicalize().unwrap_or(dir))
    }

    pub fn default_store_path(&self) -> PathBuf {
        self.common_dir().join("montjoie").join("store.db")
    }

    pub fn resolve(&self, rev: &str) -> Result<CommitId, Error> {
        let repo = self.local();
        let unknown = || Error::UnknownRevision(rev.to_string());
        let parsed = repo.rev_parse_single(rev).map_err(|_| unknown());
        let id = match parsed {
            Ok(id) => id,
            Err(unknown_err) => {
                let unborn = repo.head().map_err(git_err)?.is_unborn();
                let no_refs = repo
                    .references()
                    .and_then(|r| r.all().map(|mut all| all.next().is_none()))
                    .unwrap_or_default();
                return Err(if unborn && (rev == "HEAD" || no_refs) {
                    Error::EmptyRepository
                } else {
                    unknown_err
                });
            }
        };
        let id = id
            .object()
            .map_err(git_err)?
            .peel_to_commit()
            .map_err(|_| unknown())?
            .id;
        Ok(CommitId(from_gix(id)))
    }

    /// The regular files of the commit's tree, without those `ignore` matches, which
    /// are only counted: they are left out by path, before their blobs are looked at.
    pub fn files_at(&self, commit: &CommitId, ignore: &IgnoreSet) -> Result<TreeListing, Error> {
        let repo = self.local();
        let tree = tree_of(&repo, commit)?;
        let mut listing = TreeListing {
            files: Vec::new(),
            skipped_non_utf8: 0,
            skipped_symlinks: 0,
            skipped_submodules: 0,
            skipped_ignored: 0,
        };
        walk(&repo, tree, ignore, &mut listing)?;
        listing.files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(listing)
    }

    /// The files that differ between two commits' trees, sorted by path. Regular files
    /// only: a regular file that is a symlink, submodule or directory on the other side
    /// is an add or a delete; a mode change alone is nothing. Subtrees with equal ids
    /// are not opened. Paths that are not UTF-8 are skipped. `from: None` is the empty
    /// tree. Neither the ignore set nor any language filter applies.
    pub fn changed_paths(
        &self,
        from: Option<&CommitId>,
        to: &CommitId,
    ) -> Result<Vec<Change>, Error> {
        let repo = self.local();
        let old_root = from.map(|c| tree_of(&repo, c)).transpose()?;
        let new_root = tree_of(&repo, to)?;
        let mut out: Vec<Change> = Vec::new();
        let mut pending: Vec<(Option<gix::ObjectId>, Option<gix::ObjectId>, Vec<u8>)> = Vec::new();
        if old_root != Some(new_root) {
            pending.push((old_root, Some(new_root), Vec::new()));
        }
        let empty = std::collections::BTreeMap::new();
        while let Some((old, new, prefix)) = pending.pop() {
            let old_entries = old.map(|id| read_tree(&repo, id)).transpose()?;
            let new_entries = new.map(|id| read_tree(&repo, id)).transpose()?;
            let (old_entries, new_entries) = (
                old_entries.as_ref().unwrap_or(&empty),
                new_entries.as_ref().unwrap_or(&empty),
            );
            let mut names: Vec<&Vec<u8>> = old_entries.keys().chain(new_entries.keys()).collect();
            names.sort();
            names.dedup();
            for name in names {
                let (o, n) = (old_entries.get(name), new_entries.get(name));
                let file = |s: Option<&Slot>| match s {
                    Some(Slot::File(id)) => Some(*id),
                    _ => None,
                };
                let dir = |s: Option<&Slot>| match s {
                    Some(Slot::Dir(id)) => Some(*id),
                    _ => None,
                };
                let mut path = prefix.clone();
                path.extend_from_slice(name);
                let (fo, fn_) = (file(o), file(n));
                if fo != fn_
                    && let Ok(path) = String::from_utf8(path.clone())
                {
                    out.push(Change {
                        path,
                        old: fo.map(|i| BlobId(from_gix(i))),
                        new: fn_.map(|i| BlobId(from_gix(i))),
                    });
                }
                let (dold, dnew) = (dir(o), dir(n));
                if dold != dnew {
                    path.push(b'/');
                    pending.push((dold, dnew, path));
                }
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    /// The blob at a path in a commit, if it is a regular file.
    pub fn blob_at(&self, commit: &CommitId, path: &str) -> Result<Option<BlobId>, Error> {
        let repo = self.local();
        let mut tree = tree_of(&repo, commit)?;
        let parts: Vec<&str> = path.split('/').collect();
        for (i, part) in parts.iter().enumerate() {
            if part.is_empty() {
                return Ok(None);
            }
            let entries = read_tree(&repo, tree)?;
            match (entries.get(part.as_bytes()), i + 1 == parts.len()) {
                (Some(Slot::File(id)), true) => return Ok(Some(BlobId(from_gix(id)))),
                (Some(Slot::Dir(id)), false) => tree = *id,
                _ => return Ok(None),
            }
        }
        Ok(None)
    }

    pub fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error> {
        read_blob(&self.local(), blob)
    }

    /// A blob's size in bytes, from its header alone.
    pub(crate) fn blob_size(&self, blob: &BlobId) -> Result<u64, Error> {
        let id = to_gix(&blob.0)?;
        Ok(self.local().find_header(id).map_err(git_err)?.size())
    }

    /// The blob, unless it is over [`MAX_FILE_BYTES`], which makes the file count as
    /// absent: the one place that says so, for the history walk and the diff.
    pub(crate) fn within_limit(&self, blob: Option<BlobId>) -> Result<Option<BlobId>, Error> {
        match blob {
            Some(b) if self.blob_size(&b)? <= MAX_FILE_BYTES => Ok(Some(b)),
            _ => Ok(None),
        }
    }

    /// A handle for the calling thread.
    pub(crate) fn local(&self) -> gix::Repository {
        self.inner.to_thread_local()
    }
}

/// An error and its causes on one line, joined by `: `.
fn one_line(e: &gix::Error) -> String {
    let mut parts: Vec<String> = Vec::new();
    for cause in e.iter_errors() {
        let text = cause.to_string().replace('\n', " ");
        if !parts.iter().any(|p| p.contains(&text)) {
            parts.push(text);
        }
    }
    parts.join(": ")
}

pub(crate) fn read_blob(repo: &gix::Repository, blob: &BlobId) -> Result<Vec<u8>, Error> {
    let id = to_gix(&blob.0)?;
    let object = repo.find_object(id).map_err(git_err)?;
    Ok(object.detach().data)
}

/// Collects the regular files under `root` with an explicit stack, so depth cannot
/// exhaust the call stack. The caller sorts the result.
fn walk(
    repo: &gix::Repository,
    root: gix::ObjectId,
    ignore: &IgnoreSet,
    out: &mut TreeListing,
) -> Result<(), Error> {
    let mut pending: Vec<(gix::ObjectId, Vec<u8>)> = vec![(root, Vec::new())];
    while let Some((tree_id, prefix)) = pending.pop() {
        let object = repo.find_object(tree_id).map_err(git_err)?;
        let tree = object.into_tree();
        let decoded = tree.decode().map_err(git_err)?;
        for entry in decoded.entries.iter() {
            let mut path = prefix.clone();
            path.extend_from_slice(entry.filename);
            match entry.mode.kind() {
                EntryKind::Tree => {
                    path.push(b'/');
                    pending.push((entry.oid.to_owned(), path));
                }
                EntryKind::Blob | EntryKind::BlobExecutable => match String::from_utf8(path) {
                    Ok(path) if ignore.is_ignored(&path) => out.skipped_ignored += 1,
                    Ok(path) => {
                        let id = entry.oid.to_owned();
                        let size = repo.find_header(id).map_err(git_err)?.size();
                        out.files.push(TreeFile {
                            path,
                            blob: BlobId(from_gix(id)),
                            size,
                        });
                    }
                    Err(_) => out.skipped_non_utf8 += 1,
                },
                // Symlinks and submodules are not read, only counted.
                EntryKind::Link => out.skipped_symlinks += 1,
                EntryKind::Commit => out.skipped_submodules += 1,
            }
        }
    }
    Ok(())
}
