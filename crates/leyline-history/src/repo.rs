//! Repository access: discovery, revision parsing, tree listing, blob reads.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use gix::objs::tree::EntryKind;

use sorcerer_leyline_platform::files::keeps_name;
use sorcerer_leyline_store::Oid;

use crate::folder::Unread;
use crate::ports::repository::{Reader, Repository};
use crate::{CommitInfo, Error, Folder, IgnoreSet, MAX_FILE_BYTES, git_err};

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
    /// The paths of the regular files ignored, of those whose paths are not UTF-8, and of
    /// the symbolic links, in no order. A path that is not UTF-8 is in its lossy form, as
    /// `String::from_utf8_lossy` gives it. Submodules are not named.
    pub skipped_paths: Vec<String>,
}

/// What a skipped path of a commit's listing is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Skipped {
    Ignored,
    NonUtf8,
    Link,
}

pub struct Repo {
    inner: gix::ThreadSafeRepository,
    folder: Option<Folder>,
}

/// A handle on the repository for one thread, which reads the folder's blobs too.
pub struct Local<'a> {
    git: gix::Repository,
    folder: Option<&'a Folder>,
}

impl std::ops::Deref for Local<'_> {
    type Target = gix::Repository;
    fn deref(&self) -> &gix::Repository {
        &self.git
    }
}

fn no_tree() -> Error {
    git_err("the working folder has no tree")
}

