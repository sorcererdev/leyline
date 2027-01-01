//! `Records`: finding a project's record, and beginning one.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use sorcerer_leyline_platform::dirs::user_data_dir;

use super::files::{Lock, drawn};
use super::project::Project;
use super::working_folder::WorkingFolder;
use crate::adapters::local::LocalRecord;
use crate::adapters::sqlite::make_directory;
use crate::domain::ids::{RecordId, ViewId};
use crate::domain::known::Known;
use crate::error::RecordError;

/// All records of a user: a folder with a directory for each, named by its id. In that are
/// `record.db` and `project.json`, which says by what the project is known again.
///
/// A project is known by a mark in its Git folder. A clone has none, and a copy has that of
/// another folder: these are a record's only if all that its project was ever known by is one first
/// commit and one address, and both are theirs. A folder without Git is known if it is the very one, or by its path where
/// the system does not say which it is.
/// Whatever is less sure begins a record of its own: two histories can be joined later and
/// never parted.
///
/// `root` is a project's own working folder, from which the paths of its files are written. A
/// folder further inside a repository counts as one without Git.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Records {
    folder: PathBuf,
}

impl Records {
    /// Those in the user's own folder for what programs keep:
    /// `~/Library/Application Support/leyline/records` on macOS,
    /// `$XDG_DATA_HOME/leyline/records` or `~/.local/share/leyline/records` on Linux and
    /// `%LOCALAPPDATA%\leyline\records` on Windows. `None` when the environment names no home.
    ///
    /// Example: `Records::of_the_user(&|name| std::env::var_os(name))`.
    pub fn of_the_user(env: &dyn Fn(&str) -> Option<OsString>) -> Option<Records> {
        let data = user_data_dir(env)?;
        Some(Records::in_folder(data.join("leyline").join("records")))
    }

    /// Those in a folder of the caller's, as for a trial that is to leave the user's own
    /// alone. A project can have a record in each of several such folders.
    pub fn in_folder(folder: PathBuf) -> Records {
        Records { folder }
    }

    /// The record of the project whose working folder is `root`, or that it has none yet.
    /// Changes nothing.
    pub fn of_project(&self, root: &Path) -> Result<Known, RecordError> {
        self.known(&WorkingFolder::at(root)?)
    }

    /// Opens the project's record, and begins one where there is none. Which records are alike
    /// is to be asked of [`of_project`](Records::of_project) before: once a record is begun,
    /// the project is known.
    ///
    /// Several programs can do so at once, and get one record. Each time a working folder has
    /// the same view, and no two folders have one.
    pub fn open(&self, root: &Path) -> Result<LocalRecord, RecordError> {
        let at = WorkingFolder::at(root)?;
        make_directory(&self.folder)?;
        self.look_before_the_lock(&at)?;
        let lock = Lock::of(&self.folder)?;
        let (record, view) = self.found_or_begun(&at)?;
        drop(lock);
        LocalRecord::open(&self.file(&record), view)
    }

    /// Has the first commit looked for, if it will be asked for, before others are made to wait:
    /// a long history takes a second to walk.
    fn look_before_the_lock(&self, at: &WorkingFolder) -> Result<(), RecordError> {
        let has_it = match self.known(at)? {
            Known::This(record) => {
                let project = Project::read(&self.directory(&record))?;
                project.is_some_and(|project| !project.first_commits.is_empty())
            }
            Known::New { .. } => false,
        };
        if !has_it {
            at.first_commit();
        }
        Ok(())
    }

    /// The caller holds the lock. The marks come before the record: if the program ends between
    /// them they name one that never was, which is as if it had been deleted.
    fn found_or_begun(&self, at: &WorkingFolder) -> Result<(RecordId, ViewId), RecordError> {
        let ids = self.ids()?;
        let was_marked = at.records()?.iter().any(|record| ids.contains(record));
        let record = match self.known(at)? {
            Known::This(record) => record,
            Known::New { .. } => RecordId(drawn()?),
        };
        let dir = self.directory(&record);
        let known = Project::read(&dir)?;
        let mut project = known.clone().unwrap_or_default();
        let view = at.mark(&record, &mut project)?;
        make_directory(&dir)?;
        if known.as_ref() != Some(&project) {
            project.write(&dir)?;
        }
        if !was_marked {
            self.note_where_it_was(at, &record)?;
        }
        Ok((record, view))
    }

