//! One working folder as it is on the disk now, beside what a record knows of its project.

use std::path::Path;

use sorcerer_leyline_platform::paths::canonical;

use super::files::drawn;
use super::git::{Git, address_at};
use super::marks::Marks;
use super::place::Place;
use super::project::{KnownFolder, Project};
use crate::domain::ids::{RecordId, ViewId};
use crate::error::RecordError;

pub(super) struct WorkingFolder {
    pub place: Place,
    git: Option<Git>,
}

impl WorkingFolder {
    pub fn at(root: &Path) -> Result<WorkingFolder, RecordError> {
        let root = canonical(root)?;
        Ok(WorkingFolder {
            place: Place::of(&root),
            git: Git::of(&root)?,
        })
    }

    pub fn has_git(&self) -> bool {
        self.git.is_some()
    }

    pub fn first_commit(&self) -> Option<&str> {
        self.git.as_ref()?.first_commit()
    }

    fn address(&self) -> Option<String> {
        self.git.as_ref()?.address()
    }

    /// The records that its repository itself is marked with, the newest first.
    pub fn records(&self) -> Result<Vec<RecordId>, RecordError> {
        let of_git = |git: &Git| Ok(git.marks()?.of(&git.place));
        self.git.as_ref().map_or(Ok(Vec::new()), of_git)
    }

    /// The records that its marks name, also those that came with a copy.
    pub fn records_of_marks(&self) -> Result<Vec<RecordId>, RecordError> {
        let of_git = |git: &Git| Ok(git.marks()?.records());
        self.git.as_ref().map_or(Ok(Vec::new()), of_git)
    }

    /// Whether a clone is of this project by itself: all that the project was ever known by is
    /// one first commit and one address, and both are this folder's. A folder of the project
    /// that is still there has the address yet: a clone of a template may have got its own
    /// since it was last opened.
    pub fn is_surely_of(&self, record: &RecordId, project: &Project) -> bool {
        let ([first], [Some(address)]) = (&project.first_commits[..], &project.addresses[..])
        else {
            return false;
        };
        let mut repositories = project.folders.iter().filter_map(|f| f.repository.as_ref());
        self.address().as_ref() == Some(address)
            && self.first_commit() == Some(first)
            && repositories.all(|known| has_no_other_address(known, record, address))
    }

    /// Whether the project was ever known by something that this folder has too.
    pub fn is_like(&self, project: &Project) -> bool {
        let first = self.first_commit();
        let address = self.address();
        let (mut firsts, mut folders) = (project.first_commits.iter(), project.folders.iter());
        firsts.any(|f| Some(f.as_str()) == first)
            || address.is_some() && project.addresses.contains(&address)
            || folders.any(|f| f.place.path == self.place.path || f.place.is_surely(&self.place))
            || self.is_listed_in(project)
    }

    /// Marks the folder with a record that it has now, and notes what it is known by. Where no
    /// mark can be written, a clone that is surely the project's finds the record again, and
    /// any other is refused.
    pub fn mark(&self, record: &RecordId, project: &mut Project) -> Result<ViewId, RecordError> {
        if let Some(git) = &self.git
            && let Err(why) = git.add_mark(record)?
            && !git.marks()?.of(&git.place).contains(record)
            && (self.first_commit().is_none() || self.address().is_none())
        {
            let folder = self.place.path.on_the_disk().unwrap_or_default();
            let folder = folder.display().to_string();
            return Err(RecordError::NoMark { folder, why });
        }
        // Its own view, or the one of what was last at its path, as of a project that was
        // deleted and cloned anew.
        let view = match project.folder_at(&self.place, self.has_git()) {
            Some(known) => known.view,
            None => ViewId(drawn()?),
        };
        self.note_in(project);
        project.put_folder(KnownFolder {
            place: self.place.clone(),
            view,
            repository: self.git.as_ref().map(|git| git.place.clone()),
        });
        Ok(view)
    }

    /// Whether the project's list has this very repository.
    pub fn is_listed_in(&self, project: &Project) -> bool {
        let mut folders = project.folders.iter();
        folders.any(|folder| self.has_repository_of(folder))
    }

    /// Takes this repository out of the project that it has left, and notes there what it is
    /// known by now. It could not be marked then, and has another address or first commit now.
    pub fn leave(&self, project: &mut Project) {
        self.note_in(project);
        project
            .folders
            .retain(|folder| !self.has_repository_of(folder));
    }

    fn has_repository_of(&self, folder: &KnownFolder) -> bool {
        let both = self.git.as_ref().zip(folder.repository.as_ref());
        both.is_some_and(|(git, known)| known.is(&git.place))
    }

    /// Notes what a folder with Git is known by now: its address, and its first commit if that
    /// was looked for. That of a marked one is not looked for again, as a long history takes a
    /// while.
    fn note_in(&self, project: &mut Project) {
        let Some(git) = &self.git else {
            return;
        };
        let address = git.address();
        if !project.addresses.contains(&address) {
            project.addresses.push(address);
        }
        let first = git.first_commit_if_known().map(str::to_string);
        let is_new = |first: &String| !project.first_commits.contains(first);
        if let Some(first) = first.filter(is_new) {
            project.first_commits.push(first);
        }
    }
}

/// Whether a repository of the project has the address yet, or is no longer where it was.
/// Another that is there by now says nothing, unless it is marked as the project's.
fn has_no_other_address(known: &Place, record: &RecordId, address: &String) -> bool {
    let there = known
        .path
        .on_the_disk()
        .and_then(|dir| canonical(&dir).ok());
    let Some(dir) = there else {
        return true;
    };
    let now = Place::of(&dir);
    let is_marked = Marks::in_folder(&dir).is_ok_and(|marks| marks.of(&now).contains(record));
    let is_gone = known.is_surely_not(&now) && !is_marked;
    is_gone || address_at(&dir).as_ref() == Some(address)
}
