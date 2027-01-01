//! `diff`: the syntactic lists between two revisions, then, unless the dependency half is
//! not asked, the half of both ends and what changed through a dependency, an overlay
//! that changes none of those lists; from HEAD to the working folder, along HEAD's uses.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use sorcerer_leyline_deps::domain::config::config_of;
use sorcerer_leyline_deps::domain::through::{Through, through_dependency};
use sorcerer_leyline_deps::domain::tree::TreeDeps;
use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::semantic_diff::SemanticDiff;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::diff::semantic_diff;
use sorcerer_leyline_lang::domain::registry::Language;
use sorcerer_leyline_lang::domain::renames::Renames;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::reports::deps_half::skipped;
use crate::domain::reports::diff::{Diffed, Ends, Half, NotAsked, TO_MATCH};
use crate::domain::revision::Revision;
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::{Notes, RunReason};
use crate::ports::reading::{Reading, RepoView};
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::deps_half::{HalfAsked, cannot_be_had, language_half, languages_at, needed};
use crate::usecases::index_history::index_revs;
use crate::usecases::through_folder::{self, diff_at_folder};

/// What `diff` is asked.
pub(crate) struct Request<'a> {
    /// The revision compared from, already resolved: never the working folder.
    pub(crate) from: Revision,
    /// The revision compared to, already resolved: the working folder's id at
    /// `WORKTREE`.
    pub(crate) to: Revision,
    /// How the dependency half is asked; none when it is not (`--no-deps`).
    pub(crate) deps: Option<&'a DepsArgs>,
    /// How a half that is needed and cannot be had says to go without it.
    pub(crate) without: Without,
    /// What HEAD's half that cannot be had does to a diff from HEAD to the folder.
    pub(crate) strict: Strict,
}

/// What HEAD's half that cannot be had does to a diff from HEAD to the working folder.
#[derive(Clone, Copy)]
pub(crate) enum Strict {
    /// The answer goes on without it, saying so through the notes when there is something
    /// to do: `diff`.
    GoOn,
    /// The command fails, as between two commits: `city --deps`.
    Fail,
}

/// Indexes the history reachable from both revisions and says so, reads the semantic
/// diff from one to the other, then what is [`found`] about the dependency half.
pub(crate) fn diff<R, S, N, D, W, I, F, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    folder: &F,
    request: &Request<'_>,
) -> Result<Diffed, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    F: WorkingFolder,
    G: Grammars,
{
    let (from, to) = (&request.from.commit, &request.to.commit);
    index_revs(reading, &[from.clone(), to.clone()])?;
    let view = &reading.view;
    let d = semantic_diff(
        view.repo,
        &mut *reading.store,
        view.grammars,
        from,
        to,
        view.options,
    )?;
    let half = found(view, asking, &*reading.store, folder, request, &d)?;
    Ok(Diffed {
        from: from.clone(),
        to: to.clone(),
        diff: d,
        half,
    })
}

/// The dependency half of the diff `d` and what changed through a dependency, unless the
/// half is not asked. A half that is needed and cannot be had fails, as `without` says.
/// From HEAD to the working folder, what the folder's edits reach is followed along
/// HEAD's uses ([`diff_at_folder`], the folder read from `store` and `folder`), and
/// `strict` says what HEAD's half that cannot be had does. To the folder from another
/// revision, the half is not asked.
pub(crate) fn found<R, N, D, W, I, S, F, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    store: &S,
    folder: &F,
    request: &Request<'_>,
    d: &SemanticDiff,
) -> Result<Half, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    S: Store,
    F: WorkingFolder,
    G: Grammars,
{
    let base = view.repo.folder().map(|f| f.base.clone());
    // From HEAD to the working folder, HEAD's uses are followed.
    if let Some(args) = request.deps
        && base.as_ref() == Some(&request.from.commit)
    {
        let needed = match request.strict {
            Strict::GoOn => None,
            Strict::Fail => Some(request.without),
        };
        let asked = through_folder::Request {
            base: &request.from.commit,
            folder: &request.to.commit,
            diff: d,
            args,
            needed,
        };
        return Ok(Half::Folder(diff_at_folder(
            view, asking, store, folder, &asked,
        )?));
    }
    // Otherwise the dependency half is not asked of the folder, whose first revision is
    // not HEAD or which was given `--no-deps`.
    let at_folder = base.is_some();
    let why = match (request.deps, at_folder) {
        (Some(args), false) => return between_commits(view, asking, request, d, args),
        (Some(_), true) => NotAsked::OnlyFromHead,
        (None, true) => NotAsked::NoDepsAtTheFolder,
        (None, false) => NotAsked::NoDeps,
    };
    let languages = languages_of_either(view, request)?;
    Ok(Half::NotAsked {
        languages: languages
            .into_iter()
            .map(|l| (l.name, skipped(l)))
            .collect(),
        why,
    })
}

