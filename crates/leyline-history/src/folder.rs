//! The working folder, read once: the language files that differ from a base commit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sorcerer_leyline_lang::{Budget, for_path, parse_file};

use crate::repo::from_gix;
use crate::{BlobId, Change, CommitId, Error, IgnoreSet, MAX_FILE_BYTES, Options, Repo, git_err};

/// The working folder, read once: the language files that differ from `base`'s.
pub struct Folder {
    /// The made-up commit that stands for the folder: a function of `base` alone.
    pub id: CommitId,
    /// HEAD when the folder was read.
    pub base: CommitId,
    /// Paths held at `base`'s reading: a syntax error, and `base` has the path. Sorted.
    pub held: Vec<String>,
    /// Paths not read: a syntax error, and `base` has no file there. Sorted.
    pub broken: Vec<String>,
    /// Each changed path with its old blob and its new one (none when the file is gone).
    files: BTreeMap<String, (Option<BlobId>, Option<BlobId>)>,
    /// The bytes of each new blob.
    contents: BTreeMap<BlobId, Vec<u8>>,
}

impl Folder {
    /// Reads the working folder of `repo` against `base`, which is its HEAD.
    pub fn read(repo: &Repo, base: &CommitId, options: &Options) -> Result<Folder, Error> {
        let root = repo.work_dir().ok_or(Error::NoWorkingFolder)?;
        if repo.sparse_checkout() {
            return Err(Error::SparseCheckout);
        }
        let hash_kind = repo.object_hash();

        // What the base has, by path: language files within the limit, not ignored.
        let listing = repo.files_at(base, &options.ignore)?;
        let mut old: BTreeMap<String, Option<BlobId>> = BTreeMap::new();
        for file in listing.files {
            if for_path(&file.path).is_some() {
                let kept = (file.size <= MAX_FILE_BYTES).then_some(file.blob);
                old.insert(file.path, kept);
            }
        }

        let mut candidates: BTreeSet<String> = old.keys().cloned().collect();
        candidates.extend(walk(&root, &options.ignore)?);

        let mut folder = Folder {
            id: folder_id(base),
            base: base.clone(),
            held: Vec::new(),
            broken: Vec::new(),
            files: BTreeMap::new(),
            contents: BTreeMap::new(),
        };
        let seconds = options.file_budget_seconds;
        for path in candidates {
            let before = old.get(&path).cloned().flatten();
            let Some(bytes) = read_regular(&root, &path)? else {
                if before.is_some() {
                    folder.files.insert(path, (before, None));
                }
                continue;
            };
            let id = gix::objs::compute_hash(hash_kind, gix::objs::Kind::Blob, &bytes)
                .map_err(git_err)?;
            let new = BlobId(from_gix(id));
            if before.as_ref() == Some(&new) {
                continue;
            }
            let lang = for_path(&path).expect("candidates are language files");
            let parsed = parse_file(lang, &bytes, Budget::seconds(seconds)).map_err(|_| {
                Error::OverBudget {
                    path: path.clone(),
                    seconds,
                }
            })?;
            if parsed.defs().defs.first().is_some_and(|m| m.partial) {
                if before.is_some() {
                    folder.held.push(path);
                } else {
                    folder.broken.push(path);
                }
                continue;
            }
            drop(parsed);
            folder.files.insert(path, (before, Some(new.clone())));
            folder.contents.insert(new, bytes);
        }
        Ok(folder)
    }

    /// The files that differ from `base`'s, sorted by path, as `Repo::changed_paths`
    /// gives them.
    pub fn changes(&self) -> Vec<Change> {
        self.files
            .iter()
            .map(|(path, (old, new))| Change {
                path: path.clone(),
                old: old.clone(),
                new: new.clone(),
            })
            .collect()
    }

    /// What the folder did to one path: the old blob and the new one, if it changed it.
    pub(crate) fn change(&self, path: &str) -> Option<&(Option<BlobId>, Option<BlobId>)> {
        self.files.get(path)
    }

    /// The bytes of a file of the folder, by the id `changes` gives it.
    pub fn bytes(&self, blob: &BlobId) -> Option<&[u8]> {
        self.contents.get(blob).map(Vec::as_slice)
    }
}

/// The first bytes of BLAKE3 over a tag and `base`'s id, as many as an object id has.
fn folder_id(base: &CommitId) -> CommitId {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"leyline-folder\0");
    hasher.update(&base.0.0);
    let digest = hasher.finalize();
    let n = base.0.0.len().min(digest.as_bytes().len());
    CommitId(sorcerer_leyline_store::Oid(digest.as_bytes()[..n].to_vec()))
}

/// The bytes of the regular file at `path` under `root`, or none when it is not one (a
/// link, a directory, gone, under a linked directory or another repository) or is over the size limit.
fn read_regular(root: &Path, path: &str) -> Result<Option<Vec<u8>>, Error> {
    // Every directory above the file must be a real one, and none a repository of its own.
    let mut dir = root.to_path_buf();
    let parts: Vec<&str> = path.split('/').collect();
    for part in &parts[..parts.len() - 1] {
        dir.push(part);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => {}
            _ => return Ok(None),
        }
        if dir.join(".git").exists() {
            return Ok(None);
        }
    }
    let full = root.join(path);
    let Ok(meta) = std::fs::symlink_metadata(&full) else {
        return Ok(None);
    };
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return Ok(None);
    }
    match std::fs::read(&full) {
        Ok(bytes) if bytes.len() as u64 <= MAX_FILE_BYTES => Ok(Some(bytes)),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(git_err(format!("cannot read {path}: {e}"))),
    }
}

/// The paths of the files a walk of the folder finds that git's ignore rules allow and
/// a language claims. Links are not followed, `.git` and any directory holding a `.git`
/// entry are skipped.
fn walk(root: &Path, engine_ignore: &IgnoreSet) -> Result<Vec<String>, Error> {
    let mut builder = ignore::WalkBuilder::new(root);
    builder
        .hidden(false)
        .follow_links(false)
        .parents(false)
        .ignore(false)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(true)
        .require_git(false);
    let top = root.to_path_buf();
    builder.filter_entry(move |entry| {
        let is_dir = entry.file_type().is_some_and(|t| t.is_dir());
        if !is_dir {
            return true;
        }
        if entry.file_name() == ".git" {
            return false;
        }
        entry.path() == top || !entry.path().join(".git").exists()
    });
    let mut found = Vec::new();
    for entry in builder.build() {
        let entry = entry.map_err(git_err)?;
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        let Some(rel) = rel.to_str() else { continue };
        let rel = rel.replace(std::path::MAIN_SEPARATOR, "/");
        if for_path(&rel).is_some() && !engine_ignore.is_ignored(&rel) {
            found.push(rel);
        }
    }
    Ok(found)
}
