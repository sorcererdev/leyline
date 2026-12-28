//! The tables of names a question is answered from, and the definition a target names
//! among them.

use std::collections::BTreeSet;

use sorcerer_leyline_deps::{DefId, Places, config_of, without_ordinals};
use sorcerer_leyline_lang::by_name;

use crate::cli::failure::Failure;
use crate::cli::render::clean;
use crate::domain::target::{by_address_or_name, not_one};

/// The table of names of each language with an indexer and a file at the revision.
pub(crate) struct Tables {
    pub(crate) tables: Vec<Places>,
    /// The language of each table.
    pub(crate) languages: Vec<&'static str>,
    /// Whether a language with no indexer has a file at the revision.
    pub(crate) without_indexer: bool,
}

/// A definition of one of the tables: the table, and its id there.
#[derive(Clone, Copy)]
pub(crate) struct Found {
    pub(crate) table: usize,
    pub(crate) def: DefId,
}

/// A target as the question names it.
pub(crate) struct Target {
    /// Its address as the answer writes it, ordinals kept.
    pub(crate) here: String,
    /// The definition of the tables it is; none for a definition new in the working
    /// folder.
    pub(crate) found: Option<Found>,
    /// It is a module.
    pub(crate) module: bool,
}

impl Target {
    /// The definition `found` of `tables`, at a commit.
    pub(crate) fn at_commit(tables: &Tables, found: Found) -> Target {
        let d = &tables.tables[found.table].defs[found.def as usize];
        Target {
            here: d.address.clone(),
            found: Some(found),
            module: d.container.is_none(),
        }
    }
}

/// The name of the definition `def` of `places`: what follows its file's path and `:` in
/// its address, empty for a module.
pub(crate) fn name_of(places: &Places, def: DefId) -> &str {
    let d = &places.defs[def as usize];
    let path = &places.files[d.file as usize].path;
    d.address
        .strip_prefix(path.as_str())
        .and_then(|rest| rest.strip_prefix(':'))
        .unwrap_or("")
}

/// Of `found`, by their addresses, the first of each address without ordinals: the
/// definitions they name, each once.
pub(crate) fn distinct<T: Copy>(found: impl Iterator<Item = (T, String)>) -> Vec<(T, String)> {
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

/// [`find`], `none` giving the failure of a `target` that no table holds when a
/// language with no indexer has a file.
pub(crate) fn find_with(
    tables: &Tables,
    target: &str,
    none: &dyn Fn() -> Failure,
) -> Result<Found, Failure> {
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
        [] if tables.without_indexer => Err(none()),
        many => Err(not_one(
            target,
            &many.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>(),
        )
        .into()),
    }
}

/// Whether `language` has no indexer.
pub(crate) fn no_indexer(language: &str) -> bool {
    by_name(language).and_then(config_of).is_none()
}

/// The failure of a `target` that no table holds, of `defs`, the addresses and names of
/// the definitions of the languages with no indexer.
pub(crate) fn no_indexer_failure(defs: &[(String, &str)], target: &str) -> Failure {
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
        )
        .into(),
    }
}