impl Repo {
    /// The repository at or above `start`. Only finding none is `NotARepository`; a
    /// repository that is found but cannot be opened is a `Git` error with gix's text.
    pub fn discover(start: &Path) -> Result<Repo, Error> {
        use gix::discover::upwards::Error as Upwards;
        match gix::ThreadSafeRepository::discover(start) {
            Ok(inner) => Ok(Repo {
                inner,
                folder: None,
            }),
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

    /// The same repository, answering for `folder.id` as for a commit whose only parent
    /// is `folder.base` and whose files are the base's with the folder's changes.
    pub fn with_folder(mut self, folder: Folder) -> Repo {
        self.folder = Some(folder);
        self
    }

    /// `with_folder` for a `Repo` held by reference.
    pub fn set_folder(&mut self, folder: Folder) {
        self.folder = Some(folder);
    }

    /// The working folder this repository answers for, if one is attached.
    pub fn folder(&self) -> Option<&Folder> {
        self.folder.as_ref()
    }

    /// The folder, when `commit` is its id.
    pub(crate) fn folder_of(&self, commit: &CommitId) -> Option<&Folder> {
        self.folder.as_ref().filter(|f| &f.id == commit)
    }

    /// The shared git directory, as a canonical path.
    pub fn common_dir(&self) -> PathBuf {
        let dir = self.local().common_dir().to_path_buf();
        // A linked worktree reports the shared directory through `..` segments.
        sorcerer_leyline_platform::paths::canonical(&dir).unwrap_or(dir)
    }

    /// This worktree's own git directory, where its `HEAD` is, as a canonical path: the
    /// shared one in the main worktree, its own under the shared one in a linked worktree.
    pub fn git_dir(&self) -> PathBuf {
        let dir = self.local().git_dir().to_path_buf();
        sorcerer_leyline_platform::paths::canonical(&dir).unwrap_or(dir)
    }

    /// The root of the working tree, as a canonical path; `None` for a bare repository.
    pub fn work_dir(&self) -> Option<PathBuf> {
        let dir = self.local().workdir()?.to_path_buf();
        Some(sorcerer_leyline_platform::paths::canonical(&dir).unwrap_or(dir))
    }

    /// Whether the repository's configuration has `core.sparseCheckout` on.
    pub fn sparse_checkout(&self) -> bool {
        self.local()
            .config_snapshot()
            .boolean("core.sparseCheckout")
            .unwrap_or(false)
    }

    /// The repository's resolved configuration's boolean at `key`, false when unset.
    pub(crate) fn config_flag(&self, key: &str) -> bool {
        self.local().config_snapshot().boolean(key).unwrap_or(false)
    }

    /// The excludes file git reads for this repository: `core.excludesFile` of its
    /// resolved configuration, else git's default place, `git/ignore` under
    /// the platform's `git_config_home`. None when neither can be had.
    pub(crate) fn excludes_file(&self) -> Result<Option<PathBuf>, Error> {
        let configured = self
            .local()
            .config_snapshot()
            .trusted_path("core.excludesFile")
            .map_err(git_err)?;
        if configured.is_some() {
            return Ok(configured);
        }
        let env = |name: &str| std::env::var_os(name);
        Ok(sorcerer_leyline_platform::dirs::git_config_home(&env)
            .map(|dir| dir.join("git").join("ignore")))
    }

    pub fn default_store_path(&self) -> PathBuf {
        self.common_dir().join("leyline").join("store.db")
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
    /// are only counted and named: they are left out by path, before their blobs are
    /// looked at.
    ///
    /// For the working folder's id, the base's listing with what the folder found at
    /// each language path it looked at in place of the base's: the files it read, and
    /// those it did not read counted and named as the commit the folder becomes would
    /// count and name them. A path refused for a name that could lead out of the folder
    /// is named and counted under no kind.
    pub fn files_at(&self, commit: &CommitId, ignore: &IgnoreSet) -> Result<TreeListing, Error> {
        if let Some(folder) = self.folder_of(commit) {
            let (mut listing, kinds) = self.listing(&folder.base, ignore)?;
            // What the folder looked at again is taken out of the base's listing, then
            // put back as the folder found it.
            listing.files.retain(|f| !folder.touches(&f.path));
            let mut skipped = Vec::new();
            for (path, kind) in listing.skipped_paths.drain(..).zip(kinds) {
                if !folder.touches(&path) {
                    skipped.push(path);
                    continue;
                }
                match kind {
                    Skipped::Ignored => listing.skipped_ignored -= 1,
                    Skipped::NonUtf8 => listing.skipped_non_utf8 -= 1,
                    Skipped::Link => listing.skipped_symlinks -= 1,
                }
            }
            listing.skipped_paths = skipped;
            for change in folder.changes() {
                if let Some(blob) = change.new {
                    let size = folder.bytes(&blob).map_or(0, |b| b.len() as u64);
                    listing.files.push(TreeFile {
                        path: change.path,
                        blob,
                        size,
                    });
                }
            }
            for (path, why) in folder.unread() {
                match why {
                    Unread::Large { blob, size } => {
                        listing.files.push(TreeFile {
                            path: path.clone(),
                            blob: blob.clone(),
                            size: *size,
                        });
                        continue;
                    }
                    Unread::Link => listing.skipped_symlinks += 1,
                    Unread::NonUtf8 => listing.skipped_non_utf8 += 1,
                    Unread::Ignored => listing.skipped_ignored += 1,
                    // Named among the paths not read, and counted under no kind of a
                    // commit's listing: a commit has no such kind.
                    Unread::Refused => {}
                }
                listing.skipped_paths.push(path.clone());
            }
            listing.files.sort_by(|a, b| a.path.cmp(&b.path));
            return Ok(listing);
        }
        Ok(self.listing(commit, ignore)?.0)
    }

    /// The listing of a commit's tree, as [`Repo::files_at`] gives it, with what each of
    /// its skipped paths is, in their order.
    pub(crate) fn listing(
        &self,
        commit: &CommitId,
        ignore: &IgnoreSet,
    ) -> Result<(TreeListing, Vec<Skipped>), Error> {
        let repo = self.local();
        let tree = tree_of(&repo, commit)?;
        let mut listing = TreeListing {
            files: Vec::new(),
            skipped_non_utf8: 0,
            skipped_symlinks: 0,
            skipped_submodules: 0,
            skipped_ignored: 0,
            skipped_paths: Vec::new(),
        };
        let mut kinds = Vec::new();
        walk(&repo, tree, ignore, &mut listing, &mut kinds)?;
        listing.files.sort_by(|a, b| a.path.cmp(&b.path));
        Ok((listing, kinds))
    }

    /// The files that differ between two commits' trees, sorted by path. Regular files
    /// only: a regular file that is a symlink, submodule or directory on the other side
    /// is an add or a delete; a mode change alone is nothing. Subtrees with equal ids
    /// are not opened. Paths that are not UTF-8 are skipped. `from: None` is the empty
    /// tree. Neither the ignore set nor any language filter applies.
    ///
    /// With the working folder's id as `to`, only language files are listed (the folder
    /// reads no other), where a commit's listing has every file; with it as `from` the
    /// folder has no tree, and the call is an error. From the folder's base the answer is
    /// exactly `Folder::changes`.
    pub fn changed_paths(
        &self,
        from: Option<&CommitId>,
        to: &CommitId,
    ) -> Result<Vec<Change>, Error> {
        if from.is_some_and(|f| self.folder_of(f).is_some()) {
            return Err(no_tree());
        }
        if let Some(folder) = self.folder_of(to) {
            let base = match from {
                Some(f) if *f == folder.base => return Ok(folder.changes()),
                from => self.changed_paths(from, &folder.base)?,
            };
            return Ok(overlay(base, folder));
        }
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

    /// The id of the commit's root tree.
    pub fn tree_id(&self, commit: &CommitId) -> Result<Oid, Error> {
        if self.folder_of(commit).is_some() {
            return Err(no_tree());
        }
        Ok(from_gix(tree_of(&self.local(), commit)?))
    }

    /// The blob at a path in a commit, if it is a regular file.
    pub fn blob_at(&self, commit: &CommitId, path: &str) -> Result<Option<BlobId>, Error> {
        if let Some(folder) = self.folder_of(commit) {
            return match folder.change(path) {
                Some((_, new)) => Ok(new.clone()),
                None => self.blob_at(&folder.base, path),
            };
        }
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

    /// Writes the regular files of the commit's tree whose paths `include` accepts
    /// under `dir`, which must be empty or absent. `include` is given each regular
    /// file's path from the tree's root, with `/` between its parts. Symlinks and
    /// submodules are not written, and no file is executable, whatever its mode in git.
    /// Every directory under `dir` is created here, when a file under it is written, so
    /// nothing is written through a link. A file written, or a directory above it, whose
    /// name is empty, `.`, `..` or `.git` (in any case), or contains `/`, `\` or a zero
    /// byte, fails with `Error::Git`; an entry that is not written is not looked at. One
    /// whose name this system cannot hold (a name too long for the file system, on any
    /// system; a control character on Windows, or a name that is not UTF-8 there), and
    /// so cannot be written, fails with `Error::Export` naming the file, escaped; so does
    /// one with a part this system would write under another name or take for a device
    /// (`files::keeps_name`: a trailing dot or space, a `:`, `con` and the like on
    /// Windows), before anything of that file is written.
    ///
    /// Before a file is written its size is taken from its header: the file that would
    /// take the export past `limits` is not written, and the export fails with
    /// `Error::Export` saying which limit. Paths in errors are given from `dir`'s parent,
    /// so that they start with `dir`'s own name. Returns the number of files written.
    pub fn export_tree(
        &self,
        commit: &CommitId,
        dir: &Path,
        include: &dyn Fn(&str) -> bool,
        limits: ExportLimits,
    ) -> Result<u64, Error> {
        if self.folder_of(commit).is_some() {
            return Err(no_tree());
        }
        let to = ExportDir(dir);
        to.prepare()?;
        let repo = self.local();
        let mut written = 0u64;
        let mut bytes = 0u64;
        // The directories made under `dir`, by their names from the tree's root.
        let mut made: BTreeSet<Vec<Vec<u8>>> = BTreeSet::new();
        // A tree to read, and the names of the directories down to it.
        let mut pending: Vec<(gix::ObjectId, Vec<Vec<u8>>)> =
            vec![(tree_of(&repo, commit)?, Vec::new())];
        while let Some((tree_id, parts)) = pending.pop() {
            let object = repo.find_object(tree_id).map_err(git_err)?;
            let tree = object.into_tree();
            let decoded = tree.decode().map_err(git_err)?;
            for entry in decoded.entries.iter() {
                let mut entry_parts = parts.clone();
                entry_parts.push(entry.filename.to_vec());
                match entry.mode.kind() {
                    EntryKind::Tree => pending.push((entry.oid.to_owned(), entry_parts)),
                    EntryKind::Blob | EntryKind::BlobExecutable => {
                        let tree_path = entry_parts
                            .iter()
                            .map(|p| String::from_utf8_lossy(p))
                            .collect::<Vec<_>>()
                            .join("/");
                        if !include(&tree_path) {
                            continue;
                        }
                        let mut names = Vec::with_capacity(entry_parts.len());
                        for part in &entry_parts {
                            match exported_name(part.as_slice().into())? {
                                Some(name) if keeps_name(name) => names.push(name),
                                Some(_) => return Err(to.not_held(&entry_parts, NOT_KEPT)),
                                None => return Err(to.not_held(&entry_parts, "it is not UTF-8")),
                            }
                        }
                        let path = names.iter().fold(dir.to_path_buf(), |p, n| p.join(n));
                        if written + 1 > limits.files {
                            return Err(Error::Export(format!(
                                "it holds more than {} files",
                                with_thousands(limits.files)
                            )));
                        }
                        let size = repo.find_header(entry.oid).map_err(git_err)?.size();
                        if bytes.saturating_add(size) > limits.bytes {
                            return Err(Error::Export(format!(
                                "it holds more than {}",
                                in_bytes(limits.bytes)
                            )));
                        }
                        let mut at = dir.to_path_buf();
                        for (i, name) in names[..names.len() - 1].iter().enumerate() {
                            at.push(name);
                            if made.insert(entry_parts[..=i].to_vec()) {
                                std::fs::create_dir(&at)
                                    .map_err(|e| to.unwritten("create", &at, &entry_parts, e))?;
                            }
                        }
                        let data = repo.find_object(entry.oid).map_err(git_err)?.detach().data;
                        write_new(&path, &data)
                            .map_err(|e| to.unwritten("write", &path, &entry_parts, e))?;
                        written += 1;
                        bytes += size;
                    }
                    EntryKind::Link | EntryKind::Commit => {}
                }
            }
        }
        Ok(written)
    }

    /// A blob's bytes: the folder's own first, then the repository's.
    pub fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error> {
        read_blob(&self.local(), blob)
    }

    /// A blob's size in bytes, from its header alone; the folder's blobs from their bytes.
    pub(crate) fn blob_size(&self, blob: &BlobId) -> Result<u64, Error> {
        if let Some(bytes) = self.folder.as_ref().and_then(|f| f.bytes(blob)) {
            return Ok(bytes.len() as u64);
        }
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

    /// The kind of hash the repository's objects have.
    pub(crate) fn object_hash(&self) -> gix::hash::Kind {
        self.local().object_hash()
    }

    /// A handle for the calling thread.
    pub(crate) fn local(&self) -> Local<'_> {
        Local {
            git: self.inner.to_thread_local(),
            folder: self.folder.as_ref(),
        }
    }
}

impl Repository for Repo {
    type Reader<'a> = Local<'a>;

    fn reader(&self) -> Local<'_> {
        Repo::local(self)
    }

    fn folder(&self) -> Option<&Folder> {
        Repo::folder(self)
    }

    fn folder_of(&self, commit: &CommitId) -> Option<&Folder> {
        Repo::folder_of(self, commit)
    }

    fn files_at(&self, commit: &CommitId, ignore: &IgnoreSet) -> Result<TreeListing, Error> {
        Repo::files_at(self, commit, ignore)
    }

    fn changed_paths(&self, from: Option<&CommitId>, to: &CommitId) -> Result<Vec<Change>, Error> {
        Repo::changed_paths(self, from, to)
    }

    fn tree_id(&self, commit: &CommitId) -> Result<Oid, Error> {
        Repo::tree_id(self, commit)
    }

    fn blob_at(&self, commit: &CommitId, path: &str) -> Result<Option<BlobId>, Error> {
        Repo::blob_at(self, commit, path)
    }

    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error> {
        Repo::read_blob(self, blob)
    }

    fn within_limit(&self, blob: Option<BlobId>) -> Result<Option<BlobId>, Error> {
        Repo::within_limit(self, blob)
    }

    fn has_all_parents(&self, commit: &CommitId) -> Result<bool, Error> {
        Repo::has_all_parents(self, commit)
    }

    fn walk(&self, tips: &[CommitId]) -> Result<Vec<CommitInfo>, Error> {
        Repo::walk(self, tips)
    }

    fn export_tree(
        &self,
        commit: &CommitId,
        dir: &Path,
        include: &dyn Fn(&str) -> bool,
        limits: ExportLimits,
    ) -> Result<u64, Error> {
        Repo::export_tree(self, commit, dir, include, limits)
    }
}

impl Reader for Local<'_> {
    fn read_blob(&self, blob: &BlobId) -> Result<Vec<u8>, Error> {
        read_blob(self, blob)
    }
}

/// The directory an export writes into, and how its messages name what is under it:
/// from the directory's parent, so that a path starts with the directory's own name.
struct ExportDir<'a>(&'a Path);

impl ExportDir<'_> {
    fn shown(&self, path: &Path) -> String {
        let base = self.0.parent().unwrap_or(Path::new(""));
        path.strip_prefix(base)
            .unwrap_or(path)
            .display()
            .to_string()
    }

    /// The export failed to `what` (read, create, write) `path`.
    fn failed(&self, what: &str, path: &Path, e: std::io::Error) -> Error {
        Error::Export(format!("{what} {}: {e}", self.shown(path)))
    }

    /// The file whose names from the tree's root are `parts` has a name the system
    /// cannot hold.
    fn not_held(&self, parts: &[Vec<u8>], why: &str) -> Error {
        let mut file = self.shown(self.0).into_bytes();
        for part in parts {
            file.push(b'/');
            file.extend_from_slice(part);
        }
        Error::Export(name_not_held(&file, why))
    }

    /// The export failed to `what` `path`, on the way to the file named by `parts`: a
    /// name the system refuses is [`ExportDir::not_held`], any other failure
    /// [`ExportDir::failed`].
    fn unwritten(&self, what: &str, path: &Path, parts: &[Vec<u8>], e: std::io::Error) -> Error {
        if e.kind() == std::io::ErrorKind::InvalidFilename {
            self.not_held(parts, &e.to_string())
        } else {
            self.failed(what, path, e)
        }
    }

    /// Makes the directory, or takes it when it is an empty directory already.
    fn prepare(&self) -> Result<(), Error> {
        let dir = self.0;
        match std::fs::symlink_metadata(dir) {
            Ok(meta) if meta.is_dir() => {
                let mut entries =
                    std::fs::read_dir(dir).map_err(|e| self.failed("read", dir, e))?;
                if entries.next().is_some() {
                    return Err(Error::Export(format!("{} is not empty", self.shown(dir))));
                }
                Ok(())
            }
            Ok(_) => Err(Error::Export(format!(
                "{} is not a directory",
                self.shown(dir)
            ))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir_all(dir).map_err(|e| self.failed("create", dir, e))
            }
            Err(e) => Err(self.failed("read", dir, e)),
        }
    }
}

/// The changes from some commit to the folder's base, with the folder's own laid over
/// them: language files only, sorted by path, a file the folder returns to the old
/// side's blob left out.
fn overlay(base: Vec<Change>, folder: &Folder) -> Vec<Change> {
    let mut by_path: std::collections::BTreeMap<String, (Option<BlobId>, Option<BlobId>)> = base
        .into_iter()
        .filter(|c| sorcerer_leyline_lang::for_path(&c.path).is_some())
        .map(|c| (c.path, (c.old, c.new)))
        .collect();
    for change in folder.changes() {
        let entry = by_path
            .entry(change.path)
            .or_insert_with(|| (change.old.clone(), change.old));
        entry.1 = change.new;
    }
    by_path
        .into_iter()
        .filter(|(_, (old, new))| old != new)
        .map(|(path, (old, new))| Change { path, old, new })
        .collect()
}

/// The most one export may write: files, and bytes over all of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportLimits {
    pub files: u64,
    pub bytes: u64,
}

