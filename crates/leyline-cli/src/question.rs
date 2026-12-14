//! `leyline users`, `uses` and `reach`: the three dependency questions, each answered
//! from the table of every name of the revision (design 6.2), with the places it could
//! not settle.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::{
    DefId, Elsewhere as To, Lists, Places, Reach, Unsettled, config_of, reach, target, users, uses,
    whole, without_ordinals,
};
use sorcerer_leyline_history::{CommitId, defs_at, index_tree};
use sorcerer_leyline_lang::{address, by_name};

use crate::answer::{
    Answer, Counts, Elsewhere, Item, NOT_COVERED, Remainder, TARGET_NOT_COVERED, lines, text,
};
use crate::defs::{repo_path, within};
use crate::deps::{
    DepsArgs, DepsFile, Without, cannot_be_had, language_places, languages_at, needed,
};
use crate::render::{NotCoveredJson, clean, json};
use crate::show::{by_address_or_name, not_one};
use crate::{Env, Failure};

/// The note of `users` of an implied member.
const IMPLIED_USERS: &str = "implied lists the definitions that write the name of the target's \
                             container; which of them call it is not known";
/// The note of `reach` between definitions of two languages.
const ACROSS: &str = "the two are in different languages: the dependency half follows no \
                      name from one to the other";
/// The note of `uses` of a target that holds other definitions.
const USES_WHOLE: &str = "the target holds other definitions: what they use is listed too, and \
                          nothing inside the target is listed";
/// The note of `reach` when a target holds other definitions.
const REACH_WHOLE: &str = "a target that holds other definitions stands for all of them";
/// The note of `uses` with something implied.
const IMPLIED_USES: &str = "implied lists the members a mention of their container implies; \
                            whether it is called is not known";

/// What every question takes besides its targets.
pub struct Asked {
    /// The revision, as written.
    pub at: String,
    pub json: bool,
    /// List every place and every directory.
    pub all: bool,
    /// List the places not settled in text.
    pub remainder: bool,
    /// Derive the table again instead of reading it.
    pub fresh: bool,
    pub indexer_budget: u64,
}

/// The question asked.
pub enum Question<'a> {
    Users {
        target: &'a str,
        path: Option<&'a str>,
    },
    Uses {
        target: &'a str,
    },
    Reach {
        a: &'a str,
        b: &'a str,
    },
}

/// The table of names of each language with an indexer and a file at the revision.
struct Tables {
    tables: Vec<Places>,
    /// Whether a language with no indexer has a file at the revision.
    without_indexer: bool,
}

/// A definition of one of the tables: the table, and its id there.
#[derive(Clone, Copy)]
struct Found {
    table: usize,
    def: DefId,
}

pub fn run(env: &Env, question: Question, asked: &Asked) -> Result<String, Failure> {
    let commit = env.repo.resolve(&asked.at)?;
    let tables = tables(env, &commit, asked)?;
    match question {
        Question::Users { target, path } => {
            let found = find(env, &commit, &tables, target)?;
            users_of(
                env,
                &tables.tables[found.table],
                found.def,
                path,
                &commit,
                asked,
            )
        }
        Question::Uses { target } => {
            let found = find(env, &commit, &tables, target)?;
            let places = &tables.tables[found.table];
            let target = self::target(places, found.def);
            let lists = uses(places, &target);
            let mut notes = Vec::new();
            if holds_others(places, &target) {
                notes.push(USES_WHOLE.to_string());
            }
            if !lists.implied.is_empty() {
                notes.push(IMPLIED_USES.to_string());
            }
            write(
                answer(
                    "uses", places, found.def, &commit, &lists, None, notes, asked,
                ),
                asked,
            )
        }
        Question::Reach { a, b } => {
            let a = find(env, &commit, &tables, a)?;
            let b = find(env, &commit, &tables, b)?;
            reach_of(&tables.tables, a, b, &commit, asked)
        }
    }
}

