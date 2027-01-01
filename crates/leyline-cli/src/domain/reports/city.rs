//! What `city` is given of what `diff` found about the dependency half: the reach, as the
//! city crate takes it, with the causes and the lists as `diff` writes them; and the
//! lines of the tables of names, by address.

use std::collections::BTreeSet;

use sorcerer_leyline_city::domain::layout::{Line, Lines, Reach, ReachLanguage, User};
use sorcerer_leyline_deps::domain::lines::lines;
use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::domain::through::{Affected, Cause, Through};
use sorcerer_leyline_deps::domain::tree::NotCovered;
use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::semantic_diff::SemanticDiff;
use sorcerer_leyline_lang::domain::address::address;

use crate::domain::file_not_covered::files_not_covered;
use crate::domain::questions::worktree::Worktree;
use crate::domain::reports::deps_half::HalfOf;
use crate::domain::reports::diff::{AtFolder, AtHead, Entry, Half};

/// How the reach was found, between two commits.
const MEANING: &str = "meaning";
/// How the reach was found, from HEAD to the working folder.
const USES_AT_HEAD: &str = "uses_at_head";

/// Which end a language's files not covered are read from.
#[derive(Clone, Copy)]
enum NotCoveredAt {
    /// Between two commits: the second end's.
    SecondEnd,
    /// At the working folder: HEAD's, whose uses are followed.
    Head,
}

/// What the dependency half found, as the city takes it. A half not asked is taken as
/// between two commits with nothing changed through a dependency (`city` never has one:
/// it asks the half or does not call this).
pub(crate) fn reach_of(half: Half) -> Reach {
    let at = match half {
        Half::Folder(_) => NotCoveredAt::Head,
        Half::NotAsked { .. } | Half::Commits { .. } => NotCoveredAt::SecondEnd,
    };
    let languages = half
        .languages()
        .into_iter()
        .map(|entry| reach_language(entry, at))
        .collect();
    match half {
        Half::NotAsked { .. } => between_commits(None, languages),
        Half::Commits { through, .. } => between_commits(through, languages),
        Half::Folder(folder) => at_the_folder(folder, languages),
    }
}

/// The reach between two commits, from what changed through a dependency, if anything.
fn between_commits(through: Option<Through>, languages: Vec<ReachLanguage>) -> Reach {
    let (causes, unattributed) = match through {
        Some(through) => (through.causes, through.unattributed),
        None => (Vec::new(), Vec::new()),
    };
    Reach {
        basis: MEANING.to_string(),
        causes: causes_of(causes),
        unattributed: addresses(unattributed),
        cannot_speak_for: Vec::new(),
        languages,
        inputs_changed: Vec::new(),
    }
}

/// The reach from HEAD to the working folder, along HEAD's uses.
fn at_the_folder(folder: AtFolder, languages: Vec<ReachLanguage>) -> Reach {
    let (causes, unattributed, cannot_speak_for) = match folder.through {
        Some(through) => (
            through.causes,
            through.unattributed,
            through.cannot_speak_for,
        ),
        None => (Vec::new(), Vec::new(), Vec::new()),
    };
    Reach {
        basis: USES_AT_HEAD.to_string(),
        causes: causes_of(causes),
        unattributed: addresses(unattributed),
        cannot_speak_for,
        languages,
        inputs_changed: folder.inputs_changed,
    }
}

/// Each cause with the definitions under it, in `diff`'s order.
fn causes_of(causes: Vec<Cause>) -> Vec<(String, Vec<User>)> {
    causes
        .into_iter()
        .map(|c| (c.cause, users(c.definitions)))
        .collect()
}

/// The addresses of `list`, in its order.
fn addresses(list: Vec<Affected>) -> Vec<String> {
    list.into_iter().map(|a| a.address).collect()
}

/// The definitions of `list` as users of a cause, in its order.
fn users(list: Vec<Affected>) -> Vec<User> {
    list.into_iter()
        .map(|a| User {
            address: a.address,
            direct: a.direct,
            through: a.through,
        })
        .collect()
}

/// A language's entry of the dependency half, as the city takes it: what `diff` writes of
/// it, with the paths of the files not covered at the end `at` names (none when that end
/// has no half).
fn reach_language(entry: Entry<'_>, at: NotCoveredAt) -> ReachLanguage {
    let (names, unresolved) = match entry.half {
        HalfOf::Had(deps) => {
            let (names, unresolved) = deps.graph.totals();
            (Some(names), Some(unresolved))
        }
        _ => (None, None),
    };
    let not_covered = match at {
        NotCoveredAt::SecondEnd => match entry.half {
            HalfOf::Had(deps) => paths(&deps.not_covered),
            _ => Vec::new(),
        },
        NotCoveredAt::Head => match (entry.from, &entry.half) {
            (Some(at_from), _) => paths(&at_from.not_covered),
            (None, HalfOf::AtHead(places)) => files_not_covered(places)
                .into_iter()
                .map(|f| f.path)
                .collect(),
            (None, _) => Vec::new(),
        },
    };
    ReachLanguage {
        language: entry.language.to_string(),
        status: entry.half.status().to_string(),
        reason: entry.half.reason(),
        names,
        unresolved,
        not_covered,
    }
}

