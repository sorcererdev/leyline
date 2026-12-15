//! What the working folder's edits reach: the dependency half of a diff from HEAD to the
//! folder, found by following HEAD's uses back from the definitions the folder edited,
//! with the definitions the answer cannot speak for. The folder is not indexed.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::{Affected, Cause, DefId, Places, Settled, TextId, walk_back};
use sorcerer_leyline_history::{CommitId, SemanticDiff};
use sorcerer_leyline_store::SqliteStore;

use super::Tables;
use super::folder::Worktree;
use crate::deps::{
    DepsArgs, DepsFile, head_json, language_places, languages_at, said_when_missing,
    unavailable_json, without_json,
};
use crate::render::DepLanguageJson;
use crate::{Env, Failure};

/// The reason of a language's entry that has a file in the folder and none at HEAD.
const NO_FILE_AT_HEAD: &str = "no file of the language at HEAD";

/// What following HEAD's uses back from the folder's edits found.
pub(crate) struct FolderThrough {
    pub(crate) total: u32,
    /// By `affected`, most first, then by `cause`: as a commit's.
    pub(crate) causes: Vec<Cause>,
    /// By address. `resolves_differently` is false and is not written.
    pub(crate) unattributed: Vec<Affected>,
    /// Sorted, each once.
    pub(crate) cannot_speak_for: Vec<String>,
}

/// The dependency half of a diff from HEAD to the working folder.
pub(crate) struct AtFolder {
    /// One entry for each language with a file at HEAD or in the folder, in name order.
    pub(crate) languages: Vec<DepLanguageJson>,
    /// None when no language's table at HEAD was had.
    pub(crate) through: Option<FolderThrough>,
    pub(crate) inputs_changed: Vec<String>,
}

/// The dependency half of `diff`, from `base`, the folder's base, to `folder`, whose step
/// `store` has indexed. Each language with a file at HEAD has its table at HEAD asked;
/// one that cannot be had is said in its entry, and, when there is something to do,
/// on stderr as `users --at WORKTREE` would fail with it; only a failure of the asking
/// fails the command. The folder is read as the folder's `users` reads it, and the uses of
/// each table had are followed back from the definitions the folder added or changed,
/// and, apart, from those the answer cannot speak for.
pub(crate) fn diff_at_folder(
    env: &Env,
    store: &SqliteStore,
    base: &CommitId,
    folder: &CommitId,
    diff: &SemanticDiff,
    args: &DepsArgs,
) -> Result<AtFolder, Failure> {
    let at_head = languages_at(env, base)?;
    let mut all = at_head.clone();
    all.extend(languages_at(env, folder)?);
    let mut deps = DepsFile::new(env);
    // Built here, not by `tables`, which fails on a half that cannot be had. No target is
    // found in these tables, so `without_indexer`, which only `find` reads, means nothing.
    let mut tables = Tables {
        tables: Vec::new(),
        languages: Vec::new(),
        without_indexer: false,
    };
    let mut languages = Vec::new();
    for language in all.into_values() {
        if !at_head.contains_key(language.name) {
            let reason = NO_FILE_AT_HEAD.to_string();
            languages.push(without_json(language.name, "skipped", reason));
            continue;
        }
        match language_places(env, &mut deps, base, language, args, false)? {
            Ok(table) => {
                languages.push(head_json(language.name, &table.places));
                tables.tables.push(table.places);
                tables.languages.push(language.name);
            }
            Err(why) => {
                // What a question at the folder would fail with, and its advice.
                if let Some(said) = said_when_missing(language.name, "HEAD", &why) {
                    eprintln!("{said}");
                }
                languages.push(unavailable_json(language.name, &why));
            }
        }
    }
    let mut w = Worktree::of(env, store, folder, diff)?;
    w.widen(env, &tables)?;
    w.compare_inputs(env, &tables.languages)?;
    let through = (!tables.tables.is_empty()).then(|| reached(&w, &tables, diff));
    Ok(AtFolder {
        languages,
        through,
        inputs_changed: w.inputs_changed,
    })
}

