//! The working folder, read once: the language files that differ from a base commit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use sorcerer_leyline_lang::{Budget, for_path, parse_file};
use unicode_normalization::UnicodeNormalization;

use crate::repo::{Skipped, from_gix, path_component};
use crate::{BlobId, Change, CommitId, Error, IgnoreSet, MAX_FILE_BYTES, Options, Repo, git_err};

/// Why the folder did not read a language path, in the kinds a commit's listing has.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Unread {
    /// Over the size limit: a file of the listing all the same, with its id and size,
    /// that counts as absent.
    Large { blob: BlobId, size: u64 },
    /// A symbolic link, never followed or read.
    Link,
    /// A path that is not UTF-8, in its lossy form.
    NonUtf8,
    /// A path the engine's ignore set matches.
    Ignored,
    /// A path with a component that is no name of the folder's: read as gone.
    Refused,
}

/// What reading one path of the folder found.
enum Look {
    Bytes(Vec<u8>),
    Unread(Unread),
    Gone,
}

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
    /// The bytes of each held file, as read.
    held_contents: BTreeMap<String, Vec<u8>>,
    /// Each language path the folder did not read, and why.
    unread: BTreeMap<String, Unread>,
    /// The language paths the base's listing skips that the folder no longer skips.
    cleared: BTreeSet<String>,
}

