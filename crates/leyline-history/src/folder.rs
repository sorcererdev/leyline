//! The working folder, read once: the language files that differ from a base commit.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sorcerer_leyline_lang::{Budget, for_path, parse_file};
use unicode_normalization::UnicodeNormalization;

use crate::repo::{Skipped, from_gix, path_component};
use crate::{
    BlobId, Change, CommitId, Error, IgnoreSet, MAX_FILE_BYTES, Options, Repo, TreeFile, git_err,
};

/// Why the folder did not read a language path, in the kinds a commit's listing has.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Unread {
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
    /// The directories the reading looked in, relative to the root, sorted.
    walked: Vec<String>,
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
        let made = Unmade::of(&root, options, &listing.files);
        let found = walk(&root, repo, &claimed, made)?;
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

        let mut candidates: BTreeSet<String> = old.keys().cloned().collect();
        // A path that is not UTF-8 is known by its lossy form, which cannot be looked
        // up: the walk finds it again if it is there.
        candidates.extend(
            skipped
                .iter()
                .filter(|(_, kind)| **kind != Skipped::NonUtf8)
                .map(|(path, _)| path.clone()),
        );
        let on_disk = as_git_names(
            repo,
            found.paths,
            old.keys().chain(skipped.keys()),
            &claimed,
        );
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
            walked: looked_in(found.walked, &candidates),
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

    /// The language paths the base's listing skips that the folder no longer skips,
    /// sorted.
    pub fn cleared(&self) -> &BTreeSet<String> {
        &self.cleared
    }

    /// Whether the folder looked again at `path`, a path of the base's listing, and
    /// found something else there: its listing has what the folder found in its place.
    pub(crate) fn touches(&self, path: &str) -> bool {
        self.files.contains_key(path)
            || self.unread.contains_key(path)
            || self.cleared.contains(path)
    }

    /// The directories the reading looked in: those the walk of the folder entered, and
    /// every directory on the way to a path the reading read, which may lie where the
    /// walk does not go (a file committed under a directory git ignores). Relative to the
    /// work directory with `/` between parts, `""` for the root: sorted, each once. A
    /// directory the walk entered whose name is not UTF-8 is not named.
    pub fn walked(&self) -> &[String] {
        &self.walked
    }

    /// Each language path the folder did not read, and why, sorted.
    pub fn unread(&self) -> &BTreeMap<String, Unread> {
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

/// The directories a reading looks in: those the walk entered, `walked`, and every
/// directory on the way to one of `paths`, which may lie where the walk does not go (a
/// file committed under a directory git ignores). Sorted, each once, `""` for the root.
fn looked_in(walked: Vec<String>, paths: &BTreeSet<String>) -> Vec<String> {
    let mut looked: BTreeSet<String> = walked.into_iter().collect();
    looked.insert(String::new());
    for path in paths {
        let mut at = path.as_str();
        while let Some((dir, _)) = at.rsplit_once('/') {
            looked.insert(dir.to_string());
            at = dir;
        }
    }
    looked.into_iter().collect()
}

/// Each of `names`, names from the disk, as the path git has for it, with the name it
/// is opened by, those that `keep` refuses left out: one file on disk is one path. Names
/// are compared as git compares them under the repository's settings: with
/// `core.precomposeUnicode`, a name in its composed form; with `core.ignoreCase`, a name
/// that is one of `head` but for letter case is that one, in its spelling.
fn as_git_names<'h>(
    repo: &Repo,
    names: Vec<String>,
    head: impl Iterator<Item = &'h String>,
    keep: &dyn Fn(&str) -> bool,
) -> BTreeMap<String, String> {
    git_names(
        repo.config_flag("core.precomposeUnicode"),
        repo.config_flag("core.ignoreCase"),
        names,
        head,
        keep,
    )
}

