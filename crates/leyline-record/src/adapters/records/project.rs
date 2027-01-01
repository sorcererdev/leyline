//! `project.json`, beside each record: by what its project is known again.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

use super::files::replace;
use super::place::Place;
use crate::domain::ids::ViewId;
use crate::error::RecordError;

/// The file's format. What a later one adds would be lost by a program that does not know of
/// it, so whatever is added is a new number.
const FORMAT: u32 = 1;

#[derive(Clone, PartialEq, Eq, Default, Serialize, Deserialize, Debug)]
pub(super) struct Project {
    /// Git's ids of all that were found.
    pub first_commits: Vec<String>,
    /// All that its folders with Git ever had: [`mark_of`](super::address::mark_of), and
    /// `None` for one that was opened without an address.
    pub addresses: Vec<Option<String>>,
    /// Each folder once, each path once and each view once.
    pub folders: Vec<KnownFolder>,
}

/// A working folder of the project, as it was when it was last opened.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub(super) struct KnownFolder {
    pub place: Place,
    #[serde(serialize_with = "as_hex", deserialize_with = "from_hex")]
    pub view: ViewId,
    /// Its Git folder, the one that worktrees share.
    pub repository: Option<Place>,
}

#[derive(Deserialize)]
struct Stamp {
    format: u32,
}

#[derive(Serialize)]
struct Stamped<'p> {
    format: u32,
    #[serde(flatten)]
    project: &'p Project,
}

impl Project {
    /// What is known of the project whose record is in `dir`. `None` where nothing says it, as
    /// when a program ended before it did.
    pub fn read(dir: &Path) -> Result<Option<Project>, RecordError> {
        let file = file_in(dir);
        let bad = |why: String| RecordError::BadList {
            file: file.display().to_string(),
            why,
        };
        let bytes = match std::fs::read(&file) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) if e.kind() == ErrorKind::PermissionDenied => return Err(bad(e.to_string())),
            Err(e) => return Err(e.into()),
        };
        let damaged = |e: serde_json::Error| bad(e.to_string());
        let stamp: Stamp = serde_json::from_slice(&bytes).map_err(damaged)?;
        if stamp.format > FORMAT {
            return Err(RecordError::Newer {
                file: file.display().to_string(),
                format: stamp.format,
                known: FORMAT,
            });
        }
        serde_json::from_slice(&bytes).map(Some).map_err(damaged)
    }

    pub fn write(&self, dir: &Path) -> Result<(), RecordError> {
        let stamped = Stamped {
            format: FORMAT,
            project: self,
        };
        let mut text = serde_json::to_vec_pretty(&stamped).map_err(std::io::Error::from)?;
        text.push(b'\n');
        replace(&file_in(dir), &text)
    }

    /// The folder that is this one. One with Git can also be another than was at its path, as
    /// a project that was deleted and cloned anew: that it is of this project is known by more.
    pub fn folder_at(&self, place: &Place, has_git: bool) -> Option<&KnownFolder> {
        let alike = || {
            let folders = self.folders.iter();
            folders.filter(|folder| folder.repository.is_some() == has_git)
        };
        let itself = alike().find(|folder| folder.place.is_surely(place));
        let is_at_its_path = |folder: &&KnownFolder| {
            folder.place.path == place.path && (has_git || folder.place.is(place))
        };
        itself.or_else(|| alike().find(is_at_its_path))
    }

    /// Puts a folder in place of what was known of it and of its path.
    pub fn put_folder(&mut self, folder: KnownFolder) {
        if !self.folders.contains(&folder) {
            let is_other = |old: &KnownFolder| {
                old.place.path != folder.place.path
                    && !old.place.is_surely(&folder.place)
                    && old.view != folder.view
            };
            self.folders.retain(is_other);
            self.folders.push(folder);
        }
    }
}

fn file_in(dir: &Path) -> PathBuf {
    dir.join("project.json")
}

fn as_hex<S: Serializer>(view: &ViewId, to: S) -> Result<S::Ok, S::Error> {
    to.serialize_str(&view.to_hex())
}

fn from_hex<'de, D: Deserializer<'de>>(from: D) -> Result<ViewId, D::Error> {
    let hex = String::deserialize(from)?;
    ViewId::from_hex(&hex).ok_or_else(|| D::Error::custom("a view is 32 hex characters"))
}
