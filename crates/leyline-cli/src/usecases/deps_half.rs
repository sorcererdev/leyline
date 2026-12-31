//! The dependency half of a commit, for the commands that need it (design 8.7 to 8.9):
//! asked of each language through the dependency crate's use cases, the dependency file
//! opened at the first need, the lines of the indexer's run said at their places, and the
//! rule of when a half that cannot be had fails the command (setup design, 6.1).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::time::Duration;

use sorcerer_leyline_deps::domain::config::{DepsConfig, config_of};
use sorcerer_leyline_deps::domain::tree::{TreeDeps, TreePlaces, TreePositions, errors_file_name};
use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_deps::usecases::deps_of_tree::{self, Ask};
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::error::Error as HistoryError;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::syntactic::language_files;
use sorcerer_leyline_lang::domain::registry::Language;
use sorcerer_leyline_lang::domain::renames::Renames;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::deps_store::DepsStore;

use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::reports::deps_half::LanguageHalf;
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::{IndexerRun, Notes, RunReason};
use crate::ports::reading::RepoView;

/// What the half of one language at one commit is asked with.
pub(crate) struct HalfAsked<'a> {
    pub(crate) commit: &'a CommitId,
    pub(crate) language: &'static Language,
    pub(crate) args: &'a DepsArgs,
    /// Renames under which `meaning` is computed a second time.
    pub(crate) renames: Option<&'a Renames>,
    /// Paths left out by request, each with the why to record.
    pub(crate) leave_out: &'a [(String, String)],
    /// Why the indexer would run, which its first line says.
    pub(crate) reason: RunReason<'a>,
}

/// Whether a table of names stored may answer, or the table is derived again (`--fresh`).
#[derive(Clone, Copy)]
pub(crate) enum StoredTable {
    MayAnswer,
    Ignored,
}

/// The dependency half of one language at a commit, as `asked` says it. A line goes to
/// the notes just before the indexer runs, saying why for `asked.reason`; nothing when
/// what it said is stored. Before each further run, without a file it could not analyse,
/// another; after the runs, that the indexer has ended; then, after a run that failed or
/// left a file out, with `args.errors_file`, the file that keeps its error output, when
/// it is beside the dependency file. A dependency file that cannot be opened, read or
/// written makes the half unavailable ([`Unavailable::Store`]); a command that needs the
/// half fails for it through [`needed`]. Not asked to run, with no dependency file,
/// nothing is opened or made: the half is [`Unavailable::NotStored`], unless the indexer
/// is not found, which is said first, as when the file is there. Asked to run, or with
/// the file there, the file is opened before the indexer is looked for.
pub(crate) fn language_half<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    asked: HalfAsked<'_>,
) -> Result<Result<TreeDeps, Unavailable>, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let (commit, language) = (asked.commit, asked.language);
    let (repo, options, grammars) = (view.repo, view.options, view.grammars);
    through_the_half(view, asking, asked, |store, workplace, ask| {
        deps_of_tree::deps_at(
            repo, store, workplace, grammars, commit, language, options, ask,
        )
    })
}

/// The table of names of one language at a commit, asked as [`language_half`] asks the
/// half, with nothing left out by request and the usual line before the indexer runs.
pub(crate) fn language_places<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    commit: &CommitId,
    language: &'static Language,
    args: &DepsArgs,
    stored: StoredTable,
) -> Result<Result<TreePlaces, Unavailable>, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let fresh = matches!(stored, StoredTable::Ignored);
    let (repo, options, grammars) = (view.repo, view.options, view.grammars);
    let asked = plainly(commit, language, args);
    through_the_half(view, asking, asked, |store, workplace, ask| {
        deps_of_tree::places_at(
            repo, store, workplace, grammars, commit, language, options, ask, fresh,
        )
    })
}

/// What the index says of one language at a commit, asked as [`language_half`] asks the
/// half, with nothing left out by request and the usual line before the indexer runs.
pub(crate) fn language_positions<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    commit: &CommitId,
    language: &'static Language,
    args: &DepsArgs,
) -> Result<Result<TreePositions, Unavailable>, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
{
    let (repo, options) = (view.repo, view.options);
    let asked = plainly(commit, language, args);
    through_the_half(view, asking, asked, |store, workplace, ask| {
        deps_of_tree::positions_at(repo, store, workplace, commit, language, options, ask)
    })
}