/// `n` with a comma between each group of three digits: `500,000`.
fn with_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// A number of bytes, in GiB when it is a whole number of them: `2 GiB`, `10 bytes`.
fn in_bytes(n: u64) -> String {
    const GIB: u64 = 1024 * 1024 * 1024;
    if n >= GIB && n.is_multiple_of(GIB) {
        format!("{} GiB", with_thousands(n / GIB))
    } else {
        format!("{} bytes", with_thousands(n))
    }
}

/// Whether `name` may be one component of a path under a directory: not empty, not `.`
/// or `..`, not `.git` in any letter case, and holding no `/`, `\\` or zero byte. Any
/// other could leave the directory or reach a repository's own files.
pub(crate) fn path_component(name: &[u8]) -> bool {
    !(name.is_empty()
        || name == b"."
        || name == b".."
        || name.eq_ignore_ascii_case(b".git")
        || name.iter().any(|b| matches!(b, b'/' | b'\\' | 0)))
}

/// A tree entry's name as one path component, refusing any that could leave the
/// directory or reach a repository's own files. `None` when this system cannot make a
/// path of it (a name that is not UTF-8, on Windows).
fn exported_name(name: &gix::bstr::BStr) -> Result<Option<&std::ffi::OsStr>, Error> {
    let bytes: &[u8] = name.as_ref();
    if !path_component(bytes) {
        return Err(git_err(format!(
            "the tree has an entry named {:?}, which is not exported",
            String::from_utf8_lossy(bytes)
        )));
    }
    Ok(sorcerer_leyline_platform::files::os_str_of(bytes))
}