/// What the folder's edits reach along the uses of `tables`, merged over the tables.
fn reached(w: &Worktree, tables: &Tables, diff: &SemanticDiff) -> FolderThrough {
    let starting: BTreeSet<&str> = diff
        .added
        .iter()
        .map(String::as_str)
        .chain(diff.changed.iter().map(|c| c.address.as_str()))
        .collect();
    let unspoken = cannot_speak_for(w, tables, diff, &starting);
    let mut causes = Vec::new();
    let mut unattributed = Vec::new();
    for places in &tables.tables {
        let at_head = |here: &str| w.at_head(here).and_then(|head| places.id(&head));
        // Each cause with its address in the folder.
        let starts: BTreeMap<DefId, &str> = diff
            .changed
            .iter()
            .filter_map(|c| Some((at_head(&c.address)?, c.address.as_str())))
            .collect();
        let unknown: Vec<DefId> = unspoken.iter().filter_map(|h| at_head(h)).collect();
        let gone: Vec<DefId> = (0..places.defs.len() as DefId)
            .filter(|&d| w.here(&places.defs[d as usize].address).is_none())
            .collect();
        let starts_ids: Vec<DefId> = starts.keys().copied().collect();
        let back = walk_back(places, &starts_ids, &unknown, &gone);
        for (cause, found) in back.under {
            let mut definitions: Vec<Affected> = found
                .into_iter()
                .filter_map(|(d, direct)| affected(w, places, d, direct))
                .collect();
            definitions.sort_by(|x, y| x.address.cmp(&y.address));
            causes.push(Cause {
                cause: starts[&cause].to_string(),
                affected: definitions.len() as u32,
                direct: definitions.iter().filter(|d| d.direct).count() as u32,
                definitions,
            });
        }
        unattributed.extend(
            back.apart
                .into_iter()
                .filter_map(|d| affected(w, places, d, false)),
        );
    }
    causes.sort_by(|x, y| (Reverse(x.affected), &x.cause).cmp(&(Reverse(y.affected), &y.cause)));
    unattributed.sort_by(|x, y| x.address.cmp(&y.address));
    let listed: BTreeSet<&str> = causes
        .iter()
        .flat_map(|c| &c.definitions)
        .chain(&unattributed)
        .map(|d| d.address.as_str())
        .collect();
    FolderThrough {
        total: listed.len() as u32,
        causes,
        unattributed,
        cannot_speak_for: unspoken.into_iter().collect(),
    }
}

/// The definition `d` of `places`, listed by the walk, written at its address in the
/// folder, from HEAD's address when that differs; none when the folder removed it.
fn affected(w: &Worktree, places: &Places, d: DefId, direct: bool) -> Option<Affected> {
    let head = &places.defs[d as usize].address;
    let here = w.here(head)?;
    Some(Affected {
        from: (&here != head).then(|| head.clone()),
        guess: w.guess(&here),
        address: here,
        direct,
        resolves_differently: false,
    })
}

/// The definitions of the folder the answer cannot speak for, by address: those that
/// count as edited and are not in `starting`; and, for each definition the folder added
/// with an own name, each definition of its language's table at HEAD that writes that
/// name where it was not settled on a definition of the repository (not resolved,
/// outside, or turned away), when it is not in `starting`. Only those in a file of a
/// language whose table was had are kept.
fn cannot_speak_for(
    w: &Worktree,
    tables: &Tables,
    diff: &SemanticDiff,
    starting: &BTreeSet<&str>,
) -> BTreeSet<String> {
    let mut out: BTreeSet<String> = w
        .edited
        .iter()
        .filter(|here| !starting.contains(here.as_str()))
        .cloned()
        .collect();
    // The own names of the definitions added, by the table of their language.
    let mut taken: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for added in &diff.added {
        let (Some((_, file, _)), Some(own)) = (w.def(added), w.own_name(added)) else {
            continue;
        };
        let table = tables
            .languages
            .iter()
            .position(|l| *l == file.language.name);
        if let Some(table) = table
            && !own.is_empty()
        {
            taken.entry(table).or_default().insert(own);
        }
    }
    for (table, own) in taken {
        let places = &tables.tables[table];
        let texts: BTreeSet<TextId> = (0..places.texts.len() as TextId)
            .filter(|&t| own.contains(&places.texts[t as usize]))
            .collect();
        for name in &places.names {
            let unsettled = matches!(
                name.what,
                Settled::Unresolved | Settled::Outside { .. } | Settled::TurnedAway(_)
            );
            if !unsettled || !texts.contains(&name.text) {
                continue;
            }
            if let Some(here) = w.here(&places.defs[name.def as usize].address)
                && !starting.contains(here.as_str())
            {
                out.insert(here);
            }
        }
    }
    out.retain(|here| {
        w.def(here)
            .is_some_and(|(_, file, _)| tables.languages.contains(&file.language.name))
    });
    out
}
