//! What the working folder's edits reach: the dependency half of a diff from HEAD to the
//! folder, found by following HEAD's uses back from the definitions the folder edited,
//! with the definitions the answer cannot speak for. The folder is not indexed.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::{
    Affected, Cause, DefId, Places, Settled, TextId, reached_back, walk_back,
};
use sorcerer_leyline_history::{CommitId, SemanticDiff};
use sorcerer_leyline_store::SqliteStore;

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::Env;
use crate::cli::deps_words::{half_json, head_json, unavailable_json};
use crate::cli::failure::Failure;
use crate::cli::render::DepLanguageJson;
use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::questions::tables::Tables;
use crate::domain::questions::worktree::Worktree;
use crate::domain::reports::deps_half::HalfOf;
use crate::ports::notes::Notes;
use crate::usecases::deps_half::{StoredTable, language_places, languages_at};
use crate::usecases::questions::folder::{compare_inputs, widen, worktree_of};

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
/// and, apart, from those the answer cannot speak for. With `needed` (`Some(without)`),
/// a half that cannot be had fails the command for the reasons that fail one
/// ([`crate::usecases::deps_half::needed`]); a reason that does not fail goes on, said
/// in its language's entry only: with `needed` set nothing is said on stderr, whatever
/// the reason.
pub(crate) fn diff_at_folder(
    env: &Env,
    store: &SqliteStore,
    base: &CommitId,
    folder: &CommitId,
    diff: &SemanticDiff,
    args: &DepsArgs,
    needed: Option<Without>,
) -> Result<AtFolder, Failure> {
    let at_head = languages_at(&env.view(), base)?;
    let mut all = at_head.clone();
    all.extend(languages_at(&env.view(), folder)?);
    let mut deps = env.dependency_half();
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
            languages.push(half_json(language.name, &HalfOf::LeftOut(NO_FILE_AT_HEAD)));
            continue;
        }
        let half = language_places(
            &env.view(),
            &mut deps.asking(),
            base,
            language,
            args,
            StoredTable::MayAnswer,
        )?;
        let half = match needed {
            Some(without) => {
                crate::usecases::deps_half::needed(language.name, "HEAD", without, half)?
            }
            None => half,
        };
        match half {
            Ok(table) => {
                languages.push(head_json(language.name, &table.places));
                tables.tables.push(table.places);
                tables.languages.push(language.name);
            }
            Err(why) => {
                // What a question at the folder would fail with, and its advice.
                if needed.is_none() {
                    env.notes.half_missing(language.name, "HEAD", &why);
                }
                languages.push(unavailable_json(language.name, &why));
            }
        }
    }
    let mut w = worktree_of(&env.view(), store, folder, diff)?;
    widen(&env.view(), &mut w, &tables)?;
    let disk = DiskFolder::new(&env.repo, &env.options);
    compare_inputs(&env.view(), &disk, &mut w, &tables.languages)?;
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
    let mut unspoken = cannot_speak_for(w, tables, diff, &starting);
    // The members each table adds to `unspoken`: kept apart, so that each table starts
    // from the list as `cannot_speak_for` gives it.
    let mut members = BTreeSet::new();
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
        let mut unknown: BTreeSet<DefId> = unspoken.iter().filter_map(|h| at_head(h)).collect();
        let gone: Vec<DefId> = (0..places.defs.len() as DefId)
            .filter(|&d| w.here(&places.defs[d as usize].address).is_none())
            .collect();
        let starts_ids: Vec<DefId> = starts.keys().copied().collect();
        for (d, here) in members_not_spoken_for(w, places, &starts_ids, &unknown, &gone, &starting)
        {
            unknown.insert(d);
            members.insert(here);
        }
        let unknown: Vec<DefId> = unknown.into_iter().collect();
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
    unspoken.extend(members);
    unspoken.retain(|here| had(w, tables, here));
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