/// One entry per language that has a file at `commit`, in name order, the half being
/// needed: the first language whose half cannot be had fails the command, naming
/// `revision`, the revision as written, and the indexer of no later language runs.
pub(crate) fn halves<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    commit: &CommitId,
    revision: &str,
    args: &DepsArgs,
    without: Without,
) -> Result<Vec<LanguageHalf>, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    languages_at(view, commit)?
        .into_values()
        .map(|language| {
            let half = language_half(view, asking, plainly(commit, language, args))?;
            Ok((
                language.name,
                needed(language.name, revision, without, half)?,
            ))
        })
        .collect()
}

/// Forgets the failures remembered for the tree of `commit`, for each language with a
/// file and an indexer at it, whatever was left out by request (`index --deps
/// --retry`). A dependency file that cannot be used fails the command, naming
/// `revision`, as the half would.
pub(crate) fn forget_failures<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    commit: &CommitId,
    revision: &str,
) -> Result<(), Error>
where
    R: Repository,
    D: DepsFile,
{
    let tree = view.repo.tree_id(commit)?;
    for language in languages_at(view, commit)?.into_values() {
        if config_of(language).is_none() {
            continue;
        }
        let forgotten = asking.deps.open().and_then(|store| {
            store
                .forget_failures(&tree, language.name)
                .map_err(|e| Unavailable::Store {
                    reason: e.to_string(),
                })
        });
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

/// The languages with a file at `commit`, by name.
pub(crate) fn languages_at<R: Repository, N, G>(
    view: &RepoView<'_, R, N, G>,
    commit: &CommitId,
) -> Result<BTreeMap<&'static str, &'static Language>, Error> {
    Ok(language_files(view.repo, commit, view.options)?
        .files
        .into_iter()
        .map(|(_, language)| (language.name, language))
        .collect())
}

/// `half` as it is when the half of `language` at `revision` (as written) is needed:
/// unchanged, or the command's failure when it cannot be had.
pub(crate) fn needed<T>(
    language: &str,
    revision: &str,
    without: Without,
    half: Result<T, Unavailable>,
) -> Result<Result<T, Unavailable>, Error> {
    match half {
        Err(why) if fails(&why) => Err(cannot_be_had(language, revision, &why, without)),
        other => Ok(other),
    }
}

/// The failure of a command that needs the half of `language` at `revision` (as written)
/// and cannot have it for `why`, going without as `without` says.
pub(crate) fn cannot_be_had(
    language: &str,
    revision: &str,
    why: &Unavailable,
    without: Without,
) -> Error {
    Error::HalfCannotBeHad {
        language: language.to_string(),
        revision: revision.to_string(),
        why: Box::new(why.clone()),
        without,
    }
}

/// Whether a half that was needed and is missing for `why` fails the command: every
/// reason does but a language with no indexer, `--no-deps` and, when not asked to run,
/// nothing stored.
pub(crate) fn fails(why: &Unavailable) -> bool {
    !matches!(
        why,
        Unavailable::NoIndexer | Unavailable::Skipped | Unavailable::NotStored
    )
}

// ---- the steps of one ask ----

/// The half of `language` at `commit` asked with `args`, nothing left out by request and
/// the usual line before the indexer runs.
fn plainly<'a>(
    commit: &'a CommitId,
    language: &'static Language,
    args: &'a DepsArgs,
) -> HalfAsked<'a> {
    HalfAsked {
        commit,
        language,
        args,
        renames: None,
        leave_out: &[],
        reason: RunReason::Asked,
    }
}

