//! The working folder as read: what differs from a base commit, and why a path was not read.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_lang::domain::registry::for_path;
use sorcerer_leyline_store::domain::oid::Oid;
use unicode_normalization::UnicodeNormalization;

use crate::domain::git::{BlobId, Change, CommitId};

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

/// Whether a language claims `path`: a file a reading of the folder reads.
pub(crate) fn claimed(path: &str) -> bool {
    for_path(path).is_some()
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
    pub(crate) files: BTreeMap<String, (Option<BlobId>, Option<BlobId>)>,
    /// The bytes of each new blob.
    pub(crate) contents: BTreeMap<BlobId, Vec<u8>>,
    /// The bytes of each held file, as read.
    pub(crate) held_contents: BTreeMap<String, Vec<u8>>,
    /// Each language path the folder did not read, and why.
    pub(crate) unread: BTreeMap<String, Unread>,
    /// The language paths the base's listing skips that the folder no longer skips.
    pub(crate) cleared: BTreeSet<String>,
    /// The directories the reading looked in, relative to the root, sorted.
    pub(crate) walked: Vec<String>,
}

impl Folder {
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
pub(crate) fn looked_in(walked: Vec<String>, paths: &BTreeSet<String>) -> Vec<String> {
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

/// `as_git_names` under the two settings given. When several disk names map to one path
/// (two that differ in letter case on a file system that keeps them apart), the name
/// equal to the path wins, whatever the order of `names`; else the first.
pub(crate) fn git_names<'h>(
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

/// The first bytes of BLAKE3 over a tag and `base`'s id, as many as an object id has.
pub(crate) fn folder_id(base: &CommitId) -> CommitId {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"leyline-folder\0");
    hasher.update(&base.0.0);
    let digest = hasher.finalize();
    let n = base.0.0.len().min(digest.as_bytes().len());
    CommitId(Oid(digest.as_bytes()[..n].to_vec()))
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
