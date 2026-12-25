//! A tree's files of a language in path order, and what of it was skipped.

use sorcerer_leyline_lang::domain::registry::Language;

use crate::domain::git::TreeFile;

/// Indexable files in path order, and the summary's counts of skipped entries.
pub struct LanguageFiles {
    /// Each file and its language.
    pub files: Vec<(TreeFile, &'static Language)>,
    /// The paths of the files of a language that are not read, sorted: those over the
    /// size limit, ignored, not UTF-8 (in their lossy form) or symbolic links.
    pub unread: Vec<String>,
    pub(crate) large: u32,
    pub(crate) non_utf8: u32,
    pub(crate) symlinks: u32,
    pub(crate) submodules: u32,
    pub(crate) ignored: u32,
}