/// What `call` gives with the dependency file, the workplace and the [`Ask`] that
/// [`language_half`] describes, and what it says through the notes: that the indexer
/// starts, runs again without a file, has ended, and kept its error output.
fn through_the_half<R, N, D, W, I, T, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    asked: HalfAsked<'_>,
    call: impl FnOnce(&mut D::Store, &W, &Ask) -> Result<Result<T, Unavailable>, HistoryError>,
) -> Result<Result<T, Unavailable>, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
{
    let Some(config) = config_of(asked.language) else {
        return Ok(Err(Unavailable::NoIndexer));
    };
    if !asked.args.run && !asking.deps.exists() {
        return Ok(Err(not_stored_unless_not_found(asking.indexers, config)));
    }
    let Asking {
        deps,
        workplace,
        indexers,
    } = asking;
    let store = match deps.open() {
        Ok(store) => store,
        Err(why) => return Ok(Err(why)),
    };
    let run = IndexerRun {
        indexer: &config.indexer,
        commit: asked.commit,
        reason: asked.reason,
    };
    let ran = Cell::new(false);
    let left_out = Cell::new(false);
    let on_run = || {
        ran.set(true);
        view.notes.indexer_starts(&run);
    };
    let on_again = |path: &str| {
        left_out.set(true);
        view.notes.indexer_starts_again(&run, path);
    };
    let find = |config: &DepsConfig| indexers.find(config);
    let ask = Ask {
        run: asked.args.run,
        budget: Duration::from_secs(asked.args.budget_seconds),
        renames: asked.renames,
        find: &find,
        on_run: &on_run,
        on_again: &on_again,
        leave_out: asked.leave_out,
    };
    let half = call(store, workplace, &ask);
    if ran.get() {
        view.notes.indexer_ended(&run);
    }
    let half = half?;
    if asked.args.errors_file && ran.get() && (left_out.get() || failed(&half)) {
        say_errors_kept(view, &**deps, asked.commit)?;
    }
    Ok(half)
}

/// Not asked to run and with no dependency file: [`Unavailable::NotStored`] when the
/// indexer is found, else why it is not.
fn not_stored_unless_not_found<I: Indexers>(indexers: &I, config: &DepsConfig) -> Unavailable {
    match indexers.find(config) {
        Ok(_) => Unavailable::NotStored,
        Err(not_found) => not_found,
    }
}

/// Whether the half is that of a run that failed: the indexer failed, took longer than
/// its budget, or named a file it could not analyse that could not be left out.
fn failed<T>(half: &Result<T, Unavailable>) -> bool {
    matches!(
        half,
        Err(Unavailable::Failed { .. }
            | Unavailable::OverBudget { .. }
            | Unavailable::CannotAnalyse { .. })
    )
}

