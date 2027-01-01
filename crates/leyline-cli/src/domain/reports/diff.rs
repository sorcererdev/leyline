//! What `diff` answers: the semantic diff between two revisions, and about the dependency
//! half, each language's half at both ends and what changed through a dependency.

use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::domain::through::Through;
use sorcerer_leyline_deps::domain::tree::TreeDeps;
use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::semantic_diff::SemanticDiff;

use crate::domain::questions::worktree::Worktree;
use crate::domain::reports::deps_half::HalfOf;
use crate::domain::through_folder::FolderThrough;

/// The reason of a language's entry that has a file in the folder and none at HEAD.
pub(crate) const NO_FILE_AT_HEAD: &str = "no file of the language at HEAD";

/// Why the dependency half is skipped in a diff from another revision than HEAD to the
/// working folder, when `--no-deps` was not given: the reason of each entry `skipped`.
pub(crate) const ONLY_FROM_HEAD: &str = "looked for in the working folder only from HEAD";

/// The why of a file a `diff` leaves out of one end because it is not covered at the
/// other (indexer-failures design, 6.5).
pub(crate) const TO_MATCH: &str = "left out to match the other revision";

/// What a diff found.
pub(crate) struct Diffed {
    pub(crate) from: CommitId,
    pub(crate) to: CommitId,
    /// The semantic diff from `from` to `to`.
    pub(crate) diff: SemanticDiff,
    /// What was found about the dependency half, an overlay that changes nothing of
    /// `diff`.
    pub(crate) half: Half,
}

/// Per language with a file at either end, in name order: its dependency half at both
/// ends, the first end's first, or why one end has none.
pub(crate) type Ends = Vec<(&'static str, Result<(TreeDeps, TreeDeps), Unavailable>)>;

/// What a diff found about the dependency half.
pub(crate) enum Half {
    /// Not asked: each language with a file at either end, in name order, with what it
    /// has instead (`--no-deps` was given, or there is no indexer), and why.
    NotAsked {
        languages: Vec<(&'static str, Unavailable)>,
        why: NotAsked,
    },
    /// Between two commits: each language's halves, and what changed through a
    /// dependency in every language with the half at both ends; none when no language
    /// has.
    Commits {
        ends: Ends,
        through: Option<Through>,
    },
    /// From HEAD to the working folder, along HEAD's uses.
    Folder(AtFolder),
}

/// Why the dependency half was not asked.
#[derive(Clone, Copy)]
pub(crate) enum NotAsked {
    /// `--no-deps`, between two commits.
    NoDeps,
    /// `--no-deps`, to the working folder.
    NoDepsAtTheFolder,
    /// To the working folder from another revision than HEAD.
    OnlyFromHead,
}

/// A language's entry of a diff's dependency half.
pub(crate) struct Entry<'a> {
    pub(crate) language: &'static str,
    /// The half as the answer gives it: between two commits, the second end's.
    pub(crate) half: HalfOf<'a>,
    /// Between two commits, when both ends have the half: the first end's, whose files
    /// not covered the answer gives too.
    pub(crate) from: Option<&'a TreeDeps>,
}

impl Half {
    /// Each language's entry, in name order.
    pub(crate) fn languages(&self) -> Vec<Entry<'_>> {
        let entry = |language, half, from| Entry {
            language,
            half,
            from,
        };
        match self {
            Half::NotAsked { languages, why } => languages
                .iter()
                .map(|(language, instead)| {
                    let half = match (why, instead) {
                        (NotAsked::OnlyFromHead, Unavailable::Skipped) => {
                            HalfOf::LeftOut(ONLY_FROM_HEAD)
                        }
                        _ => HalfOf::NotHad(instead),
                    };
                    entry(language, half, None)
                })
                .collect(),
            Half::Commits { ends, .. } => ends
                .iter()
                .map(|(language, both)| match both {
                    Ok((at_from, at_to)) => entry(language, HalfOf::Had(at_to), Some(at_from)),
                    Err(why) => entry(language, HalfOf::NotHad(why), None),
                })
                .collect(),
            Half::Folder(at) => at
                .languages
                .iter()
                .map(|(language, at_head)| entry(language, at_head.half(), None))
                .collect(),
        }
    }
}

/// The dependency half of a diff from HEAD to the working folder.
pub(crate) struct AtFolder {
    /// One entry for each language with a file at HEAD or in the folder, in name order.
    pub(crate) languages: Vec<(&'static str, AtHead)>,
    /// None when no language's table at HEAD was had.
    pub(crate) through: Option<FolderThrough>,
    /// The files shown to an indexer that differ from HEAD, sorted.
    pub(crate) inputs_changed: Vec<String>,
    /// The folder as the reach read it: where each of HEAD's definitions is in it. The
    /// city draws HEAD's lines by it; `diff` writes none of it. Boxed, as it is large
    /// beside the other kinds of half.
    pub(crate) worktree: Box<Worktree>,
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