/// `as_git_names` under the two settings given. When several disk names map to one path
/// (two that differ in letter case on a file system that keeps them apart), the name
/// equal to the path wins, whatever the order of `names`; else the first.
fn git_names<'h>(
    precompose: bool,
    ignore_case: bool,
    names: Vec<String>,
    head: impl Iterator<Item = &'h String>,
    keep: &dyn Fn(&str) -> bool,
) -> BTreeMap<String, String> {
    let head: BTreeSet<&String> = head.collect();
    let mut by_case: BTreeMap<String, &String> = BTreeMap::new();
    if ignore_case {
        for path in &head {
            by_case.entry(path.to_ascii_lowercase()).or_insert(path);
        }
    }
    let mut on_disk: BTreeMap<String, String> = BTreeMap::new();
    for name in names {
        let mut path = if precompose {
            name.nfc().collect()
        } else {
            name.clone()
        };
        if ignore_case
            && !head.contains(&path)
            && let Some(at_head) = by_case.get(&path.to_ascii_lowercase())
        {
            path = (*at_head).clone();
        }
        if keep(&path) {
            if name == path {
                on_disk.insert(path, name);
            } else {
                on_disk.entry(path).or_insert(name);
            }
        }
    }
    on_disk
}

/// The paths that `shown` accepts and no language claims whose file in the working
/// folder of `repo` differs from `base`'s, which is its HEAD: changed, new or gone,
/// sorted. Read under the folder's rules (links, the size limit, git's ignore rules and
/// the engine's, names as git compares them) and compared by the hash of their bytes;
/// none is parsed. A file over the size limit is compared by its hash too; a path with a
/// component that is no name of the folder's counts as differing.
pub fn inputs_changed(
    repo: &Repo,
    base: &CommitId,
    options: &Options,
    shown: &dyn Fn(&str) -> bool,
) -> Result<Vec<String>, Error> {
    let root = repo.work_dir().ok_or(Error::NoWorkingFolder)?;
    let hash_kind = repo.object_hash();
    let other = |path: &str| shown(path) && for_path(path).is_none();
    let (listing, kinds) = repo.listing(base, &options.ignore)?;
    let unmade = Unmade::of(&root, options, &listing.files);
    let old: BTreeMap<String, BlobId> = listing
        .files
        .into_iter()
        .filter(|f| other(&f.path))
        .map(|f| (f.path, f.blob))
        .collect();
    let skipped: Vec<String> = listing
        .skipped_paths
        .into_iter()
        .zip(kinds)
        .filter(|(path, kind)| *kind != Skipped::NonUtf8 && other(path))
        .map(|(path, _)| path)
        .collect();
    let found = walk(&root, repo, &other, unmade)?;
    let on_disk = as_git_names(repo, found.paths, old.keys().chain(&skipped), &other);
    let candidates: BTreeSet<&String> = old.keys().chain(&skipped).chain(on_disk.keys()).collect();
    let mut out = Vec::new();
    for path in candidates {
        let name = on_disk.get(path).unwrap_or(path);
        let now = match look(&root, path, name, &options.ignore, hash_kind)? {
            Look::Bytes(bytes) => Some(BlobId(from_gix(blob_id(hash_kind, &bytes)?))),
            Look::Unread(Unread::Large { blob, .. }) => Some(blob),
            Look::Unread(Unread::Refused) => {
                out.push(path.clone());
                continue;
            }
            Look::Unread(_) | Look::Gone => None,
        };
        if old.get(path) != now.as_ref() {
            out.push(path.clone());
        }
    }
    Ok(out)
}

/// Whether a language claims `path`: a file a reading of the folder reads.
fn claimed(path: &str) -> bool {
    for_path(path).is_some()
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
    /// The directories the walk entered, as [`Folder::walked`] gives them.
    walked: Vec<String>,
}

/// What the engine made for a tree in its directory inside the working tree, which a
/// walk passes over ([`Options::engine_made`]).
struct Unmade {
    /// The directory, as the walk names it: under the root it was given.
    dir: PathBuf,
    /// Which names of its entries the engine gives.
    name: fn(&str) -> bool,
    /// The names of its entries under which the base has a path: those are read.
    committed: BTreeSet<String>,
}

impl Unmade {
    /// What `options` says the engine makes, when its directory is in the working tree at
    /// `root`; `base` are the base's files. `None` otherwise: nothing is
    /// passed over.
    fn of(root: &Path, options: &Options, base: &[TreeFile]) -> Option<Unmade> {
        let (dir, name) = options.engine_made.as_ref()?;
        let real_root = sorcerer_leyline_platform::paths::canonical(root).ok()?;
        let rel = dir.strip_prefix(&real_root).ok()?;
        let rel = rel.to_str()?.replace(std::path::MAIN_SEPARATOR, "/");
        let prefix = if rel.is_empty() {
            String::new()
        } else {
            format!("{rel}/")
        };
        // The first part under the directory of each path of the base under it.
        let committed = base
            .iter()
            .filter_map(|file| file.path.strip_prefix(&prefix))
            .map(|rest| rest.split_once('/').map_or(rest, |(first, _)| first))
            .map(str::to_string)
            .collect();
        Some(Unmade {
            dir: root.join(rel),
            name: *name,
            committed,
        })
    }

