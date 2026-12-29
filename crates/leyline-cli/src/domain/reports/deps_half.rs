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

/// The reason of a language's entry at the working folder when HEAD's table was had.
const HEAD_REASON: &str = "the working folder is not indexed: the uses of HEAD are followed";

impl HalfOf<'_> {
    /// The status of the language's entry, as its JSON carries it: `ok` when had, `head`
    /// when HEAD's table was, `skipped` when left out, else what `why` says (`none`,
    /// `skipped` or `unavailable`).
    pub(crate) fn status(&self) -> &'static str {
        match self {
            HalfOf::Had(_) => "ok",
            HalfOf::AtHead(_) => "head",
            HalfOf::NotHad(why) => why.status(),
            HalfOf::NotHadFor(_) => "unavailable",
            HalfOf::LeftOut(_) => "skipped",
        }
    }

    /// The reason of the language's entry, as its JSON carries it: none when had.
    pub(crate) fn reason(&self) -> Option<String> {
        match self {
            HalfOf::Had(_) => None,
            HalfOf::AtHead(_) => Some(HEAD_REASON.to_string()),
            HalfOf::NotHad(why) => Some(why.reason()),
            HalfOf::NotHadFor(why) | HalfOf::LeftOut(why) => Some(why.to_string()),
        }
    }
}

/// What a language has instead of the dependency half under `--no-deps`.
pub(crate) fn skipped(language: &Language) -> Unavailable {
    match config_of(language) {
        Some(_) => Unavailable::Skipped,
        None => Unavailable::NoIndexer,
    }
}