impl Folder {
    /// Reads the working folder of `repo` against `base`, which is its HEAD.
    pub fn read(repo: &Repo, base: &CommitId, options: &Options) -> Result<Folder, Error> {
        let root = repo.work_dir().ok_or(Error::NoWorkingFolder)?;
        if repo.sparse_checkout() {
            return Err(Error::SparseCheckout);
        }
        let hash_kind = repo.object_hash();

        // What the base has, by path: language files within the limit, not ignored, and
        // the language paths its listing skips, with why.
        let (listing, kinds) = repo.listing(base, &options.ignore)?;
        let mut old: BTreeMap<String, Option<BlobId>> = BTreeMap::new();
        for file in listing.files {
            if for_path(&file.path).is_some() {
                let kept = (file.size <= MAX_FILE_BYTES).then_some(file.blob);
                old.insert(file.path, kept);
            }
        }
        let skipped: BTreeMap<String, Skipped> = listing
            .skipped_paths
            .into_iter()
            .zip(kinds)
            .filter(|(path, _)| for_path(path).is_some())
            .collect();

        // Names are compared as git compares them under the repository's settings.
        let precompose = repo.config_flag("core.precomposeUnicode");
        let ignore_case = repo.config_flag("core.ignoreCase");
        let found = walk(&root, repo.excludes_file()?.as_deref(), ignore_case)?;
        let mut candidates: BTreeSet<String> = old.keys().cloned().collect();
        // A path that is not UTF-8 is known by its lossy form, which cannot be looked
        // up: the walk finds it again if it is there.
        candidates.extend(
            skipped
                .iter()
                .filter(|(_, kind)| **kind != Skipped::NonUtf8)
                .map(|(path, _)| path.clone()),
        );
        // Each name from the disk as the path git has for it, with the name it is
        // opened by: one file on disk is one path.
        let at_head = |path: &str| old.contains_key(path) || skipped.contains_key(path);
        let mut by_case: BTreeMap<String, &String> = BTreeMap::new();
        if ignore_case {
            for path in old.keys().chain(skipped.keys()) {
                by_case.entry(path.to_ascii_lowercase()).or_insert(path);
            }
        }
        let mut on_disk: BTreeMap<String, String> = BTreeMap::new();
        for name in found.paths {
            let mut path = if precompose {
                name.nfc().collect()
            } else {
                name.clone()
            };
            if ignore_case
                && !at_head(&path)
                && let Some(head) = by_case.get(&path.to_ascii_lowercase())
            {
                path = (*head).clone();
            }
            if for_path(&path).is_some() {
                on_disk.entry(path).or_insert(name);
            }
        }
        candidates.extend(on_disk.keys().cloned());

        let mut folder = Folder {
            id: folder_id(base),
            base: base.clone(),
            held: Vec::new(),
            broken: Vec::new(),
            files: BTreeMap::new(),
            contents: BTreeMap::new(),
            held_contents: BTreeMap::new(),
            unread: BTreeMap::new(),
            cleared: BTreeSet::new(),
        };
        let seconds = options.file_budget_seconds;
        for path in candidates {
            let before = old.get(&path).cloned().flatten();
            let name = on_disk.get(&path).unwrap_or(&path);
            let bytes = match look(&root, &path, name, &options.ignore, hash_kind)? {
                Look::Bytes(bytes) => bytes,
                Look::Unread(why) => {
                    if before.is_some() {
                        folder.files.insert(path.clone(), (before, None));
                    }
                    folder.unread.insert(path, why);
                    continue;
                }
                Look::Gone => {
                    if before.is_some() {
                        folder.files.insert(path, (before, None));
                    }
                    continue;
                }
            };
            let new = BlobId(from_gix(blob_id(hash_kind, &bytes)?));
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
                    folder.held_contents.insert(path.clone(), bytes);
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
        // A commit names such a link among its links, else among such paths.
        for (path, link) in found.non_utf8 {
            let why = if link { Unread::Link } else { Unread::NonUtf8 };
            folder.unread.insert(path, why);
        }
        folder.cleared = skipped
            .into_keys()
            .filter(|path| !folder.unread.contains_key(path))
            .collect();
        Ok(folder)
    }

    /// Whether the folder looked again at `path`, a path of the base's listing, and
    /// found something else there: its listing has what the folder found in its place.
    pub(crate) fn touches(&self, path: &str) -> bool {
        self.files.contains_key(path)
            || self.unread.contains_key(path)
            || self.cleared.contains(path)
    }

    /// Each language path the folder did not read, and why, sorted.
    pub(crate) fn unread(&self) -> &BTreeMap<String, Unread> {
        &self.unread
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

    /// The bytes of a held file, by its path, as they were read: nothing of the folder
    /// is read twice.
    pub fn held_bytes(&self, path: &str) -> Option<&[u8]> {
        self.held_contents.get(path).map(Vec::as_slice)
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

/// The id git gives `bytes` as a blob.
fn blob_id(kind: gix::hash::Kind, bytes: &[u8]) -> Result<gix::ObjectId, Error> {
    gix::objs::compute_hash(kind, gix::objs::Kind::Blob, bytes).map_err(git_err)
}

/// What is at `path`, opened by `name` under `root` (the name the disk has for it, which
/// is `path` but for letter case or composed characters): the bytes of a regular file; or why it is not read
/// (a link, over the size limit, matched by `ignore`, or a component that is no name of
/// the folder's: empty, `.`, `..`, `.git` in any letter case, which could lead the read
/// out of the folder); or nothing (gone, a directory, under a linked directory or
/// another repository). The file is opened first, refusing a link where the system
/// can, and what it is is taken from the open handle, so it is the file read that is
/// checked.
fn look(
    root: &Path,
    path: &str,
    name: &str,
    ignore: &IgnoreSet,
    kind: gix::hash::Kind,
) -> Result<Look, Error> {
    let fine = |p: &str| p.split('/').all(|c| path_component(c.as_bytes()));
    if !fine(path) || !fine(name) {
        return Ok(Look::Unread(Unread::Refused));
    }
    let parts: Vec<&str> = name.split('/').collect();
    // Every directory above the file must be a real one, and none a repository of its own.
    let mut dir = root.to_path_buf();
    for part in &parts[..parts.len() - 1] {
        dir.push(part);
        match std::fs::symlink_metadata(&dir) {
            Ok(m) if m.is_dir() => {}
            _ => return Ok(Look::Gone),
        }
        if dir.join(".git").exists() {
            return Ok(Look::Gone);
        }
    }
    let full = root.join(name);
    let not_read = |e: std::io::Error| git_err(format!("cannot read {path}: {e}"));
    match std::fs::symlink_metadata(&full) {
        Ok(m) if m.file_type().is_symlink() => return Ok(Look::Unread(Unread::Link)),
        Ok(m) if m.is_file() => {}
        _ => return Ok(Look::Gone),
    }
    if ignore.is_ignored(path) {
        return Ok(Look::Unread(Unread::Ignored));
    }
    let mut file = match open_no_link(&full) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Look::Gone),
        Err(e) if refused_link(&e) => return Ok(Look::Unread(Unread::Link)),
        Err(e) => return Err(not_read(e)),
    };
    let meta = file.metadata().map_err(not_read)?;
    if !meta.is_file() {
        return Ok(Look::Gone);
    }
    use std::io::Read;
    if meta.len() > MAX_FILE_BYTES {
        // Not read, but hashed, as git hashes it, so that the listing names its blob.
        let id = gix::objs::compute_stream_hash(
            kind,
            gix::objs::Kind::Blob,
            &mut file,
            meta.len(),
            &mut gix::progress::Discard,
            &std::sync::atomic::AtomicBool::new(false),
        )
        .map_err(|e| git_err(format!("cannot read {path}: {e}")))?;
        return Ok(Look::Unread(Unread::Large {
            blob: BlobId(from_gix(id)),
            size: meta.len(),
        }));
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    // One byte past the limit is enough to know the file grew over it.
    (&mut file)
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(not_read)?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        file.read_to_end(&mut bytes).map_err(not_read)?;
        return Ok(Look::Unread(Unread::Large {
            blob: BlobId(from_gix(blob_id(kind, &bytes)?)),
            size: bytes.len() as u64,
        }));
    }
    Ok(Look::Bytes(bytes))
}

/// Opens `path` to read, refusing a link at its last component where the system can.
fn open_no_link(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW);
    }
    options.open(path)
}

