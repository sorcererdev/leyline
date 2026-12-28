//! The dependency half on the command line (design 8.7 to 8.9): asking it of a commit,
//! saying on stderr when the indexer runs, failing when it is needed and cannot be had
//! (setup design, 6.1), and writing what was found.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io::Write;
use std::time::Duration;

use sorcerer_leyline_deps::{
    Ask, Places, TreeDeps, TreePlaces, TreePositions, Unavailable, config_of, deps_at, places_at,
    positions_at,
};
use sorcerer_leyline_history::{CommitId, Error, language_files};
use sorcerer_leyline_lang::{Language, Renames};
use sorcerer_leyline_store::{DepsStore, SqliteDepsStore};

use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::cli::render::{DepLanguageJson, NotCoveredJson, clean, thousands};

/// How the dependency half is asked for.
#[derive(Clone)]
pub struct DepsArgs {
    /// Whether the indexer may run when nothing is stored for the tree.
    pub run: bool,
    /// How long one run of the indexer may take: `--indexer-budget`.
    pub budget_seconds: u64,
    /// Whether to name on stderr the file that keeps the indexer's error output, after
    /// a run that failed or left a file out: `index --deps` does.
    pub errors_file: bool,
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

/// Forgets the failures remembered for the tree of `commit`, for each language with a
/// file and an indexer at it, whatever was left out by request (`index --deps
/// --retry`). A dependency file that cannot be used fails the command, naming
/// `revision`, as the half would.
pub fn forget_failures(
    env: &Env,
    deps: &mut DepsFile,
    commit: &CommitId,
    revision: &str,
) -> Result<(), Failure> {
    let tree = env.repo.tree_id(commit)?;
    for language in languages_at(env, commit)?.into_values() {
        if config_of(language).is_none() {
            continue;
        }
        let forgotten = deps
            .store()
            .and_then(|store| {
                store
                    .forget_failures(&tree, language.name)
                    .map_err(|e| e.to_string())
            })
            .map_err(|reason| Unavailable::Store { reason });
        if let Err(why) = forgotten {
            return Err(cannot_be_had(
                language.name,
                revision,
                &why,
                Without::LeaveOutDeps,
            ));
        }
    }
    Ok(())
}

/// One entry per language that has a file at `commit`, in name order, the half being
/// needed: the first language whose half cannot be had fails the command, naming
/// `revision`, the revision as written, and the indexer of no later language runs.
pub fn half(
    env: &Env,
    deps: &mut DepsFile,
    commit: &CommitId,
    revision: &str,
    args: &DepsArgs,
    without: Without,
) -> Result<Vec<LanguageHalf>, Failure> {
    languages_at(env, commit)?
        .into_values()
        .map(|language| {
            let half = language_half(env, deps, commit, language, args, None, &[], None)?;
            Ok((
                language.name,
                needed(language.name, revision, without, half)?,
            ))
        })
        .collect()
}

/// How a command goes without the dependency half, which ends the advice of a failure.
#[derive(Clone, Copy)]
pub enum Without {
    /// `diff`: `--no-deps`.
    NoDeps,
    /// `show` and `index`: leaving out `--deps`.
    LeaveOutDeps,
    /// The questions (`users`, `uses`, `reach`): there is no way to go without it.
    NoWay,
}

impl Without {
    /// The way to go without, after what would supply the half; none when there is
    /// none.
    fn words(self) -> Option<&'static str> {
        match self {
            Without::NoDeps => Some("pass --no-deps to compare without it"),
            Without::LeaveOutDeps => Some("leave out --deps"),
            Without::NoWay => None,
        }
    }

    /// The way to go without, as the whole advice; none when there is none.
    fn alone(self) -> Option<&'static str> {
        match self {
            Without::NoDeps => Some("Pass --no-deps to compare without it."),
            Without::LeaveOutDeps => Some("Leave out --deps."),
            Without::NoWay => None,
        }
    }
}