    /// A repository that could not be marked leaves its record when it gets another address.
    /// That record is told of it, as of a marked one: else it would still take a clone of what
    /// the repository was.
    fn note_where_it_was(&self, at: &WorkingFolder, now: &RecordId) -> Result<(), RecordError> {
        for (record, project) in self.projects(&self.ids()?)? {
            let left = project.filter(|project| record != *now && at.is_listed_in(project));
            if let Some(mut project) = left {
                at.leave(&mut project);
                project.write(&self.directory(&record))?;
            }
        }
        Ok(())
    }

    fn known(&self, at: &WorkingFolder) -> Result<Known, RecordError> {
        let ids = self.ids()?;
        if let Some(record) = at.records()?.into_iter().find(|id| ids.contains(id)) {
            return Ok(Known::This(record));
        }
        let projects = self.projects(&ids)?;
        let of_marks = at.records_of_marks()?;
        let of_a_clone = of_a_clone(at, &of_marks, &projects);
        if let Some(record) = of_a_clone.or_else(|| of_no_git(at, &projects)) {
            return Ok(Known::This(record));
        }
        let is_alike = |(record, project): &&(RecordId, Option<Project>)| match project {
            Some(project) => of_marks.contains(record) || at.is_like(project),
            // Nothing says whose it is.
            None => self.file(record).exists(),
        };
        let alike = projects.iter().filter(is_alike);
        Ok(Known::New {
            alike: alike.map(|(record, _)| *record).collect(),
        })
    }

    /// The records that are there, by id.
    fn ids(&self) -> Result<Vec<RecordId>, RecordError> {
        let entries = match std::fs::read_dir(&self.folder) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut ids = Vec::new();
        for entry in entries {
            let entry = entry?;
            let id = entry.file_name().to_str().and_then(RecordId::from_hex);
            ids.extend(id.filter(|_| entry.path().is_dir()));
        }
        ids.sort();
        Ok(ids)
    }

    /// By what each project is known.
    fn projects(&self, ids: &[RecordId]) -> Result<Projects, RecordError> {
        let read = |id: &RecordId| Ok((*id, Project::read(&self.directory(id))?));
        ids.iter().map(read).collect()
    }

    fn directory(&self, record: &RecordId) -> PathBuf {
        self.folder.join(record.to_hex())
    }

    fn file(&self, record: &RecordId) -> PathBuf {
        self.directory(record).join("record.db")
    }
}

type Projects = Vec<(RecordId, Option<Project>)>;

/// The one record that a clone, or a copy, is surely of. One that was in a record before is
/// never put in another without a word: as when its Git folder cannot be written and its
/// address is another one now, or was put back from a copy and moved.
fn of_a_clone(at: &WorkingFolder, of_marks: &[RecordId], projects: &Projects) -> Option<RecordId> {
    let all = |is_one: &dyn Fn(&RecordId, &Project) -> bool| -> Vec<RecordId> {
        let those = listed(projects).filter(|(record, project)| is_one(record, project));
        those.map(|(record, _)| *record).collect()
    };
    let sure = all(&|record, project| at.is_surely_of(record, project));
    let listed_in = all(&|_, project| at.is_listed_in(project));
    let named = all(&|record, _| of_marks.contains(record));
    let before = [listed_in, named]
        .into_iter()
        .find(|those| !those.is_empty());
    let is_possible = |record: &&RecordId| before.as_ref().is_none_or(|b| b.contains(record));
    let mut possible = sure.iter().filter(is_possible);
    possible
        .next()
        .filter(|_| possible.next().is_none())
        .copied()
}

/// The record of a folder without Git.
fn of_no_git(at: &WorkingFolder, projects: &Projects) -> Option<RecordId> {
    if at.has_git() {
        return None;
    }
    let known = |(record, project): (&RecordId, &Project)| {
        let folder = project.folder_at(&at.place, false)?;
        Some((*record, folder.place.is_surely(&at.place)))
    };
    let known: Vec<(RecordId, bool)> = listed(projects).filter_map(known).collect();
    let itself = known.iter().find(|(_, is_itself)| *is_itself);
    itself.or(known.first()).map(|(record, _)| *record)
}

fn listed(projects: &Projects) -> impl Iterator<Item = (&RecordId, &Project)> {
    let listed = projects.iter();
    listed.filter_map(|(record, project)| Some((record, project.as_ref()?)))
}
