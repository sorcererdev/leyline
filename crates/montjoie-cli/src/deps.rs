//! The dependency half on the command line (design 8.7 to 8.9): asking it of a commit,
//! saying on stderr when the indexer runs, and writing what was found.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::Duration;

use montjoie_deps::{Ask, TreeDeps, Unavailable, config_of, deps_at};
use montjoie_history::{CommitId, language_files};
use montjoie_lang::{Language, Renames};
use montjoie_store::{DepsKey, DepsStore, SqliteDepsStore, StoreError};

use crate::render::{DepLanguageJson, clean, thousands};
use crate::{Env, Failure};

/// How the dependency half is asked for.
pub struct DepsArgs {
    /// Whether the indexer may run when nothing is stored for the tree.
    pub run: bool,
    /// How long one run of the indexer may take: `--indexer-budget`.
    pub budget_seconds: u64,
}

/// A language's name and its dependency half at a commit, or why it has none.
pub type LanguageHalf = (&'static str, Result<TreeDeps, Unavailable>);

/// The languages with a file at `commit`, by name.
pub fn languages_at(
    env: &Env,
    commit: &CommitId,
) -> Result<BTreeMap<&'static str, &'static Language>, Failure> {
    Ok(language_files(&env.repo, commit, &env.options)?
        .files
        .into_iter()
        .map(|(_, language)| (language.name, language))
        .collect())
}

/// One entry per language that has a file at `commit`, in name order.
#[expect(dead_code, reason = "for `index --deps` and `show`, which come next")]
pub fn half(
    env: &Env,
    deps: &mut SqliteDepsStore,
    commit: &CommitId,
    args: &DepsArgs,
    renames: Option<&Renames>,
) -> Result<Vec<LanguageHalf>, Failure> {
    languages_at(env, commit)?
        .into_values()
        .map(|language| {
            let half = language_half(env, deps, commit, language, args, renames)?;
            Ok((language.name, half))
        })
        .collect()
}

/// The dependency half of `commit` for one language. A line goes to stderr before the
/// indexer runs; nothing when what it said is stored.
pub fn language_half(
    env: &Env,
    deps: &mut SqliteDepsStore,
    commit: &CommitId,
    language: &'static Language,
    args: &DepsArgs,
    renames: Option<&Renames>,
) -> Result<Result<TreeDeps, Unavailable>, Failure> {
    let ask = Ask {
        run: args.run,
        budget: Duration::from_secs(args.budget_seconds),
        renames,
        find: &montjoie_deps::find,
    };
    let mut store = Announcing {
        store: deps,
        commit,
        missed: Cell::new(None),
    };
    Ok(deps_at(
        &env.repo,
        &mut store,
        &env.deps_dir(),
        commit,
        language,
        &env.options,
        &ask,
    )?)
}

/// What a language has instead of the dependency half under `--no-deps`.
pub fn skipped(language: &Language) -> Unavailable {
    match config_of(language) {
        Some(_) => Unavailable::Skipped,
        None => Unavailable::NoIndexer,
    }
}

/// The JSON entry of one language's half: its indexer and `names` and `unresolved` over
/// the definitions when it has it, else its status and reason.
#[expect(dead_code, reason = "for `index --deps` and `show`, which come next")]
pub fn language_json(language: &str, half: &Result<TreeDeps, Unavailable>) -> DepLanguageJson {
    match half {
        Ok(deps) => ok_json(language, deps),
        Err(why) => unavailable_json(language, why),
    }
}

/// The JSON entry of a language that has the half.
pub fn ok_json(language: &str, deps: &TreeDeps) -> DepLanguageJson {
    let (names, unresolved) = deps.graph.totals();
    DepLanguageJson {
        language: language.to_string(),
        status: "ok".to_string(),
        reason: None,
        indexer: Some(deps.indexer.name.clone()),
        version: Some(deps.indexer.version.clone()),
        mode: Some(deps.indexer.mode.clone()),
        names: Some(names),
        unresolved: Some(unresolved),
    }
}

/// The JSON entry of a language that has not the half, and why.
pub fn unavailable_json(language: &str, why: &Unavailable) -> DepLanguageJson {
    DepLanguageJson {
        language: language.to_string(),
        status: why.status().to_string(),
        reason: Some(why.reason()),
        indexer: None,
        version: None,
        mode: None,
        names: None,
        unresolved: None,
    }
}

/// The human line of one language's entry: `Dependencies: python by scip-python 0.6.8,
/// isolated; 1,204 of 14,870 names not resolved.`, or `Dependencies: haskell: no
/// indexer for this language.`
pub fn human_line(entry: &DepLanguageJson) -> String {
    let text = match (&entry.indexer, &entry.version, &entry.mode) {
        (Some(indexer), Some(version), Some(mode)) => format!(
            "{} by {indexer} {version}, {mode}; {} of {} names not resolved.",
            entry.language,
            thousands(entry.unresolved.unwrap_or(0)),
            thousands(entry.names.unwrap_or(0)),
        ),
        _ => format!(
            "{}: {}.",
            entry.language,
            entry.reason.as_deref().unwrap_or_default()
        ),
    };
    format!("Dependencies: {}\n", clean(&text))
}

/// The dependency file, saying on stderr that the indexer is about to run: `deps_at`
/// looks for what is stored once, and once more after taking the tree's lock, just
/// before it runs the indexer, so a second miss in a row for one key is a run.
struct Announcing<'a> {
    store: &'a mut SqliteDepsStore,
    commit: &'a CommitId,
    /// The key of the last look that found nothing.
    missed: Cell<Option<DepsKey>>,
}

impl DepsStore for Announcing<'_> {
    fn positions(&self, key: &DepsKey) -> Result<Option<Vec<u8>>, StoreError> {
        let found = self.store.positions(key)?;
        let missed_before = self.missed.take();
        if found.is_none() {
            if missed_before.as_ref() == Some(key) {
                let hex = self.commit.0.to_hex();
                eprintln!(
                    "running {} on {}…",
                    clean(&key.indexer),
                    &hex[..12.min(hex.len())]
                );
            } else {
                self.missed.set(Some(key.clone()));
            }
        }
        Ok(found)
    }

    fn put_positions(&mut self, key: &DepsKey, bytes: &[u8]) -> Result<(), StoreError> {
        self.store.put_positions(key, bytes)
    }
}