/// Whether a half that was needed and is missing for `why` fails the command: every
/// reason does but a language with no indexer, `--no-deps` and, when not asked to run,
/// nothing stored.
fn fails(why: &Unavailable) -> bool {
    !matches!(
        why,
        Unavailable::NoIndexer | Unavailable::Skipped | Unavailable::NotStored
    )
}

/// `half` as it is when the half of `language` at `revision` (as written) is needed:
/// unchanged, or the command's failure when it cannot be had.
pub fn needed<T>(
    language: &str,
    revision: &str,
    without: Without,
    half: Result<T, Unavailable>,
) -> Result<Result<T, Unavailable>, Failure> {
    match half {
        Err(why) if fails(&why) => Err(cannot_be_had(language, revision, &why, without)),
        other => Ok(other),
    }
}

/// The failure of a command that needs the half of `language` at `revision` and cannot
/// have it for `why`: what and why, then one line of what to do (setup design, 6.1),
/// when there is something to do.
pub fn cannot_be_had(
    language: &str,
    revision: &str,
    why: &Unavailable,
    without: Without,
) -> Failure {
    let mut message = format!(
        "leyline: the dependency half cannot be had for {} at {}: {}.",
        clean(language),
        clean(revision),
        clean(&why.reason()),
    );
    if let Some(advice) = advice(why, revision, without) {
        message.push('\n');
        message.push_str(&clean(&advice));
    }
    Failure { code: 1, message }
}

/// What [`cannot_be_had`] says of the half of `language` at `revision` (as written), for
/// a command that goes on without it: none when it has no line of what to do.
pub fn said_when_missing(language: &str, revision: &str, why: &Unavailable) -> Option<String> {
    advice(why, revision, Without::NoWay)?;
    Some(cannot_be_had(language, revision, why, Without::NoWay).message)
}

/// What would supply the half of `revision` (as written), when something would, then the
/// way to go without, when there is one. None when neither is.
fn advice(why: &Unavailable, revision: &str, without: Without) -> Option<String> {
    let retry = format!("Run `leyline index --deps --retry {revision}` to run it again");
    let supply = match why {
        Unavailable::NotFound {
            helper: false,
            recipe: true,
            ..
        } => "Run `leyline setup`".to_string(),
        Unavailable::Unusable { program_env, .. } => format!("Correct or unset {program_env}"),
        Unavailable::NotFound {
            program,
            program_env,
            ..
        } => format!("Install {program} or set {program_env}"),
        Unavailable::OverBudget { .. }
        | Unavailable::Remembered {
            over_budget: Some(_),
            ..
        } => "Raise --indexer-budget".to_string(),
        // Running again would name the same files: they are to be ignored.
        Unavailable::CannotAnalyse { files, .. } | Unavailable::Remembered { files, .. }
            if !files.is_empty() =>
        {
            format!(
                "Add {} to .leyline/ignore",
                if files.len() == 1 { "it" } else { "them" }
            )
        }
        Unavailable::Remembered { .. } => retry,
        // With no way to go without, running it again is all there is to say: the
        // failure is remembered, and only `--retry` runs it again.
        Unavailable::Failed { .. } if without.words().is_none() => retry,
        _ => return without.alone().map(str::to_string),
    };
    Some(match without.words() {
        Some(words) => format!("{supply}, or {words}."),
        None => format!("{supply}."),
    })
}

/// The dependency half of `commit` for one language, `leave_out` left out by request
/// (each path with the why to record). A line goes to stderr just before the indexer
/// runs, `running` when given, else `running <indexer> on <short commit>…`; nothing when
/// what it said is stored. Before each further run, without a file it could not
/// analyse, another says so; after a run that failed or left a file out, with
/// `args.errors_file`, one more names the file that keeps its error output. A
/// dependency file that cannot be opened, read or written makes the half unavailable
/// ([`Unavailable::Store`]); a
/// command that needs the half fails for it through [`needed`]. Not asked to run, with
/// no dependency file, nothing is opened or created: the half is
/// [`Unavailable::NotStored`], unless the indexer is not found, which is said first, as
/// when the file is there.
#[allow(clippy::too_many_arguments)]
pub fn language_half(
    env: &Env,
    deps: &mut DepsFile,
    commit: &CommitId,
    language: &'static Language,
    args: &DepsArgs,
    renames: Option<&Renames>,
    leave_out: &[(String, String)],
    running: Option<&str>,
) -> Result<Result<TreeDeps, Unavailable>, Failure> {
    asked(
        env,
        deps,
        commit,
        language,
        args,
        renames,
        leave_out,
        running,
        |store, ask| {
            deps_at(
                &env.repo,
                store,
                &env.deps_dir(),
                commit,
                language,
                &env.options,
                ask,
            )
        },
    )
}