/// The paths of `files`, in the order recorded.
fn paths(files: &[NotCovered]) -> Vec<String> {
    files.iter().map(|f| f.path.clone()).collect()
}

/// The lines of the later commit, as the city takes them: those of `tables`
/// ([`lines_of`]), and, as things whose uses are not known, every definition of `defs`,
/// the later commit's, in a language of `not_had`, whose half was had but whose table
/// could not be. `not_yet` is sorted, each once.
pub(crate) fn later_lines_of(tables: &[&Places], not_had: &[&str], defs: &[DefAt]) -> Lines {
    let mut all = lines_of(tables);
    all.not_yet.extend(
        defs.iter()
            .filter(|d| not_had.contains(&d.language.as_str()))
            .map(|d| address(&d.path, &d.def.name)),
    );
    all.not_yet.sort();
    all.not_yet.dedup();
    all
}

/// The lines at the working folder, as the city takes them: those of HEAD's tables that
/// `folder` had ([`lines_of`]), each end written at its address in the folder, a line or
/// a count of names not followed with an end the folder removed left out. Not certain:
/// each definition a line starts at whose text `diff`, the folder's, gives as changed, or
/// that the reach cannot speak for. Not yet: the definitions `diff` gives as added in a
/// file of a language whose table was had, and those of a file HEAD's table did not
/// cover that the folder still has. Both sorted, each once. An added definition of a
/// language with no table is not there: like every thing of its language, whose reach
/// is not known, it will have no lines.
pub(crate) fn folder_lines_of(folder: &AtFolder, diff: &SemanticDiff) -> Lines {
    let w = &folder.worktree;
    let (had, tables): (Vec<&str>, Vec<&Places>) = folder
        .languages
        .iter()
        .filter_map(|(language, at_head)| match at_head {
            AtHead::Had(places) => Some((*language, places)),
            AtHead::NoFile | AtHead::NotHad(_) => None,
        })
        .unzip();
    let heads = lines_of(&tables);
    let between: Vec<Line> = heads
        .between
        .into_iter()
        .filter_map(|l| {
            Some(Line {
                from: w.here(&l.from)?,
                to: w.here(&l.to)?,
                ..l
            })
        })
        .collect();
    let unsure: BTreeSet<&str> = diff
        .changed
        .iter()
        .map(|c| c.address.as_str())
        .chain(
            folder
                .through
                .iter()
                .flat_map(|t| &t.cannot_speak_for)
                .map(String::as_str),
        )
        .collect();
    let mut not_certain: Vec<String> = between
        .iter()
        .map(|l| &l.from)
        .filter(|from| unsure.contains(from.as_str()))
        .cloned()
        .collect();
    not_certain.sort();
    not_certain.dedup();
    let mut not_yet: Vec<String> = heads
        .not_yet
        .iter()
        .filter_map(|head| w.here(head))
        .chain(
            diff.added
                .iter()
                .filter(|here| of_a_table(w, &had, here))
                .cloned(),
        )
        .collect();
    not_yet.sort();
    not_yet.dedup();
    Lines {
        unfollowed: heads
            .unfollowed
            .into_iter()
            .filter_map(|(head, count)| Some((w.here(&head)?, count)))
            .collect(),
        between,
        not_certain,
        not_yet,
    }
}

/// Whether the folder's definition at `here` is in a file of a language of `had`.
fn of_a_table(w: &Worktree, had: &[&str], here: &str) -> bool {
    w.def(here)
        .is_some_and(|(_, file, _)| had.contains(&file.language.name))
}

/// The lines of `tables`, one table for each language, as the city takes them: each
/// definition written as its address in its own table, the tables' lines one after the
/// other in the order given. No two tables name one pair, since an address is of one
/// file and a file of one language. The definitions of a file the indexer did not
/// analyse are in `not_yet`, in the table's order: what they use is not known. Nothing
/// is marked not certain.
pub(crate) fn lines_of(tables: &[&Places]) -> Lines {
    let mut all = Lines::default();
    for places in tables {
        let found = lines(places);
        let address = |id| places.defs[id as usize].address.clone();
        all.not_yet.extend(
            places
                .defs
                .iter()
                .filter(|d| places.files[d.file as usize].not_covered.is_some())
                .map(|d| d.address.clone()),
        );
        all.between.extend(found.lines.into_iter().map(|l| Line {
            from: address(l.from),
            to: address(l.to),
            call: l.counts.call,
            inherits: l.counts.inherits,
            other: l.counts.other,
            import: l.counts.import,
            implied: l.implied,
        }));
        all.unfollowed.extend(
            found
                .unfollowed
                .into_iter()
                .map(|(id, count)| (address(id), count)),
        );
    }
    all
}
