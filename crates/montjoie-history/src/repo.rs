//! Repository access: discovery, revision parsing, tree listing, blob reads.

use std::path::{Path, PathBuf};

use gix::objs::tree::EntryKind;

use crate::{Error, IgnoreSet, git_err};

/// A commit id as 40 or 64 hex digits.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct CommitId(pub String);

/// A blob's raw object id bytes.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct BlobId(pub Vec<u8>);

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
        Ok(CommitId(id.to_string()))
    }

    /// The regular files of the commit's tree, without those `ignore` matches, which
    /// are only counted: they are left out by path, before their blobs are looked at.
    pub fn files_at(&self, commit: &CommitId, ignore: &IgnoreSet) -> Result<TreeListing, Error> {
        let repo = self.local();
        let id = gix::ObjectId::from_hex(commit.0.as_bytes()).map_err(git_err)?;
        let tree = repo
            .find_object(id)
            .map_err(git_err)?
            .peel_to_commit()
            .map_err(git_err)?
            .tree_id()
            .map_err(git_err)?
            .detach();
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

    pub fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error> {
        read_blob(&self.local(), blob)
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
    let id = gix::ObjectId::try_from(blob.0.as_slice()).map_err(git_err)?;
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
                            blob: BlobId(id.as_bytes().to_vec()),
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