/// The table of names of `commit` for one language, asked as [`language_half`] asks the
/// half, with nothing left out by request and the usual line before the indexer runs.
/// With `fresh`, a table stored is not read: it is derived again.
pub fn language_places(
    env: &Env,
    deps: &mut DepsFile,
    commit: &CommitId,
    language: &'static Language,
    args: &DepsArgs,
    fresh: bool,
) -> Result<Result<TreePlaces, Unavailable>, Failure> {
    asked(
        env,
        deps,
        commit,
        language,
        args,
        None,
        &[],
        None,
        |store, ask| {
            places_at(
                &env.repo,
                store,
                &env.deps_dir(),
                commit,
                language,
                &env.options,
                ask,
                fresh,
            )
        },
    )
}

/// What the index says of `commit`'s tree for one language, asked as [`language_half`]
/// asks the half, with nothing left out by request and the usual line before the
/// indexer runs.
pub fn language_positions(
    env: &Env,
    deps: &mut DepsFile,
    commit: &CommitId,
    language: &'static Language,
    args: &DepsArgs,
) -> Result<Result<TreePositions, Unavailable>, Failure> {
    asked(
        env,
        deps,
        commit,
        language,
        args,
        None,
        &[],
        None,
        |store, ask| {
            positions_at(
                &env.repo,
                store,
                &env.deps_dir(),
                commit,
                language,
                &env.options,
                ask,
            )
        },
    )
}

/// What `call` gives with the dependency file and the [`Ask`] that [`language_half`]
/// describes, and the lines it says on stderr unless `env.quiet`. With `env.quiet`
/// (`city --watch`), one line says instead that the indexer starts, and one that it
/// has ended.
#[allow(clippy::too_many_arguments)]
fn asked<T>(
    env: &Env,
    deps: &mut DepsFile,
    commit: &CommitId,
    language: &'static Language,
    args: &DepsArgs,
    renames: Option<&Renames>,
    leave_out: &[(String, String)],
    running: Option<&str>,
    call: impl FnOnce(&mut SqliteDepsStore, &Ask) -> Result<Result<T, Unavailable>, Error>,
) -> Result<Result<T, Unavailable>, Failure> {
    let Some(config) = config_of(language) else {
        return Ok(Err(Unavailable::NoIndexer));
    };
    if !args.run && !env.deps_path().exists() {
        return Ok(Err(match sorcerer_leyline_deps::find(config) {
            Ok(_) => Unavailable::NotStored,
            Err(not_found) => not_found,
        }));
    }
    let store = match deps.store() {
        Ok(store) => store,
        Err(reason) => return Ok(Err(Unavailable::Store { reason })),
    };
    let hex = commit.0.to_hex();
    let short = &hex[..12.min(hex.len())];
    let ran = Cell::new(false);
    let left_out = Cell::new(false);
    let on_run = || {
        ran.set(true);
        if env.quiet {
            // Under `city --watch`: a stderr that is closed is no reason to fail.
            let _ = writeln!(
                std::io::stderr(),
                "indexer started: {} on {short}",
                clean(&config.indexer)
            );
            return;
        }
        match running {
            Some(line) => eprintln!("{}", clean(line)),
            None => eprintln!("running {} on {short}…", clean(&config.indexer)),
        }
    };
    let on_again = |path: &str| {
        left_out.set(true);
        if env.quiet {
            return;
        }
        eprintln!(
            "{} could not analyse {}; running it again without that file…",
            clean(&config.indexer),
            clean(path)
        );
    };
    let ask = Ask {
        run: args.run,
        budget: Duration::from_secs(args.budget_seconds),
        renames,
        find: &sorcerer_leyline_deps::find,
        on_run: &on_run,
        on_again: &on_again,
        leave_out,
    };
    let half = call(store, &ask);
    if env.quiet && ran.get() {
        let _ = writeln!(
            std::io::stderr(),
            "indexer ended: {} on {short}",
            clean(&config.indexer)
        );
    }
    let half = half?;
    let failed = matches!(
        half,
        Err(Unavailable::Failed { .. }
            | Unavailable::OverBudget { .. }
            | Unavailable::CannotAnalyse { .. })
    );
    if args.errors_file && ran.get() && (left_out.get() || failed) {
        let name = sorcerer_leyline_deps::errors_file_name(&env.repo.tree_id(commit)?);
        if env.deps_dir().join(&name).is_file() {
            eprintln!("The indexer's error output is in {name} beside the dependency file.");
        }
    }
    Ok(half)
}