/// Why an export refuses a name the system would not keep as given.
const NOT_KEPT: &str = "it would be written under another name or to a device";

/// The message of an export that stops at a file whose name this system cannot hold:
/// `path` is the file's path in the tree, after the export directory's own name, and
/// `why` what the system said. The path is shown lossily where it is not UTF-8, and in
/// the debug form `{:?}` gives, as the export's other messages show a name, so that no
/// control character in it reaches a terminal.
fn name_not_held(path: &[u8], why: &str) -> String {
    format!(
        "the file {:?} has a name this system cannot hold ({why})",
        String::from_utf8_lossy(path)
    )
}

/// Writes a new file, never one that exists or a link's target, without the
/// executable bit.
fn write_new(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    sorcerer_leyline_platform::files::create_new_plain(path)?.write_all(data)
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

pub(crate) fn read_blob(repo: &Local, blob: &BlobId) -> Result<Vec<u8>, Error> {
    if let Some(bytes) = repo.folder.and_then(|f| f.bytes(blob)) {
        return Ok(bytes.to_vec());
    }
    let id = to_gix(&blob.0)?;
    let object = repo.find_object(id).map_err(git_err)?;
    Ok(object.detach().data)
}

/// `path` as text, each sequence that is not UTF-8 replaced by U+FFFD.
fn lossy(path: &[u8]) -> String {
    String::from_utf8_lossy(path).into_owned()
}

/// Collects the regular files under `root` with an explicit stack, so depth cannot
/// exhaust the call stack. The caller sorts the result.
fn walk(
    repo: &gix::Repository,
    root: gix::ObjectId,
    ignore: &IgnoreSet,
    out: &mut TreeListing,
    kinds: &mut Vec<Skipped>,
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
                    Ok(path) if ignore.is_ignored(&path) => {
                        out.skipped_ignored += 1;
                        out.skipped_paths.push(path);
                        kinds.push(Skipped::Ignored);
                    }
                    Ok(path) => {
                        let id = entry.oid.to_owned();
                        let size = repo.find_header(id).map_err(git_err)?.size();
                        out.files.push(TreeFile {
                            path,
                            blob: BlobId(from_gix(id)),
                            size,
                        });
                    }
                    Err(e) => {
                        out.skipped_non_utf8 += 1;
                        out.skipped_paths.push(lossy(e.as_bytes()));
                        kinds.push(Skipped::NonUtf8);
                    }
                },
                // Symlinks and submodules are not read, only counted; symlinks are named.
                EntryKind::Link => {
                    out.skipped_symlinks += 1;
                    out.skipped_paths.push(lossy(&path));
                    kinds.push(Skipped::Link);
                }
                EntryKind::Commit => out.skipped_submodules += 1,
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::name_not_held;

    #[test]
    fn a_name_not_held_is_named_escaped_and_lossily() {
        assert_eq!(
            name_not_held(b"tree/src/we\nird.py", "the system's reason"),
            "the file \"tree/src/we\\nird.py\" has a name this system cannot hold \
             (the system's reason)"
        );
        // An escape sequence, a tab, a C1 control and a mark of direction are escaped; a
        // byte that is not UTF-8 is replaced.
        assert_eq!(
            name_not_held(
                b"tree/a\x1b[31m\t\xc2\x85\xe2\x80\xae\xff.py",
                "it is not UTF-8"
            ),
            "the file \"tree/a\\u{1b}[31m\\t\\u{85}\\u{202e}\u{fffd}.py\" has a name this \
             system cannot hold (it is not UTF-8)"
        );
    }
}
