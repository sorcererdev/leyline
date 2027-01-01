//! The definitions of a revision (design 6.3): those the store gives, with what a parse
//! of each file adds, joined by position.

use std::collections::BTreeMap;

use rayon::prelude::*;
use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::{BlobId, CommitId};
use sorcerer_leyline_history::domain::ignore::IgnoreSet;
use sorcerer_leyline_history::domain::options::Options;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::lookup::lineages_at;
use sorcerer_leyline_lang::budget::{Budget, OverBudget};
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::extract::Definition;
use sorcerer_leyline_lang::domain::parsed::{Likeness, ParsedFile, parse_file};
use sorcerer_leyline_lang::domain::ready::Ready;
use sorcerer_leyline_lang::domain::registry::{Language, by_name};
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::def::Def;
use crate::error::GatherError;

/// Every definition at `commit`, sorted by path then position, with what a parse adds.
/// Requires the history indexed, as `lineages_at` does.
///
/// Each blob is read and parsed once, under `options.file_budget_seconds`, in parallel;
/// the results are put back in the store's order, so a failure names the first file in
/// path order whatever the thread count. `run` is the length of a run
/// ([`crate::ALIKE_RUN`]).
///
/// The languages of the blobs to parse are asked of `grammars` before any is parsed,
/// each once, and no other: a grammar that cannot be had is
/// [`GatherError::NoGrammar`], and nothing is parsed.
pub fn definitions<R: Repository, S: Store + LineageStore, G: Grammars + ?Sized>(
    repo: &R,
    store: &S,
    grammars: &G,
    commit: &CommitId,
    options: &Options,
    run: usize,
) -> Result<Vec<Def>, GatherError> {
    definitions_with(repo, store, grammars, commit, options, run, &by_name)
}

/// [`definitions`] with the languages found by `language`, from the name the store
/// gives: for tests of a language that is not registered. `grammars` must be able to
/// make ready each language `language` gives.
#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn definitions_with<R: Repository, S: Store + LineageStore, G: Grammars + ?Sized>(
    repo: &R,
    store: &S,
    grammars: &G,
    commit: &CommitId,
    options: &Options,
    run: usize,
    language: &(dyn Fn(&str) -> Option<&'static Language> + Sync),
) -> Result<Vec<Def>, GatherError> {
    let stored: Vec<DefAt> = lineages_at(repo, store, commit, options)?
        .into_iter()
        .map(|t| t.def)
        .collect();
    let files: Vec<&[DefAt]> = stored.chunk_by(|a, b| a.path == b.path).collect();

    // One parse a blob: the first file of each, in path order, stands for the others,
    // which have the same stored definitions (the store keys them by blob and language).
    let mut first: BTreeMap<(&BlobId, &str), usize> = BTreeMap::new();
    for (f, file) in files.iter().enumerate() {
        first.entry((&file[0].blob, &file[0].language)).or_insert(f);
    }
    let mut unique: Vec<usize> = first.values().copied().collect();
    unique.sort_unstable();
    let readies = ready_each(grammars, language, unique.iter().map(|&f| &files[f][0]))?;
    let seconds = options.file_budget_seconds;
    let parsed: Vec<Result<Vec<Likeness>, GatherError>> = unique
        .par_iter()
        .zip(&readies)
        .map(|(&f, ready)| {
            let file = files[f];
            // A language the store names and nothing knows cannot give its definitions.
            let lang = ready.ok_or_else(|| GatherError::Differs {
                path: file[0].path.clone(),
            })?;
            let source = repo.read_blob(&file[0].blob)?;
            let parsed =
                parse_file(lang, &source, Budget::seconds(seconds)).map_err(|OverBudget| {
                    GatherError::OverBudget {
                        path: file[0].path.clone(),
                    }
                })?;
            let defs: Vec<Definition> = file.iter().map(|d| d.def.clone()).collect();
            join(&file[0].path, &defs, &parsed, run)
        })
        .collect();
    // In path order, so that the failure returned is the first file's.
    let parsed: Vec<Vec<Likeness>> = parsed.into_iter().collect::<Result<_, _>>()?;
    let by_blob: BTreeMap<(&BlobId, &str), &Vec<Likeness>> = unique
        .iter()
        .map(|&f| (&files[f][0].blob, files[f][0].language.as_str()))
        .zip(&parsed)
        .collect();

    let mut tests: BTreeMap<&str, IgnoreSet> = BTreeMap::new();
    let mut out = Vec::with_capacity(stored.len());
    for (f, file) in files.iter().enumerate() {
        let name = file[0].language.as_str();
        if !tests.contains_key(name) {
            let patterns = language(name).map_or(String::new(), |l| l.test_paths().join("\n"));
            tests.insert(name, IgnoreSet::parse(&patterns)?);
        }
        let test = tests[name].is_ignored(&file[0].path);
        for (d, l) in file.iter().zip(by_blob[&(&file[0].blob, name)]) {
            out.push(Def {
                address: address(&d.path, &d.def.name),
                kind: d.def.kind.clone(),
                file: f as u32,
                index: d.index,
                parent: d.def.parent,
                tree: d.def.tree,
                skeleton: d.def.skeleton,
                frame: l.frame,
                size: u64::from(d.def.size),
                lines: d.def.end_line.saturating_sub(d.def.start_line) + 1,
                runs: l.runs.clone(),
                identifiers: l.identifiers,
                values: l.values,
                test,
            });
        }
    }
    Ok(out)
}

/// The language of each of `files`, in order, ready to parse: None for a language that
/// `language` does not know. Each language is asked of `grammars` once, serially, before
/// any parse, so that a grammar that cannot be had fails the call and stops nothing
/// half done. Languages are told apart by identity, so a language made for a test is
/// never taken for the registered one of its name.
fn ready_each<'d, G: Grammars + ?Sized>(
    grammars: &G,
    language: &(dyn Fn(&str) -> Option<&'static Language> + Sync),
    files: impl Iterator<Item = &'d DefAt>,
) -> Result<Vec<Option<&'static Ready>>, GatherError> {
    let mut asked: Vec<(&'static Language, &'static Ready)> = Vec::new();
    let mut out = Vec::new();
    for file in files {
        let Some(lang) = language(&file.language) else {
            out.push(None);
            continue;
        };
        let known = asked.iter().find(|(l, _)| std::ptr::eq(*l, lang));
        let ready = match known {
            Some((_, ready)) => *ready,
            None => {
                let ready = grammars.ready(lang)?;
                asked.push((lang, ready));
                ready
            }
        };
        out.push(Some(ready));
    }
    Ok(out)
}

/// What the parse of the file at `path` adds to each of its `stored` definitions, in
/// order, under runs of `run` items. The parse must give as many definitions as the
/// store has, of the same names; else it is [`GatherError::Differs`].
pub fn join(
    path: &str,
    stored: &[Definition],
    parsed: &ParsedFile,
    run: usize,
) -> Result<Vec<Likeness>, GatherError> {
    let differs = || GatherError::Differs {
        path: path.to_string(),
    };
    let found = &parsed.defs().defs;
    if found.len() != stored.len() || found.iter().zip(stored).any(|(a, b)| a.name != b.name) {
        return Err(differs());
    }
    (0..stored.len())
        .map(|i| match parsed.likeness(i, run) {
            Ok(Some(l)) => Ok(l),
            Ok(None) => Err(differs()),
            Err(OverBudget) => Err(GatherError::OverBudget {
                path: path.to_string(),
            }),
        })
        .collect()
}