/// The note that begins the text output showing the half `deps` of `revision` (as
/// written), with its newline: the files the indexer was not shown, in the order
/// recorded. None when it was shown every file.
pub fn note(revision: &str, deps: &TreeDeps) -> Option<String> {
    if deps.not_covered.is_empty() {
        return None;
    }
    let paths: Vec<String> = deps.not_covered.iter().map(|f| clean(&f.path)).collect();
    Some(format!(
        "Not covered by the dependency half at {}: {}. What their definitions use is not \
         known, and uses of them may be missing.\n",
        clean(revision),
        paths.join(", ")
    ))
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
        files_not_covered: Some(deps.not_covered.iter().map(NotCoveredJson::from).collect()),
        files_not_covered_from: None,
    }
}

/// The reason of a language's entry at the working folder when HEAD's table was had.
const HEAD_REASON: &str = "the working folder is not indexed: the uses of HEAD are followed";

/// The JSON entry of a language at the working folder whose table `places` at HEAD was
/// had: the status `head`, and HEAD's files not covered, in path order.
pub fn head_json(language: &str, places: &Places) -> DepLanguageJson {
    DepLanguageJson {
        files_not_covered_from: Some(files_not_covered(places)),
        ..without_json(language, "head", HEAD_REASON.to_string())
    }
}

