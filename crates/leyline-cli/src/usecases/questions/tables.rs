//! The tables of names a question at a commit is answered from, and the definition a
//! target names among them.

use sorcerer_leyline_deps::config_of;
use sorcerer_leyline_history::{CommitId, defs_at, index_tree};
use sorcerer_leyline_lang::address;

use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::questions::tables::{Found, Tables, find_with, no_indexer, no_indexer_failure};
use crate::question::Asked;
use crate::usecases::deps_half::{
    StoredTable, cannot_be_had, language_places, languages_at, needed,
};

/// The table of each language with an indexer and a file at `commit`, the indexer run
/// when nothing is stored. The first that cannot be had fails the command, naming
/// `revision`.
pub(crate) fn tables(
    env: &Env,
    commit: &CommitId,
    revision: &str,
    asked: &Asked,
) -> Result<Tables, Failure> {
    let args = DepsArgs {
        run: true,
        budget_seconds: asked.indexer_budget,
        errors_file: false,
    };
    let mut deps = env.dependency_half();
    let mut tables = Vec::new();
    let mut languages = Vec::new();
    let mut without_indexer = false;
    for language in languages_at(&env.view(), commit)?.into_values() {
        if config_of(language).is_none() {
            without_indexer = true;
            continue;
        }
        let stored = if asked.fresh {
            StoredTable::Ignored
        } else {
            StoredTable::MayAnswer
        };
        let had = language_places(
            &env.view(),
            &mut deps.asking(),
            commit,
            language,
            &args,
            stored,
        )?;
        match needed(language.name, revision, Without::NoWay, had)? {
            Ok(table) => {
                tables.push(table.places);
                languages.push(language.name);
            }
            Err(why) => {
                return Err(cannot_be_had(language.name, revision, &why, Without::NoWay).into());
            }
        }
    }
    Ok(Tables {
        tables,
        languages,
        without_indexer,
    })
}

/// The definition `target` names, an address or a name, resolved as `show` resolves it
/// by its first two tiers among the definitions of every table. None or several: exit
/// code 2, with `show`'s messages, or, for one `show` would find in a language with no
/// indexer, a message that says so.
pub(crate) fn find(
    env: &Env,
    commit: &CommitId,
    tables: &Tables,
    target: &str,
) -> Result<Found, Failure> {
    find_with(tables, target, &|| without_indexer(env, commit, target))
}

/// The failure of a `target` that no table holds, when a language with no indexer has a
/// file: the message of a definition of such a language that `show` would find, else
/// `show`'s.
pub(crate) fn without_indexer(env: &Env, commit: &CommitId, target: &str) -> Failure {
    let defs = match env.open_store().and_then(|mut store| {
        index_tree(&env.repo, &mut store, commit, &env.options)?;
        Ok(defs_at(&env.repo, &store, commit, &env.options)?)
    }) {
        Ok(defs) => defs,
        Err(e) => return e.into(),
    };
    let defs: Vec<(String, &str)> = defs
        .iter()
        .filter(|d| no_indexer(&d.language))
        .map(|d| (address(&d.path, &d.def.name), d.def.name.as_str()))
        .collect();
    no_indexer_failure(&defs, target)
}