    /// Whether the walk passes over the entry at `path` named `name`.
    fn skips(&self, path: &Path, name: &str) -> bool {
        path.parent() == Some(self.dir.as_path())
            && (self.name)(name)
            && !self.committed.contains(name)
    }
}

/// The files a walk of the folder of `repo` finds that git's ignore rules allow and
/// whose names `keep` accepts, as they are or composed: the `.gitignore` files, the
/// repository's `info/exclude`, and the excludes file of its configuration. Under
/// `core.ignoreCase` a path the excludes file matches by letter case alone is left out
/// too, even where a `.gitignore` would take it back. Links are not followed, `.git` and any
/// directory holding a `.git` entry are skipped, and so is what the engine made for a
/// tree, `unmade`.
fn walk(
    root: &Path,
    repo: &Repo,
    keep: &dyn Fn(&str) -> bool,
    unmade: Option<Unmade>,
) -> Result<Found, Error> {
    let ignore_case = repo.config_flag("core.ignoreCase");
    let excludes = repo.excludes_file()?;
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
    // whatever it is told. Without regard to it, the file is matched again after the
    // walk, by two matchers of the file (`case_blind`, `case_regarding`): see below.
    let mut matchers = None;
    if let Some(excludes) = excludes.as_deref().filter(|p| p.is_file()) {
        builder.add_ignore(excludes);
        if ignore_case {
            let matcher = |blind: bool| -> Result<_, Error> {
                let mut b = ignore::gitignore::GitignoreBuilder::new(root);
                b.case_insensitive(blind).map_err(git_err)?;
                b.add(excludes);
                b.build().map_err(git_err)
            };
            matchers = Some((matcher(true)?, matcher(false)?));
        }
    }
    let top = root.to_path_buf();
    builder.filter_entry(move |entry| {
        if unmade.as_ref().is_some_and(|u| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| u.skips(entry.path(), name))
        }) {
            return false;
        }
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
        walked: Vec::new(),
    };
    let mut walked = BTreeSet::new();
    for entry in builder.build() {
        let entry = entry.map_err(git_err)?;
        let Some(t) = entry.file_type() else { continue };
        if t.is_dir() {
            if let Some(rel) = entry.path().strip_prefix(root).ok().and_then(Path::to_str) {
                walked.insert(rel.replace(std::path::MAIN_SEPARATOR, "/"));
            }
            continue;
        }
        if !t.is_file() && !t.is_symlink() {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        // A path the excludes file matches only without regard to letter case is
        // ignored, which the walk, matching with regard to it, could not see. One the
        // excludes file matches with regard to it too, and the walk still gave, was
        // taken back by a `.gitignore`: it is kept.
        if matchers.as_ref().is_some_and(|(blind, regarding)| {
            blind.matched_path_or_any_parents(rel, false).is_ignore()
                && !regarding
                    .matched_path_or_any_parents(rel, false)
                    .is_ignore()
        }) {
            continue;
        }
        match rel.to_str() {
            Some(rel) => {
                let rel = rel.replace(std::path::MAIN_SEPARATOR, "/");
                // The composed form may be the one `keep` accepts.
                if keep(&rel) || keep(&rel.nfc().collect::<String>()) {
                    found.paths.push(rel);
                }
            }
            None => {
                let lossy = rel
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                if keep(&lossy) {
                    found.non_utf8.push((lossy, t.is_symlink()));
                }
            }
        }
    }
    found.walked = walked.into_iter().collect();
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_name_equal_to_the_path_wins_in_either_order() {
        let head = ["Utils.py".to_string()];
        for names in [["Utils.py", "utils.py"], ["utils.py", "Utils.py"]] {
            let names = names.iter().map(|n| n.to_string()).collect();
            let got = git_names(false, true, names, head.iter(), &|_| true);
            assert_eq!(got.len(), 1);
            assert_eq!(got["Utils.py"], "Utils.py");
        }
    }
}