/// The table of each language with an indexer and a file at `commit`, the indexer run
/// when nothing is stored. The first that cannot be had fails the command.
fn tables(env: &Env, commit: &CommitId, asked: &Asked) -> Result<Tables, Failure> {
    let args = DepsArgs {
        run: true,
        budget_seconds: asked.indexer_budget,
        errors_file: false,
    };
    let mut deps = DepsFile::new(env);
    let mut tables = Vec::new();
    let mut without_indexer = false;
    for language in languages_at(env, commit)?.into_values() {
        if config_of(language).is_none() {
            without_indexer = true;
            continue;
        }
        let had = language_places(env, &mut deps, commit, language, &args, asked.fresh)?;
        match needed(language.name, &asked.at, Without::NoWay, had)? {
            Ok(table) => tables.push(table.places),
            Err(why) => {
                return Err(cannot_be_had(
                    language.name,
                    &asked.at,
                    &why,
                    Without::NoWay,
                ));
            }
        }
    }
    Ok(Tables {
        tables,
        without_indexer,
    })
}

/// The name of the definition `def` of `places`: what follows its file's path and `:` in
/// its address, empty for a module.
fn name_of(places: &Places, def: DefId) -> &str {
    let d = &places.defs[def as usize];
    let path = &places.files[d.file as usize].path;
    d.address
        .strip_prefix(path.as_str())
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or("")
}

/// Of `found`, by their addresses, the first of each address without ordinals: the
/// definitions they name, each once.
fn distinct<T: Copy>(found: impl Iterator<Item = (T, String)>) -> Vec<(T, String)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for (item, address) in found {
        let address = without_ordinals(&address);
        if seen.insert(address.clone()) {
            out.push((item, address));
        }
    }
    out
}

/// The definition `target` names, an address or a name, resolved as `show` resolves it
/// by its first two tiers among the definitions of every table. None or several: exit
/// code 2, with `show`'s messages, or, for one `show` would find in a language with no
/// indexer, a message that says so.
fn find(env: &Env, commit: &CommitId, tables: &Tables, target: &str) -> Result<Found, Failure> {
    let all: Vec<Found> = tables
        .tables
        .iter()
        .enumerate()
        .flat_map(|(table, places)| {
            (0..places.defs.len() as DefId).map(move |def| Found { table, def })
        })
        .collect();
    let address_of = |f: &Found| tables.tables[f.table].defs[f.def as usize].address.as_str();
    let pairs = all
        .iter()
        .map(|f| (address_of(f), name_of(&tables.tables[f.table], f.def)));
    let found = distinct(
        by_address_or_name(pairs, target)
            .into_iter()
            .map(|i| (all[i], address_of(&all[i]).to_string())),
    );
    match found.as_slice() {
        [(one, _)] => Ok(*one),
        [] if tables.without_indexer => Err(without_indexer(env, commit, target)),
        many => Err(not_one(
            target,
            &many.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>(),
        )),
    }
}

/// The failure of a `target` that no table holds, when a language with no indexer has a
/// file: the message of a definition of such a language that `show` would find, else
/// `show`'s.
fn without_indexer(env: &Env, commit: &CommitId, target: &str) -> Failure {
    let defs = match env.open_store().and_then(|mut store| {
        index_tree(&env.repo, &mut store, commit, &env.options)?;
        Ok(defs_at(&env.repo, &store, commit, &env.options)?)
    }) {
        Ok(defs) => defs,
        Err(failure) => return failure,
    };
    let no_indexer = |language: &str| by_name(language).and_then(config_of).is_none();
    let defs: Vec<(String, &str)> = defs
        .iter()
        .filter(|d| no_indexer(&d.language))
        .map(|d| (address(&d.path, &d.def.name), d.def.name.as_str()))
        .collect();
    let pairs = defs.iter().map(|(a, n)| (a.as_str(), *n));
    let found = distinct(
        by_address_or_name(pairs, target)
            .into_iter()
            .map(|i| ((), defs[i].0.clone())),
    );
    match found.as_slice() {
        [(_, address)] => Failure {
            code: 2,
            message: format!(
                "leyline: {} is in a language with no indexer; this question needs the \
                 dependency half",
                clean(address)
            ),
        },
        many => not_one(
            target,
            &many.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>(),
        ),
    }
}