/// Whether opening a file failed because it is a link the open refused.
fn refused_link(e: &std::io::Error) -> bool {
    #[cfg(unix)]
    if e.raw_os_error() == Some(libc::ELOOP) {
        return true;
    }
    let _ = e;
    false
}

/// The paths a walk of the folder finds.
struct Found {
    /// The language paths of the regular files git's ignore rules allow.
    paths: Vec<String>,
    /// The same, for paths that are not UTF-8, in their lossy form, each with whether
    /// it is a link.
    non_utf8: Vec<(String, bool)>,
}

/// The files a walk of the folder finds that git's ignore rules allow and a language
/// claims: the `.gitignore` files, the repository's `info/exclude` and `excludes`, the
/// excludes file of its configuration, without regard to letter case when `ignore_case`.
/// Links are not followed, `.git` and any directory holding a `.git` entry are skipped.
fn walk(root: &Path, excludes: Option<&Path>, ignore_case: bool) -> Result<Found, Error> {
    let mut builder = ignore::WalkBuilder::new(root);
    builder
        .hidden(false)
        .follow_links(false)
        .parents(false)
        .ignore(false)
        .git_ignore(true)
        .git_exclude(true)
        // The excludes file is the repository's, given below: the walk looks up none
        // of its own, so that the two cannot disagree.
        .git_global(false)
        .ignore_case_insensitive(ignore_case)
        .require_git(false)
        .current_dir(root);
    // The walk matches an excludes file it is given with regard to letter case,
    // whatever it is told: without regard to it, a matcher of the same file is applied
    // after the walk (`case_blind`).
    let mut case_blind = None;
    if let Some(excludes) = excludes.filter(|p| p.is_file()) {
        builder.add_ignore(excludes);
        if ignore_case {
            let mut b = ignore::gitignore::GitignoreBuilder::new(root);
            b.case_insensitive(true).map_err(git_err)?;
            b.add(excludes);
            case_blind = Some(b.build().map_err(git_err)?);
        }
    }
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
    let mut found = Found {
        paths: Vec::new(),
        non_utf8: Vec::new(),
    };
    for entry in builder.build() {
        let entry = entry.map_err(git_err)?;
        let Some(t) = entry.file_type() else { continue };
        if !t.is_file() && !t.is_symlink() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        // Without regard to letter case, the excludes file leaves out whatever it
        // matches, even what a `.gitignore` takes back: it errs towards not read.
        if case_blind
            .as_ref()
            .is_some_and(|m| m.matched_path_or_any_parents(rel, false).is_ignore())
        {
            continue;
        }
        match rel.to_str() {
            Some(rel) => {
                let rel = rel.replace(std::path::MAIN_SEPARATOR, "/");
                // The composed form may be the one a language claims.
                if for_path(&rel).is_some() || for_path(&rel.nfc().collect::<String>()).is_some() {
                    found.paths.push(rel);
                }
            }
            None => {
                let lossy = rel
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                if for_path(&lossy).is_some() {
                    found.non_utf8.push((lossy, t.is_symlink()));
                }
            }
        }
    }
    Ok(found)
}
