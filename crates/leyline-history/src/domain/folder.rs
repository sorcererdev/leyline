//! The working folder as read: what differs from a base commit, and why a path was not read.

use std::collections::{BTreeMap, BTreeSet};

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