/// The definitions of the folder the answer cannot speak for, by address, before the
/// members of [`members_not_spoken_for`]: those that count as edited and are not in
/// `starting`; and, for each definition the folder added with an own name, each
/// definition of its language's table at HEAD that writes that name, whatever the name
/// was settled on, when it is not in `starting`. A name that binds is left out, and a
/// local name is taken only by a definition added in its writer's file. Only those in a
/// file of a language whose table was had are kept.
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
    // The own names of the definitions added, by the table of their language, each with
    // the folder's files of the definitions added under it.
    let mut taken: BTreeMap<usize, BTreeMap<String, BTreeSet<&str>>> = BTreeMap::new();
    for added in &diff.added {
        let (Some((path, file, _)), Some(own)) = (w.def(added), w.own_name(added)) else {
            continue;
        };
        let table = tables
            .languages
            .iter()
            .position(|l| *l == file.language.name);
        if let Some(table) = table
            && !own.is_empty()
        {
            let paths = taken.entry(table).or_default().entry(own).or_default();
            paths.insert(path);
        }
    }
    for (table, own) in taken {
        let places = &tables.tables[table];
        let texts: BTreeMap<TextId, &BTreeSet<&str>> = (0..places.texts.len() as TextId)
            .filter_map(|t| Some((t, own.get(&places.texts[t as usize])?)))
            .collect();
        for name in &places.names {
            let Some(paths) = texts.get(&name.text) else {
                continue;
            };
            // A name that binds is no use.
            if matches!(name.what, Settled::Binds) {
                continue;
            }
            let Some(here) = w.here(&places.defs[name.def as usize].address) else {
                continue;
            };
            // The index scopes a local symbol to one file, so no definition of another
            // file can take it: that is the index's own rule, not a language's. A local
            // name is taken only when its writer is, in the folder, in the file of a
            // definition added with that name.
            if matches!(name.what, Settled::Local)
                && !w
                    .def(&here)
                    .is_some_and(|(path, _, _)| paths.contains(path))
            {
                continue;
            }
            if !starting.contains(here.as_str()) {
                out.insert(here);
            }
        }
    }
    out.retain(|here| had(w, tables, here));
    out
}

/// Whether the folder's definition `here` is in a file of a language whose table was had.
fn had(w: &Worktree, tables: &Tables, here: &str) -> bool {
    w.def(here)
        .is_some_and(|(_, file, _)| tables.languages.contains(&file.language.name))
}

/// The definitions of `places` that join those the answer cannot speak for because a
/// class's names may have changed, each with its address in the folder. A definition
/// holds members when it is no module and is the container of a definition of
/// `places`; it may hold members when it is no module and, as the folder reads it, of a
/// kind its language's data gives as a container. An inherited name written in a member
/// is settled on the base's member, so when a class's bases change, or may have
/// changed, such names may refer to something else, in its own members and in those of
/// everything whose shell uses it, even when the class itself holds no member:
///
/// 1. C is the definitions of `causes` and of `unknown` that may hold members;
/// 2. every definition inside one of C, at any depth, joins;
/// 3. R is what the walk of [`walk_back`] reaches from C, barred by `causes`, `unknown`
///    and what joined in 2, and `gone`;
/// 4. every definition inside one of R that holds members, at any depth, joins.
///
/// One round: what joined adds no further members. A definition does not join when the
/// folder removed it or its address in the folder is in `starting`. Linear in the table:
/// one walk, and each definition is gone into once.
fn members_not_spoken_for(
    w: &Worktree,
    places: &Places,
    causes: &[DefId],
    unknown: &BTreeSet<DefId>,
    gone: &[DefId],
    starting: &BTreeSet<&str>,
) -> BTreeMap<DefId, String> {
    let mut inside: Vec<Vec<DefId>> = vec![Vec::new(); places.defs.len()];
    for (d, def) in places.defs.iter().enumerate() {
        if let Some(c) = def.container {
            inside[c as usize].push(d as DefId);
        }
    }
    let holds =
        |d: DefId| places.defs[d as usize].container.is_some() && !inside[d as usize].is_empty();
    let mut joined: BTreeMap<DefId, String> = BTreeMap::new();
    // Whether a definition was gone into: each is, once at most.
    let mut seen = vec![false; places.defs.len()];
    let mut join_inside = |of: DefId, joined: &mut BTreeMap<DefId, String>| {
        let mut stack: Vec<DefId> = inside[of as usize].clone();
        while let Some(d) = stack.pop() {
            if std::mem::replace(&mut seen[d as usize], true) {
                continue;
            }
            stack.extend(&inside[d as usize]);
            if let Some(here) = w.here(&places.defs[d as usize].address)
                && !starting.contains(here.as_str())
            {
                joined.insert(d, here);
            }
        }
    };
    // 1 and 2.
    let may_hold = |d: DefId| {
        let def = &places.defs[d as usize];
        def.container.is_some()
            && w.here(&def.address)
                .is_some_and(|here| w.of_a_container_kind(&here))
    };
    let c: Vec<DefId> = causes
        .iter()
        .chain(unknown)
        .copied()
        .filter(|&d| may_hold(d))
        .collect();
    for &d in &c {
        join_inside(d, &mut joined);
    }
    // 3.
    let barred: Vec<DefId> = causes
        .iter()
        .chain(unknown)
        .chain(joined.keys())
        .chain(gone)
        .copied()
        .collect();
    // 4.
    for d in reached_back(places, &c, &barred) {
        if holds(d) {
            join_inside(d, &mut joined);
        }
    }
    joined
}