/// Each language with a file at either end, in name order: `from`'s read first.
fn languages_of_either<R: Repository, N, G>(
    view: &RepoView<'_, R, N, G>,
    request: &Request<'_>,
) -> Result<Vec<&'static Language>, Error> {
    let mut languages = languages_at(view, &request.from.commit)?;
    languages.extend(languages_at(view, &request.to.commit)?);
    Ok(languages.into_values().collect())
}

/// The halves of both ends ([`ends`]) and what changed through a dependency.
fn between_commits<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    request: &Request<'_>,
    d: &SemanticDiff,
    args: &DepsArgs,
) -> Result<Half, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let ends = ends(view, asking, request, d, args)?;
    let through = through(&ends, d);
    Ok(Half::Commits { ends, through })
}

/// The dependency half of both ends, for each language with a file at either end: both
/// halves, or why one is missing, `from`'s first. Both ends are asked with the diff's
/// renames. When `from` has no half, `to` is not asked. An end with no file of the
/// language is not asked either: it is an empty half, with the other end's indexer.
/// The half is needed: the first end, in that order, whose half cannot be had fails the
/// command, naming its revision as written, and nothing more is asked. When both ends
/// have a file of the language, they are then brought to leave out the same files
/// ([`even`]).
fn ends<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    request: &Request<'_>,
    d: &SemanticDiff,
    args: &DepsArgs,
) -> Result<Ends, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let (from, a) = (&request.from.commit, request.from.typed.as_str());
    let (to, b) = (&request.to.commit, request.to.typed.as_str());
    let at_from = languages_at(view, from)?;
    let at_to = languages_at(view, to)?;
    let mut languages = at_from.clone();
    languages.extend(&at_to);
    let renames = Some(&d.renames);
    let without = request.without;
    let empty = |half: &TreeDeps| TreeDeps::empty(half.language, half.indexer.clone());
    languages
        .into_values()
        .map(|l| {
            let ask = |asking: &mut Asking<'_, D, W, I>, commit, revision| {
                let half = language_half(
                    view,
                    asking,
                    HalfAsked {
                        commit,
                        language: l,
                        args,
                        renames,
                        leave_out: &[],
                        reason: RunReason::Asked,
                    },
                )?;
                needed(l.name, revision, without, half)
            };
            let both = match (at_from.contains_key(l.name), at_to.contains_key(l.name)) {
                (true, true) => match ask(asking, from, a)? {
                    Err(why) => Err(why),
                    Ok(at_from) => match ask(asking, to, b)? {
                        Err(why) => Err(why),
                        Ok(at_to) => {
                            let ends = [(from, a, at_from), (to, b, at_to)];
                            Ok(even(view, asking, l, args, renames, ends, without)?)
                        }
                    },
                },
                (true, false) => ask(asking, from, a)?.map(|at_from| {
                    let at_to = empty(&at_from);
                    (at_from, at_to)
                }),
                (false, _) => ask(asking, to, b)?.map(|at_to| (empty(&at_to), at_to)),
            };
            Ok((l.name, both))
        })
        .collect()
}