/// `users` of the definition `def` of `places`, in the files under `path` when given.
fn users_of(
    env: &Env,
    places: &Places,
    def: DefId,
    path: Option<&str>,
    commit: &CommitId,
    asked: &Asked,
) -> Result<String, Failure> {
    let d = &places.defs[def as usize];
    if d.container.is_none() {
        return Err(Failure {
            code: 2,
            message: format!(
                "leyline: {} is a module; users answers for a definition, not for a module",
                clean(&without_ordinals(&d.address))
            ),
        });
    }
    // The root is as no path.
    let under = path
        .map(|p| repo_path(env, p))
        .transpose()?
        .filter(|u| !u.is_empty());
    if let (Some(path), Some(under)) = (path, &under)
        && !places.files.iter().any(|f| within(&f.path, under))
    {
        return Err(Failure {
            code: 2,
            message: format!(
                "leyline: no file read at {} matches {}",
                clean(&asked.at),
                clean(path)
            ),
        });
    }
    let inside = |file: &str| under.as_deref().is_none_or(|u| within(file, u));
    let lists = users(places, &target(places, def), &inside);
    let mut notes = Vec::new();
    if d.implied {
        notes.push(IMPLIED_USERS.to_string());
    }
    let answer = answer(
        "users",
        places,
        def,
        commit,
        &lists,
        under.clone(),
        notes,
        asked,
    );
    write(answer, asked)
}

/// Whether the whole of `target` is more than its own definitions.
fn holds_others(places: &Places, target: &[DefId]) -> bool {
    whole(places, target).len() > target.len()
}

/// The addresses of `ids`, without ordinals, sorted, each once.
fn addresses(places: &Places, ids: &[DefId]) -> Vec<String> {
    let mut out: Vec<String> = ids
        .iter()
        .map(|&d| without_ordinals(&places.defs[d as usize].address))
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The places of `unsettled`, each with the path of its file.
fn places_of<'p>(places: &'p Places, unsettled: &[Unsettled]) -> Vec<(Item, &'p str)> {
    unsettled
        .iter()
        .map(|u| {
            let name = &places.names[u.name as usize];
            let item = Item {
                in_def: without_ordinals(&places.defs[name.def as usize].address),
                line: name.line,
                text: places.texts[name.text as usize].clone(),
                why: u.why.as_str(),
            };
            (item, places.file_of(name).path.as_str())
        })
        .collect()
}

/// What resolved to something else, by address without ordinals, `local` and
/// `outside`: largest first, then a definition by its address, then `local`, then
/// `outside`, as [`Lists::elsewhere`] orders them.
fn elsewhere(places: &Places, lists: &Lists) -> Elsewhere {
    let mut by: BTreeMap<(u8, String), u32> = BTreeMap::new();
    for &(to, n) in &lists.elsewhere {
        let key = match to {
            To::Def(d) => (0, without_ordinals(&places.defs[d as usize].address)),
            To::Local => (1, "local".to_string()),
            To::Outside => (2, "outside".to_string()),
        };
        *by.entry(key).or_default() += n;
    }
    let mut by: Vec<((u8, String), u32)> = by.into_iter().collect();
    // Stable: equal counts stay in the order of their keys.
    by.sort_by(|(_, a), (_, b)| b.cmp(a));
    Elsewhere {
        count: by.iter().map(|(_, n)| n).sum(),
        by: Counts(by.into_iter().map(|((_, key), n)| (key, n)).collect()),
    }
}

/// The files of `places` the indexer was not shown, and why.
fn files_not_covered(places: &Places) -> Vec<NotCoveredJson> {
    places
        .files
        .iter()
        .filter_map(|f| {
            f.not_covered.as_ref().map(|why| NotCoveredJson {
                path: f.path.clone(),
                why: why.clone(),
            })
        })
        .collect()
}

