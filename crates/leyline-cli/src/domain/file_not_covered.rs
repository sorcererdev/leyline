//! A file the engine reads that the indexer was not shown, and why: as every answer that
//! lists such files writes it.

use serde::Serialize;
use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::domain::tree::NotCovered;

/// A file the engine reads that the indexer was not shown, by its path from the tree's
/// root, and why, in one line.
#[derive(Serialize)]
pub(crate) struct FileNotCovered {
    pub(crate) path: String,
    pub(crate) why: String,
}

impl From<&NotCovered> for FileNotCovered {
    fn from(file: &NotCovered) -> FileNotCovered {
        FileNotCovered {
            path: file.path.clone(),
            why: file.why.clone(),
        }
    }
}

/// The files of `places` the indexer was not shown, and why.
pub(crate) fn files_not_covered(places: &Places) -> Vec<FileNotCovered> {
    places
        .files
        .iter()
        .filter_map(|f| {
            f.not_covered.as_ref().map(|why| FileNotCovered {
                path: f.path.clone(),
                why: why.clone(),
            })
        })
        .collect()
}
