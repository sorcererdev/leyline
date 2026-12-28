//! What a language's dependency half is for an answer, as data: the command line makes
//! its JSON entry and its `Dependencies:` line.

use sorcerer_leyline_deps::domain::config::config_of;
use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::domain::tree::TreeDeps;
use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_lang::domain::registry::Language;

/// A language's name and its dependency half at a commit, or why it has none.
pub(crate) type LanguageHalf = (&'static str, Result<TreeDeps, Unavailable>);

/// What a language's half is for an answer, borrowed from what the command had.
pub(crate) enum HalfOf<'a> {
    /// Had, with what the index and the engine say.
    Had(&'a TreeDeps),
    /// At the working folder, not had: HEAD's table of names was, whose uses are followed.
    AtHead(&'a Places),
    /// Not had, and why.
    NotHad(&'a Unavailable),
    /// Not had, for a reason of the command's own, a sentence its answer carries: `show`
    /// of a definition the half does not hold, or at the working folder.
    NotHadFor(&'a str),
    /// Left out, for a reason of the command's own its answer carries: a language with no
    /// file at HEAD, at the working folder.
    LeftOut(&'a str),
}

/// What a language has instead of the dependency half under `--no-deps`.
pub(crate) fn skipped(language: &Language) -> Unavailable {
    match config_of(language) {
        Some(_) => Unavailable::Skipped,
        None => Unavailable::NoIndexer,
    }
}