/// The answer of `users` or `uses` of the definition `def` of `places`, from `lists`.
#[allow(clippy::too_many_arguments)]
fn answer(
    question: &'static str,
    places: &Places,
    def: DefId,
    commit: &CommitId,
    lists: &Lists,
    within: Option<String>,
    mut notes: Vec<String>,
    asked: &Asked,
) -> Answer<Vec<String>> {
    let answer = addresses(places, &lists.answer);
    let mut implied = addresses(places, &lists.implied);
    implied.retain(|a| !answer.contains(a));
    if lists.target_not_covered {
        notes.push(TARGET_NOT_COVERED.to_string());
    }
    if let Some(path) = &within {
        notes.push(format!("only files under {path}"));
    }
    Answer {
        question,
        target: without_ordinals(&places.defs[def as usize].address),
        at: commit.0.to_hex(),
        answer,
        complete: lists.complete,
        remainder: Remainder::new(
            lists.remainder.len() as u32,
            places_of(places, &lists.remainder),
            asked.all,
        ),
        elsewhere: elsewhere(places, lists),
        implied,
        within,
        files_not_read: lists.files_not_read,
        files_not_covered: files_not_covered(places),
        not_covered: NOT_COVERED,
        notes,
        target_not_covered: lists.target_not_covered,
        shallow: false,
        folder: None,
    }
}

/// The answer of `users` or `uses`, in JSON or in text.
fn write(answer: Answer<Vec<String>>, asked: &Asked) -> Result<String, Failure> {
    if asked.json {
        return Ok(json(&answer)?);
    }
    Ok(text(&answer, &lines(&answer.answer), asked.remainder))
}

/// What `reach` answers.
#[derive(serde::Serialize)]
struct ReachAnswer {
    /// `yes` or `no`.
    answer: &'static str,
    /// From `a` to `b`, consecutive equal addresses once; empty for a `no`.
    chain: Vec<String>,
    /// How many definitions were reached: every one for a `no`; for a `yes`, those
    /// reached when the chain was found.
    reached: u32,
}

/// Whether the definition `a` reaches `b`, searched in the table of `a`, and the notes
/// of the answer. Two definitions of different tables, so of two languages, are joined
/// by no chain whatever the names on the way: the answer is a complete `no`, with
/// `reached` as the search from `a` gives it and a note that says why.
fn reach_between(tables: &[Places], a: Found, b: Found) -> (Reach, Vec<String>) {
    let places = &tables[a.table];
    let from = target(places, a.def);
    if a.table != b.table {
        let searched = reach(places, &from, &[]);
        let r = Reach {
            chain: None,
            reached: searched.reached,
            unsettled: 0,
            named: Vec::new(),
            files_not_read: 0,
            complete: true,
        };
        return (r, vec![ACROSS.to_string()]);
    }
    (reach(places, &from, &target(places, b.def)), Vec::new())
}

/// The addresses of `chain`, without ordinals, consecutive equal ones once.
fn chain_addresses(places: &Places, chain: &[DefId]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for &d in chain {
        let address = without_ordinals(&places.defs[d as usize].address);
        if out.last() != Some(&address) {
            out.push(address);
        }
    }
    out
}