/// How many times `diff` asks an end again to leave out the files of [`uneven`].
const ASKED_AGAIN: usize = 2;

/// The files `covers` holds and covers that `other` lists as not covered: those to ask
/// `covers`'s end again to leave out. A file `covers` does not hold is never one.
fn uneven(covers: &TreeDeps, other: &TreeDeps) -> BTreeSet<String> {
    let held: BTreeSet<&str> = covers.files.iter().map(|(path, _)| path.as_str()).collect();
    let not_covered: BTreeSet<&str> = covers.not_covered.iter().map(|f| f.path.as_str()).collect();
    other
        .not_covered
        .iter()
        .map(|f| f.path.as_str())
        .filter(|path| held.contains(path) && !not_covered.contains(path))
        .map(str::to_string)
        .collect()
}

/// The two halves of `language`, `from`'s and `to`'s, each given with its commit and
/// its revision as written, brought to leave out the same files (indexer-failures
/// design, 6.5). While a file is [`uneven`], each end in turn that covers some, as the
/// halves are when its turn comes, is asked again with them left out too, besides those
/// it was last asked to leave out, each with the why [`TO_MATCH`], a line through the
/// notes saying so before the indexer runs. An end is asked again at most
/// [`ASKED_AGAIN`] times. When a file is still uneven and no end can be asked again, the
/// command fails, naming the files not covered at either end; when an ask fails for any
/// reason but the engine's own (the dependency file, the dependency directory, which
/// fail as they would for the first ask), likewise, with that ask's reason.
fn even<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    language: &'static Language,
    args: &DepsArgs,
    renames: Option<&Renames>,
    ends: [(&CommitId, &str, TreeDeps); 2],
    without: Without,
) -> Result<(TreeDeps, TreeDeps), Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    if config_of(language).is_none() {
        let [(_, _, at_from), (_, _, at_to)] = ends;
        return Ok((at_from, at_to));
    }
    let revisions = [ends[0].1, ends[1].1];
    let mut halves = ends.map(|(commit, _, half)| (commit, half));
    let mut leave_out: [Vec<(String, String)>; 2] = [Vec::new(), Vec::new()];
    let mut asked = [0; 2];
    loop {
        let mut any_uneven = false;
        let mut asked_now = false;
        for end in 0..2 {
            // After the other end's ask of this round, if there was one.
            let uneven = uneven(&halves[end].1, &halves[1 - end].1);
            if uneven.is_empty() {
                continue;
            }
            any_uneven = true;
            if asked[end] == ASKED_AGAIN {
                continue;
            }
            asked[end] += 1;
            asked_now = true;
            leave_out[end].extend(
                uneven
                    .iter()
                    .map(|path| (path.clone(), TO_MATCH.to_string())),
            );
            let (commit, half) = &mut halves[end];
            let reason = RunReason::ToMatch {
                without: &uneven,
                other_end: revisions[1 - end],
            };
            let again = language_half(
                view,
                asking,
                HalfAsked {
                    commit,
                    language,
                    args,
                    renames,
                    leave_out: &leave_out[end],
                    reason,
                },
            )?;
            match again {
                Ok(again) => *half = again,
                Err(why @ (Unavailable::Local { .. } | Unavailable::Store { .. })) => {
                    return Err(cannot_be_had(language.name, revisions[end], &why, without));
                }
                Err(why) => return Err(never_even(language, revisions, &halves, Some(why))),
            }
        }
        if !any_uneven {
            let [(_, at_from), (_, at_to)] = halves;
            return Ok((at_from, at_to));
        }
        if !asked_now {
            return Err(never_even(language, revisions, &halves, None));
        }
    }
}

