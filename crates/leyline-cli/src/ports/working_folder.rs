//! The folder a repository is checked out in, as the questions asked of it read it and as
//! a rename reads it again and writes in it.

use std::collections::BTreeMap;

use sorcerer_leyline_history::domain::folder::Folder;
use sorcerer_leyline_history::domain::git::CommitId;

use crate::error::Error;

/// The working folder of the repository a command runs in: its reading, and what of it is
/// read from the disk after the folder's reading, which the repository holds
/// (`Repository::folder`) once the command line has read it.
pub(crate) trait WorkingFolder {
    /// The folder read on `base`, its HEAD: the files of a language that differ from
    /// `base`, those held at `base`'s reading and those not read, under the command's
    /// options. A rename reads it so, after its edits are found, and keeps it to itself:
    /// nothing is said of it. Fails on a repository with no working folder, and on a file
    /// over its budget.
    fn read_on(&self, base: &CommitId) -> Result<Folder, Error>;

    /// The paths `shown` accepts and no language claims whose file in the folder differs
    /// from the one at `base`, the folder's HEAD: changed, new or gone, sorted. They are
    /// compared by the hash of their bytes, under the folder's rules (links, the size
    /// limit, git's ignore rules and the engine's); none is parsed. With `shown` taking
    /// what an indexer is shown, a configuration file of its edited since HEAD is one.
    fn inputs_changed(
        &self,
        base: &CommitId,
        shown: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<String>, Error>;

    /// The bytes of the file at `path`, from the root, as the disk holds them now: for a
    /// file the folder's reading did not keep (one not read for a syntax error). Called
    /// only once the folder was read, so the repository has a working folder.
    fn file_bytes(&self, path: &str) -> std::io::Result<Vec<u8>>;

    /// The first of `path`, the file or a directory on the way to it from the root, that
    /// is a symbolic link, as a path from the root; none when none is. For `pkg/a.py`
    /// with `pkg` a link: `pkg`. Called only once the folder was read.
    fn link_on_the_way(&self, path: &str) -> Option<String>;

    /// The write of a rename, whole: writes `edited`, each file's new bytes by its path
    /// from the root, all or none. Each file must still be its bytes in `head`, read
    /// again before anything is written and once more after each new content is written
    /// beside its file, just before the first is moved into place; a file that is a link,
    /// or reached through one, is never written. A move that fails puts back the files
    /// already moved. Called only once the folder was read.
    fn write_all(
        &self,
        head: &BTreeMap<String, Vec<u8>>,
        edited: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), WriteFailure>;
}

/// Why a write did not happen, or did not happen whole.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum WriteFailure {
    /// The file is not the bytes the edits were made from: it changed after it was
    /// read. Nothing was written.
    Changed { path: String },
    /// The file, or a directory on the way to it from the root (`link`), is a symbolic
    /// link. Nothing was written.
    Link { path: String, link: String },
    /// The file could not be read again, or its new content could not be written beside
    /// it. Nothing was written.
    NotWritten { path: String, why: String },
    /// The new content of `path` could not be moved into place. The files moved before
    /// it were put back, those in `put_back`, but for those in `not_put_back`, each with
    /// why; when both are empty, nothing written.
    Moved {
        path: String,
        why: String,
        put_back: Vec<String>,
        not_put_back: Vec<(String, String)>,
    },
}