/// Whether the definition `a` reaches `b`, as [`reach_between`] says.
fn reach_of(
    tables: &[Places],
    a: Found,
    b: Found,
    commit: &CommitId,
    asked: &Asked,
) -> Result<String, Failure> {
    let places = &tables[a.table];
    let (r, mut notes) = reach_between(tables, a, b);
    let holds = |f: Found| holds_others(&tables[f.table], &target(&tables[f.table], f.def));
    if holds(a) || holds(b) {
        notes.push(REACH_WHOLE.to_string());
    }
    let chain = chain_addresses(places, r.chain.as_deref().unwrap_or_default());
    let address = |f: Found| without_ordinals(&tables[f.table].defs[f.def as usize].address);
    let answer = Answer {
        question: "reach",
        target: format!("{} -> {}", address(a), address(b)),
        at: commit.0.to_hex(),
        answer: ReachAnswer {
            answer: if r.chain.is_some() { "yes" } else { "no" },
            chain,
            reached: r.reached,
        },
        complete: r.complete,
        remainder: Remainder::new(r.unsettled, places_of(places, &r.named), asked.all),
        elsewhere: Elsewhere::none(),
        implied: Vec::new(),
        within: None,
        files_not_read: r.files_not_read,
        files_not_covered: files_not_covered(places),
        not_covered: NOT_COVERED,
        notes,
        target_not_covered: false,
        shallow: false,
        folder: None,
    };
    if asked.json {
        return Ok(json(&answer)?);
    }
    let body = match answer.answer.answer {
        "yes" => {
            let chain: Vec<String> = answer.answer.chain.iter().map(|a| clean(a)).collect();
            format!("yes\n{}\n", chain.join(" -> "))
        }
        _ => "no\n".to_string(),
    };
    Ok(text(&answer, &body, asked.remainder))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sorcerer_leyline_deps::{PlacedName, PlacesDef, PlacesFile, Settled};

    /// A table of one file, `path`, with a module and the functions `f` and `g`; `f`
    /// writes `g`, resolved, and a name that is not settled.
    fn table(path: &str) -> Places {
        let def = |name: &str, container: Option<DefId>| PlacesDef {
            address: match name {
                "" => path.to_string(),
                name => format!("{path}:{name}"),
            },
            file: 0,
            container,
            own: 0,
            implied: false,
        };
        let name = |line: u32, what: Settled| PlacedName {
            def: 1,
            line,
            start: line * 10,
            text: 0,
            bare: true,
            follows: None,
            what,
        };
        Places {
            texts: vec![String::new()],
            files: vec![PlacesFile {
                path: path.to_string(),
                not_covered: None,
                aliases: Vec::new(),
                partial: false,
            }],
            defs: vec![def("", None), def("f", Some(0)), def("g", Some(0))],
            names: vec![
                name(2, Settled::Defs(vec![2])),
                name(3, Settled::Unresolved),
            ],
            unread: Vec::new(),
        }
    }

    #[test]
    fn reach_across_two_tables_is_a_complete_no() {
        let tables = [table("a.x"), table("b.y")];
        let a = Found { table: 0, def: 1 };
        let (r, notes) = reach_between(&tables, a, Found { table: 1, def: 2 });
        assert_eq!(r.chain, None);
        // `f` and the `g` it writes.
        assert_eq!(r.reached, 2);
        assert_eq!(r.unsettled, 0);
        assert!(r.named.is_empty());
        assert!(r.complete);
        assert_eq!(
            notes,
            [
                "the two are in different languages: the dependency half follows no name from \
              one to the other"
            ]
        );
        // In one table, the search as `reach` makes it, and no note.
        let (r, notes) = reach_between(&tables, a, Found { table: 0, def: 2 });
        assert_eq!(r.chain, Some(vec![1, 2]));
        assert!(notes.is_empty());
    }

    /// The fake index gives the parts of one definition one symbol, so a place resolves
    /// to both and is counted under the first: the merging of two parts' counts is
    /// checked here, with the order it gives.
    #[test]
    fn two_parts_are_one_key_with_their_counts_added() {
        let mut places = table("a.x");
        places.defs[2].address = "a.x:f#2".to_string();
        let lists = Lists {
            answer: Vec::new(),
            implied: Vec::new(),
            answer_places: 0,
            remainder: Vec::new(),
            elsewhere: vec![(To::Outside, 4), (To::Def(1), 3), (To::Def(2), 2)],
            files_not_read: 0,
            target_not_covered: false,
            complete: true,
        };
        let e = elsewhere(&places, &lists);
        assert_eq!(e.count, 9);
        assert_eq!(
            e.by.0,
            [("a.x:f".to_string(), 5), ("outside".to_string(), 4)]
        );
    }

    /// From the command line no chain holds two equal addresses in a row, since `reach`
    /// takes no edge between the parts of one definition; the rule is checked here.
    #[test]
    fn consecutive_equal_addresses_are_written_once() {
        let mut places = table("a.x");
        places.defs[2].address = "a.x:f#2".to_string();
        assert_eq!(chain_addresses(&places, &[0, 1, 2, 1]), ["a.x", "a.x:f"]);
    }
}
