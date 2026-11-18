//! The dependency half on the command line (design 8.7 to 8.9): asking it of a commit,
//! saying on stderr when the indexer runs, and writing what was found.

use std::collections::BTreeMap;
use std::time::Duration;

use montjoie_deps::{Ask, TreeDeps, Unavailable, config_of, deps_at};
use montjoie_history::{CommitId, language_files};
use montjoie_lang::{Language, Renames};
use montjoie_store::SqliteDepsStore;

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

/// The dependency file, opened the first time a language with an indexer asks for it,
/// so that a command over languages without one never creates it. When it cannot be
/// opened, why, as the store's error says it.
pub struct DepsFile<'a> {
    env: &'a Env,
    opened: Option<Result<SqliteDepsStore, String>>,
}

impl<'a> DepsFile<'a> {
    pub fn new(env: &'a Env) -> DepsFile<'a> {
        DepsFile { env, opened: None }
    }

    fn store(&mut self) -> Result<&mut SqliteDepsStore, String> {
        let env = self.env;
        self.opened
            .get_or_insert_with(|| {
                SqliteDepsStore::open(&env.deps_path()).map_err(|e| e.to_string())
            })
            .as_mut()
            .map_err(|reason| reason.clone())
    }
}

/// One entry per language that has a file at `commit`, in name order.
pub fn half(
    env: &Env,
    deps: &mut DepsFile,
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

/// The dependency half of `commit` for one language. A line goes to stderr just before
/// the indexer runs; nothing when what it said is stored. A dependency file that cannot
/// be opened, read or written makes the half unavailable ([`Unavailable::Store`]), not
/// the command fail: it is a cache. Not asked to run, with no dependency file, nothing
/// is opened or created: the half is [`Unavailable::NotStored`], unless the indexer is
/// not found, which is said first, as when the file is there.
pub fn language_half(
    env: &Env,
    deps: &mut DepsFile,
    commit: &CommitId,
    language: &'static Language,
    args: &DepsArgs,
    renames: Option<&Renames>,
) -> Result<Result<TreeDeps, Unavailable>, Failure> {
    let Some(config) = config_of(language) else {
        return Ok(Err(Unavailable::NoIndexer));
    };
    if !args.run && !env.deps_path().exists() {
        return Ok(Err(match montjoie_deps::find(config) {
            Ok(_) => Unavailable::NotStored,
            Err(not_found) => not_found,
        }));
    }
    let store = match deps.store() {
        Ok(store) => store,
        Err(reason) => return Ok(Err(Unavailable::Store { reason })),
    };
    let hex = commit.0.to_hex();
    let on_run = || {
        eprintln!(
            "running {} on {}…",
            clean(&config.indexer),
            &hex[..12.min(hex.len())]
        );
    };
    let ask = Ask {
        run: args.run,
        budget: Duration::from_secs(args.budget_seconds),
        renames,
        find: &montjoie_deps::find,
        on_run: &on_run,
    };
    Ok(deps_at(
        &env.repo,
        store,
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

/// The JSON entry of one language's half: its indexer and `names`, `unresolved`,
/// `distrusted` and `recovered` over the definitions when it has it, else its status
/// and reason.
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
        distrusted: Some(u64::from(deps.graph.distrusted)),
        recovered: Some(u64::from(deps.graph.recovered)),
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
        distrusted: None,
        recovered: None,
    }
}

/// The human line of one language's entry: `Dependencies: <language> by <indexer>
/// <version>, isolated; 1,204 of 14,870 names not resolved.`, the end being `..., 31 of
/// them because the index pointed at a definition of another name.` when some are,
/// followed by `; 712 resolved by the engine where the index was wrong` before the full
/// stop when the engine resolved some itself, or
/// `Dependencies: <language>: no indexer for this language.`
pub fn human_line(entry: &DepLanguageJson) -> String {
    let text = match (&entry.indexer, &entry.version, &entry.mode) {
        (Some(indexer), Some(version), Some(mode)) => {
            let by_another_name = match entry.distrusted.unwrap_or(0) {
                0 => String::new(),
                n => format!(
                    ", {} of them because the index pointed at a definition of another name",
                    thousands(n)
                ),
            };
            let by_the_engine = match entry.recovered.unwrap_or(0) {
                0 => String::new(),
                n => format!(
                    "; {} resolved by the engine where the index was wrong",
                    thousands(n)
                ),
            };
            format!(
                "{} by {indexer} {version}, {mode}; {} of {} names not resolved\
                 {by_another_name}{by_the_engine}.",
                entry.language,
                thousands(entry.unresolved.unwrap_or(0)),
                thousands(entry.names.unwrap_or(0)),
            )
        }
        _ => format!(
            "{}: {}.",
            entry.language,
            entry.reason.as_deref().unwrap_or_default()
        ),
    };
    format!("Dependencies: {}\n", clean(&text))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_entry(names: u64, unresolved: u64, distrusted: u64, recovered: u64) -> DepLanguageJson {
        DepLanguageJson {
            language: "lang".to_string(),
            status: "ok".to_string(),
            reason: None,
            indexer: Some("scip-x".to_string()),
            version: Some("0.6.8".to_string()),
            mode: Some("isolated".to_string()),
            names: Some(names),
            unresolved: Some(unresolved),
            distrusted: Some(distrusted),
            recovered: Some(recovered),
        }
    }

    #[test]
    fn the_engine_s_count_ends_the_line() {
        assert_eq!(
            human_line(&ok_entry(24_750, 4_998, 0, 712)),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved; 712 resolved by the engine where the index was wrong.\n"
        );
        assert_eq!(
            human_line(&ok_entry(24_750, 4_998, 31, 1_712)),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved, 31 of them because the index pointed at a definition of another \
             name; 1,712 resolved by the engine where the index was wrong.\n"
        );
        assert_eq!(
            human_line(&ok_entry(24_750, 4_998, 0, 0)),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved.\n"
        );
    }
}