/// The files of `places` the indexer was not shown, and why.
pub fn files_not_covered(places: &Places) -> Vec<NotCoveredJson> {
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

/// The JSON entry of a language that has not the half, and why.
pub fn unavailable_json(language: &str, why: &Unavailable) -> DepLanguageJson {
    without_json(language, why.status(), why.reason())
}

/// The JSON entry of a language that has not the half, with its status and reason.
pub fn without_json(language: &str, status: &str, reason: String) -> DepLanguageJson {
    DepLanguageJson {
        language: language.to_string(),
        status: status.to_string(),
        reason: Some(reason),
        indexer: None,
        version: None,
        mode: None,
        names: None,
        unresolved: None,
        distrusted: None,
        recovered: None,
        files_not_covered: None,
        files_not_covered_from: None,
    }
}

/// The human line of one language's entry: `Dependencies: <language> by <indexer>
/// <version>, isolated; 1,204 of 14,870 names not resolved.`, the end being `..., 31 of
/// them because the index pointed at a definition of another name.` when some are,
/// followed by `; 712 resolved by the engine where the index was wrong` when the engine
/// resolved some itself, then `; 1 file not covered` (`; 3 files not covered`) when the
/// indexer was not shown some, before the full stop, or
/// `Dependencies: <language>: no indexer for this language.`; for the status `head`,
/// `; 1 file not covered at HEAD` (`; 3 files not covered at HEAD`) before the full stop
/// when there are any.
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
            let not_covered = match entry.files_not_covered.as_ref().map_or(0, Vec::len) {
                0 => String::new(),
                1 => "; 1 file not covered".to_string(),
                n => format!("; {} files not covered", thousands(n as u64)),
            };
            format!(
                "{} by {indexer} {version}, {mode}; {} of {} names not resolved\
                 {by_another_name}{by_the_engine}{not_covered}.",
                entry.language,
                thousands(entry.unresolved.unwrap_or(0)),
                thousands(entry.names.unwrap_or(0)),
            )
        }
        _ => {
            // At the working folder, the files not covered at HEAD, whose uses are followed.
            let at_head = match entry.status.as_str() {
                "head" => entry.files_not_covered_from.as_ref().map_or(0, Vec::len),
                _ => 0,
            };
            let not_covered = match at_head {
                0 => String::new(),
                1 => "; 1 file not covered at HEAD".to_string(),
                n => format!("; {} files not covered at HEAD", thousands(n as u64)),
            };
            format!(
                "{}: {}{not_covered}.",
                entry.language,
                entry.reason.as_deref().unwrap_or_default()
            )
        }
    };
    format!("Dependencies: {}\n", clean(&text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sorcerer_leyline_deps::NotCovered;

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
            files_not_covered: Some(Vec::new()),
            files_not_covered_from: None,
        }
    }

    fn not_covered(paths: &[&str]) -> Vec<NotCovered> {
        paths
            .iter()
            .map(|p| NotCovered {
                path: p.to_string(),
                why: "no".to_string(),
            })
            .collect()
    }

    /// The indexer could not analyse `n` files, the last of which could not be left out.
    fn cannot_analyse(n: usize) -> Unavailable {
        Unavailable::CannotAnalyse {
            indexer: "scip-x".to_string(),
            files: (0..n).map(|i| format!("f{i}.x")).collect(),
            outside: n == 1,
        }
    }

    /// A remembered failure that named the files `why` names.
    fn remembered(why: &Unavailable) -> Unavailable {
        let Unavailable::CannotAnalyse { files, .. } = why else {
            panic!("{why:?}")
        };
        Unavailable::Remembered {
            indexer: "scip-x".to_string(),
            detail: why.reason(),
            over_budget: None,
            files: files.clone(),
        }
    }

    /// The second line of each reason's failure, for `diff` and for `show` and `index`.
    #[test]
    fn each_reason_has_its_advice() {
        let cases = reasons_and_their_advice();
        for (why, start) in &cases {
            assert_eq!(
                advice(why, "v1~2", Without::NoDeps),
                Some(format!("{start}pass --no-deps to compare without it."))
            );
            assert_eq!(
                advice(why, "v1~2", Without::LeaveOutDeps),
                Some(format!("{start}leave out --deps."))
            );
            let alone = format!("{}.", start.trim_end_matches(", or "));
            assert_eq!(advice(why, "v1~2", Without::NoWay), Some(alone));
        }
        let others = [
            Unavailable::Failed {
                indexer: "scip-x".to_string(),
                reason: "no".to_string(),
            },
            Unavailable::OverFileBudget {
                path: None,
                seconds: 1.0,
            },
            Unavailable::Store {
                reason: "no".to_string(),
            },
            Unavailable::Local {
                reason: "no".to_string(),
            },
        ];
        for why in &others {
            assert!(fails(why));
            assert_eq!(
                advice(why, "HEAD", Without::NoDeps).as_deref(),
                Some("Pass --no-deps to compare without it.")
            );
            assert_eq!(
                advice(why, "HEAD", Without::LeaveOutDeps).as_deref(),
                Some("Leave out --deps.")
            );
        }
        // With no way to go without, a failure of the indexer's own says how to run it
        // again, and the others say nothing more than their reason.
        let (failed, rest) = others.split_first().unwrap();
        assert_eq!(
            advice(failed, "HEAD", Without::NoWay).as_deref(),
            Some("Run `leyline index --deps --retry HEAD` to run it again.")
        );
        for why in rest {
            assert_eq!(advice(why, "HEAD", Without::NoWay), None);
        }
        assert!(cases.iter().all(|(why, _)| fails(why)));
        for why in [
            Unavailable::NoIndexer,
            Unavailable::Skipped,
            Unavailable::NotStored,
        ] {
            assert!(!fails(&why), "{why:?}");
            assert!(needed::<TreeDeps>("lang", "HEAD", Without::NoDeps, Err(why)).is_ok());
        }
    }

    /// Each reason that can be given a way out, with the start of its advice.
    fn reasons_and_their_advice() -> [(Unavailable, &'static str); 11] {
        let not_found = |helper, recipe| Unavailable::NotFound {
            program: if helper { "node" } else { "scip-x" }.to_string(),
            program_env: if helper {
                "LEYLINE_NODE"
            } else {
                "LEYLINE_SCIP_X"
            }
            .to_string(),
            helper,
            recipe,
        };
        [
            (not_found(false, true), "Run `leyline setup`, or "),
            (
                Unavailable::Unusable {
                    program: "scip-x".to_string(),
                    program_env: "LEYLINE_SCIP_X".to_string(),
                },
                "Correct or unset LEYLINE_SCIP_X, or ",
            ),
            (
                not_found(true, false),
                "Install node or set LEYLINE_NODE, or ",
            ),
            (
                not_found(false, false),
                "Install scip-x or set LEYLINE_SCIP_X, or ",
            ),
            (
                Unavailable::OverBudget {
                    indexer: "scip-x".to_string(),
                    seconds: 1,
                },
                "Raise --indexer-budget, or ",
            ),
            (cannot_analyse(1), "Add it to .leyline/ignore, or "),
            (cannot_analyse(6), "Add them to .leyline/ignore, or "),
            (
                Unavailable::Remembered {
                    indexer: "scip-x".to_string(),
                    detail: "took longer".to_string(),
                    over_budget: Some(1),
                    files: Vec::new(),
                },
                "Raise --indexer-budget, or ",
            ),
            (
                Unavailable::Remembered {
                    indexer: "scip-x".to_string(),
                    detail: "no".to_string(),
                    over_budget: None,
                    files: Vec::new(),
                },
                "Run `leyline index --deps --retry v1~2` to run it again, or ",
            ),
            (
                remembered(&cannot_analyse(1)),
                "Add it to .leyline/ignore, or ",
            ),
            (
                remembered(&cannot_analyse(6)),
                "Add them to .leyline/ignore, or ",
            ),
        ]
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

    #[test]
    fn the_count_of_files_not_covered_ends_the_line() {
        let mut entry = ok_entry(24_750, 4_998, 0, 712);
        entry.files_not_covered = Some(not_covered(&["a.x"]).iter().map(Into::into).collect());
        assert_eq!(
            human_line(&entry),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved; 712 resolved by the engine where the index was wrong; 1 file not \
             covered.\n"
        );
        let mut entry = ok_entry(24_750, 4_998, 0, 0);
        entry.files_not_covered = Some(
            not_covered(&["a.x", "b.x", "c.x"])
                .iter()
                .map(Into::into)
                .collect(),
        );
        assert_eq!(
            human_line(&entry),
            "Dependencies: lang by scip-x 0.6.8, isolated; 4,998 of 24,750 names not \
             resolved; 3 files not covered.\n"
        );
    }

    #[test]
    fn the_note_names_the_files_not_covered() {
        let indexer = sorcerer_leyline_deps::IndexerId {
            name: "scip-x".to_string(),
            version: "1.0".to_string(),
            mode: "isolated".to_string(),
        };
        let mut deps = TreeDeps::empty("lang", indexer);
        assert_eq!(note("v1", &deps), None);
        deps.not_covered = not_covered(&["a.x", "d/b\u{1b}.x"]);
        assert_eq!(
            note("v1", &deps).as_deref(),
            Some(
                "Not covered by the dependency half at v1: a.x, d/b\\u{1b}.x. What their \
                 definitions use is not known, and uses of them may be missing.\n"
            )
        );
    }
}
