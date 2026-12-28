//! What `diff` answers about the dependency half: each language's half, and what changed
//! through a dependency.

use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::domain::unavailable::Unavailable;

use crate::domain::reports::deps_half::HalfOf;
use crate::domain::through_folder::FolderThrough;

/// The reason of a language's entry that has a file in the folder and none at HEAD.
pub(crate) const NO_FILE_AT_HEAD: &str = "no file of the language at HEAD";

/// The dependency half of a diff from HEAD to the working folder.
pub(crate) struct AtFolder {
    /// One entry for each language with a file at HEAD or in the folder, in name order.
    pub(crate) languages: Vec<(&'static str, AtHead)>,
    /// None when no language's table at HEAD was had.
    pub(crate) through: Option<FolderThrough>,
    /// The files shown to an indexer that differ from HEAD, sorted.
    pub(crate) inputs_changed: Vec<String>,
}

/// What a language has at HEAD, for a diff from HEAD to the working folder.
pub(crate) enum AtHead {
    /// No file of the language at HEAD: its table is not asked.
    NoFile,
    /// HEAD's table of names, whose uses are followed.
    Had(Places),
    /// HEAD's table cannot be had, and why.
    NotHad(Unavailable),
}

impl AtHead {
    /// The language's half as the answer gives it.
    pub(crate) fn half(&self) -> HalfOf<'_> {
        match self {
            AtHead::NoFile => HalfOf::LeftOut(NO_FILE_AT_HEAD),
            AtHead::Had(places) => HalfOf::AtHead(places),
            AtHead::NotHad(why) => HalfOf::NotHad(why),
        }
    }
}
