//! The working folder on the disk, where the repository a command runs in is checked out.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sorcerer_leyline_history::{CommitId, Folder, Options, Repo, inputs_changed};

use crate::adapters::env::GrammarsInForce;
use crate::adapters::rename_write;
use crate::error::Error;
use crate::ports::working_folder::{WorkingFolder, WriteFailure};

/// [`WorkingFolder`] as the history library reads the folder of `repo` from the disk,
/// under `options`, parsing with `grammars`, and as a rename reads it again and writes in
/// it.
pub(crate) struct DiskFolder<'a> {
    repo: &'a Repo,
    options: &'a Options,
    grammars: &'a GrammarsInForce,
    /// The root of the working folder, found at the first ask that needs it.
    root: OnceCell<PathBuf>,
}

impl<'a> DiskFolder<'a> {
    pub(crate) fn new(
        repo: &'a Repo,
        options: &'a Options,
        grammars: &'a GrammarsInForce,
    ) -> DiskFolder<'a> {
        DiskFolder {
            repo,
            options,
            grammars,
            root: OnceCell::new(),
        }
    }

    /// The root of the working folder. Asked only once the folder was read, which fails
    /// on a repository with none.
    fn root(&self) -> &Path {
        self.root.get_or_init(|| {
            self.repo
                .work_dir()
                .expect("a folder that was read has a root")
        })
    }
}

impl WorkingFolder for DiskFolder<'_> {
    fn read_on(&self, base: &CommitId) -> Result<Folder, Error> {
        Ok(Folder::read(self.repo, self.grammars, base, self.options)?)
    }

    fn inputs_changed(
        &self,
        base: &CommitId,
        shown: &dyn Fn(&str) -> bool,
    ) -> Result<Vec<String>, Error> {
        Ok(inputs_changed(self.repo, base, self.options, shown)?)
    }

    fn file_bytes(&self, path: &str) -> std::io::Result<Vec<u8>> {
        std::fs::read(self.root().join(path))
    }

    fn link_on_the_way(&self, path: &str) -> Option<String> {
        rename_write::link_on_the_way(self.root(), path)
    }

    fn write_all(
        &self,
        head: &BTreeMap<String, Vec<u8>>,
        edited: &BTreeMap<String, Vec<u8>>,
    ) -> Result<(), WriteFailure> {
        rename_write::write_all(self.root(), head, edited)
    }
}