/// The failure of a `diff` whose two ends cannot be brought to leave out the same files
/// of `language`: the revisions as written, then the files not covered at either half,
/// each once, sorted, then, when it was an ask that failed, `why` it did.
fn never_even(
    language: &Language,
    [a, b]: [&str; 2],
    halves: &[(&CommitId, TreeDeps); 2],
    why: Option<Unavailable>,
) -> Error {
    let paths: BTreeSet<&str> = halves
        .iter()
        .flat_map(|(_, half)| half.not_covered.iter().map(|f| f.path.as_str()))
        .collect();
    Error::NeverEven {
        language: language.name.to_string(),
        revisions: [a.to_string(), b.to_string()],
        not_covered: paths.into_iter().map(str::to_string).collect(),
        why: why.map(Box::new),
    }
}

/// What changed through a dependency in every language with the half at both ends,
/// as one list: causes by definitions affected, most first, then by address; the
/// definitions with no cause by address. `None` when no language has the half.
fn through(ends: &Ends, d: &SemanticDiff) -> Option<Through> {
    let mut merged: Option<Through> = None;
    for (_, both) in ends {
        let Ok((at_from, at_to)) = both else {
            continue;
        };
        let t = through_dependency(at_from, at_to, d);
        let m = merged.get_or_insert_with(|| Through {
            total: 0,
            causes: Vec::new(),
            unattributed: Vec::new(),
        });
        m.total += t.total;
        m.causes.extend(t.causes);
        m.unattributed.extend(t.unattributed);
    }
    if let Some(m) = &mut merged {
        m.causes
            .sort_by(|x, y| (Reverse(x.affected), &x.cause).cmp(&(Reverse(y.affected), &y.cause)));
        m.unattributed.sort_by(|x, y| x.address.cmp(&y.address));
    }
    merged
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::testing::{At as Place, FakeIndex};
    use sorcerer_leyline_lang::domain::registry::for_path;
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardFolder, HeardHalf};
    use crate::domain::folder_keys::WORKTREE;
    use crate::domain::reports::deps_half::HalfOf;
    use crate::domain::reports::diff::{Entry, ONLY_FROM_HEAD};

    const A: &str = "def target():\n    return 1\n";
    /// `target` with its body edited.
    const A_EDITED: &str = "def target():\n    return 2\n";
    const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

    /// The name of the language of `a.py` and `b.py`.
    fn language() -> &'static str {
        for_path("a.py").expect("a registered language").name
    }

    /// What the indexer says of `a.py` and `b.py`, at either commit.
    fn index() -> Vec<u8> {
        let language = for_path("a.py").expect("a registered language");
        FakeIndex::new(language, &[("a.py", A), ("b.py", B)])
            .refer(Place("b.py", "target", 2), "a.py:target")
            .scip()
    }

    /// A bench of two commits, the second editing `target`; with `edited_folder`, the
    /// folder edits it again and is read.
    fn two_commits(edited_folder: bool) -> Bench {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B);
        repo.commit("one");
        repo.write("a.py", A_EDITED);
        repo.commit("two");
        if edited_folder {
            repo.write("a.py", A);
        }
        Bench::new(repo)
    }

    /// The diff from `a` to `b` on `bench`, with the half asked when `deps` and the
    /// indexer giving `index`: what it found and the notes heard.
    fn diffed(
        bench: &mut Bench,
        [a, b]: [&str; 2],
        deps: bool,
        index: Result<Vec<u8>, Unavailable>,
    ) -> (Result<Diffed, Error>, Vec<String>) {
        let revision = |bench: &mut Bench, typed: &str| Revision {
            commit: bench.env.resolve(typed).unwrap(),
            typed: typed.to_string(),
        };
        let (from, to) = (revision(bench, a), revision(bench, b));
        let args = DepsArgs {
            run: true,
            budget_seconds: 60,
            errors_file: false,
        };
        let request = Request {
            from,
            to,
            deps: deps.then_some(&args),
            without: Without::NoDeps,
            strict: Strict::GoOn,
        };
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let mut half = HeardHalf::new(&heard, index, &["a.py", "b.py"]);
        let folder = HeardFolder {
            heard: &heard,
            changed: Vec::new(),
        };
        let found = diff(
            &mut bench.reading(&mut store, &heard),
            &mut half.asking(),
            &folder,
            &request,
        );
        drop(half);
        (found, heard.notes())
    }

    /// Under `--no-deps` the history is said and nothing is asked of the half: each
    /// language says why it has none.
    #[test]
    fn without_the_half_nothing_is_asked_and_each_language_says_why() {
        let mut bench = two_commits(false);
        let (found, heard) = diffed(&mut bench, ["HEAD~1", "HEAD"], false, Ok(index()));
        let found = found.unwrap();
        assert_eq!(heard, ["history_indexed 2"]);
        let changed: Vec<&str> = found
            .diff
            .changed
            .iter()
            .map(|c| c.address.as_str())
            .collect();
        assert_eq!(changed, ["a.py:target"]);
        assert!(matches!(
            &found.half,
            Half::NotAsked { languages, why: NotAsked::NoDeps }
                if matches!(languages[..], [(name, Unavailable::Skipped)] if name == language())
        ));
    }

    /// Between two commits, after the history, the first end's half is asked, then the
    /// second's; the edit of `target` reaches its caller.
    #[test]
    fn between_commits_the_ends_are_asked_in_turn_after_the_history() {
        let mut bench = two_commits(false);
        let (found, heard) = diffed(&mut bench, ["HEAD~1", "HEAD"], true, Ok(index()));
        let found = found.unwrap();
        assert_eq!(heard[0], "history_indexed 2");
        assert_eq!(heard.iter().filter(|n| *n == "run").count(), 2, "{heard:?}");
        let Half::Commits { ends, through } = &found.half else {
            panic!("the half between two commits");
        };
        assert!(matches!(ends[..], [(name, Ok(_))] if name == language()));
        let through = through.as_ref().expect("both ends had the half");
        let causes: Vec<&str> = through.causes.iter().map(|c| c.cause.as_str()).collect();
        assert_eq!(causes, ["a.py:target"]);
    }

    /// The first end whose half cannot be had fails the diff naming its revision as
    /// written, and the second end is not asked.
    #[test]
    fn the_first_end_that_cannot_be_had_fails_and_the_second_is_not_asked() {
        let mut bench = two_commits(false);
        let failed = Err(Unavailable::Failed {
            indexer: "an-indexer".to_string(),
            reason: "no".to_string(),
        });
        let (found, heard) = diffed(&mut bench, ["HEAD~1", "HEAD"], true, failed);
        assert!(
            matches!(&found, Err(Error::HalfCannotBeHad { revision, .. }) if revision == "HEAD~1"),
            "{:?}",
            found.err()
        );
        assert_eq!(heard.iter().filter(|n| *n == "run").count(), 1, "{heard:?}");
    }

    /// To the working folder from another revision than HEAD, the half is not asked,
    /// each language left out only from HEAD; from HEAD, HEAD's table is asked and the
    /// folder's inputs compared.
    #[test]
    fn to_the_folder_the_half_is_asked_only_from_head() {
        let mut bench = two_commits(true);
        let (found, heard) = diffed(&mut bench, ["HEAD~1", WORKTREE], true, Ok(index()));
        let found = found.unwrap();
        assert!(!heard.iter().any(|n| n == "run" || n.starts_with("inputs")));
        assert!(matches!(
            found.half,
            Half::NotAsked {
                why: NotAsked::OnlyFromHead,
                ..
            }
        ));
        let entries = found.half.languages();
        assert!(matches!(
            entries[..],
            [Entry {
                half: HalfOf::LeftOut(ONLY_FROM_HEAD),
                ..
            }]
        ));
        let (found, heard) = diffed(&mut bench, ["HEAD", WORKTREE], true, Ok(index()));
        assert!(matches!(found.unwrap().half, Half::Folder(_)));
        assert!(
            heard
                .last()
                .is_some_and(|n| n.starts_with("inputs_changed"))
        );
    }
}