/// Says the file that keeps the indexer's error output for the tree of `commit`, when
/// it is beside the dependency file.
fn say_errors_kept<R: Repository, N: Notes, D: DepsFile, G>(
    view: &RepoView<'_, R, N, G>,
    deps: &D,
    commit: &CommitId,
) -> Result<(), Error> {
    let name = errors_file_name(&view.repo.tree_id(commit)?);
    if deps.has_beside(&name) {
        view.notes.errors_kept(&name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use sorcerer_leyline_deps::testing::{At, FakeIndex};
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardDepsFile, HeardIndexers, PretendWorkplace};

    const A: &str = "def target():\n    return 1\n";
    const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

    /// The language of `a.py`, which has an indexer.
    fn language() -> &'static Language {
        sorcerer_leyline_lang::domain::registry::for_path("a.py").expect("a registered language")
    }

    /// A repository whose one commit holds `a.py` and `b.py`, `caller` calling `target`.
    fn repo_ab() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B);
        repo.commit("ab");
        repo
    }

    /// What the indexer says of `a.py` and `b.py`.
    fn index_ab() -> Vec<u8> {
        FakeIndex::new(language(), &[("a.py", A), ("b.py", B)])
            .refer(At("b.py", "target", 2), "a.py:target")
            .scip()
    }

    /// The asking of `run` (and `errors_file`), with nothing else.
    fn args(run: bool, errors_file: bool) -> DepsArgs {
        DepsArgs {
            run,
            budget_seconds: 60,
            errors_file,
        }
    }

    /// The notes said of a run of the language's indexer: `indexer_starts NAME`.
    fn said(note: &str) -> String {
        let config = config_of(language()).expect("the language has an indexer");
        format!("{note} {}", config.indexer)
    }

    /// Asks the half of HEAD of [`repo_ab`] once for each of `asked`, over the dependency
    /// file `deps` and a workplace whose run gives `index`: each answer, and the notes
    /// heard, the ports' calls among them, in order.
    fn ask_ab(
        asked: &[DepsArgs],
        index: Result<Vec<u8>, Unavailable>,
        beside: &[String],
    ) -> (Vec<Result<TreeDeps, Unavailable>>, Vec<String>, String) {
        let mut bench = Bench::new(repo_ab());
        let commit = bench.env.resolve("HEAD").unwrap();
        let tree = bench.env.repo.tree_id(&commit).unwrap().to_hex();
        let heard = Heard::default();
        let mut deps = HeardDepsFile::new(&heard);
        deps.beside = beside.to_vec();
        let workplace = PretendWorkplace {
            heard: &heard,
            index,
            edited: None,
            exported: BTreeSet::from(["a.py".to_string(), "b.py".to_string()]),
        };
        let indexers = HeardIndexers(&heard);
        let mut answers = Vec::new();
        for args in asked {
            let mut asking = Asking {
                deps: &mut deps,
                workplace: &workplace,
                indexers: &indexers,
            };
            let request = HalfAsked {
                commit: &commit,
                language: language(),
                args,
                renames: None,
                leave_out: &[],
                reason: RunReason::Asked,
            };
            answers.push(language_half(&bench.view(&heard), &mut asking, request).unwrap());
        }
        drop(deps);
        drop(workplace);
        (answers, heard.notes(), tree)
    }

    #[test]
    fn a_half_run_once_is_read_stored_after_without_the_file_opened_twice() {
        let (answers, heard, _) = ask_ab(
            &[args(true, false), args(true, false), args(false, false)],
            Ok(index_ab()),
            &[],
        );
        let half = answers[0].as_ref().unwrap();
        assert!(half.graph.id("b.py:caller").is_some());
        assert_eq!(answers[1].as_ref().unwrap(), half);
        assert_eq!(answers[2].as_ref().unwrap(), half);
        assert_eq!(
            heard,
            [
                // The file is opened before the indexer is found.
                "deps_opened".to_string(),
                "find".to_string(),
                "lock".to_string(),
                said("indexer_starts"),
                "run".to_string(),
                "release".to_string(),
                said("indexer_ended"),
                // Stored: found again, and read; the file is not opened again.
                "find".to_string(),
                // Not asked to run, the file there: whether it is, then found and read.
                "deps_exists".to_string(),
                "find".to_string(),
            ]
        );
    }

    #[test]
    fn not_asked_to_run_with_no_file_the_half_is_not_stored_and_nothing_is_opened() {
        let (answers, heard, _) = ask_ab(&[args(false, true)], Ok(index_ab()), &[]);
        assert_eq!(answers, [Err(Unavailable::NotStored)]);
        assert_eq!(heard, ["deps_exists", "find"]);
    }

    #[test]
    fn a_run_that_fails_says_the_error_file_after_the_indexer_has_ended() {
        let failed = Unavailable::Failed {
            indexer: "idx".to_string(),
            reason: "it failed".to_string(),
        };
        let (_, heard, tree) = ask_ab(&[args(true, false)], Err(failed.clone()), &[]);
        // Without `errors_file`, the file is not asked for.
        assert!(
            !heard.iter().any(|n| n.starts_with("has_beside")),
            "{heard:?}"
        );
        let errors = format!("errors-{tree}.txt");
        let (answers, heard, _) = ask_ab(
            &[args(true, true)],
            Err(failed.clone()),
            std::slice::from_ref(&errors),
        );
        assert_eq!(answers, [Err(failed)]);
        let ended = heard.iter().position(|n| *n == said("indexer_ended"));
        let from_ended: Vec<&str> = heard[ended.expect("the ended note")..]
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(
            from_ended,
            [
                said("indexer_ended").as_str(),
                &format!("has_beside {errors}"),
                &format!("errors_kept {errors}"),
            ]
        );
        assert_eq!(
            heard[..4],
            [
                "deps_opened".to_string(),
                "find".to_string(),
                "lock".to_string(),
                said("indexer_starts")
            ]
        );
    }
}
