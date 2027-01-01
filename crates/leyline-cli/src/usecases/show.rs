//! `show`: the definition a target names at a commit, after its tree is indexed into the
//! store, with its normalised text, its lineage when the history is indexed, and what the
//! dependency half of its language gives it.

use std::collections::BTreeMap;

use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::error::Error as HistoryError;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::index_history::index_folder_step;
use sorcerer_leyline_history::usecases::lookup::lineages_at;
use sorcerer_leyline_history::usecases::syntactic::{defs_at, index_tree};
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::normalize::{Idents, normalized_text};
use sorcerer_leyline_lang::domain::registry::{Language, by_name};
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::domain::lineage::LineageId;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::reports::show::{ForDef, Shown};
use crate::domain::target::pick;
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::{Notes, RunReason};
use crate::ports::reading::{Reading, RepoView};
use crate::usecases::deps_half::{HalfAsked, language_half, needed};

/// What `show` is asked.
pub(crate) struct Request {
    /// The commit, already resolved: the working folder's id at `WORKTREE`.
    pub(crate) commit: CommitId,
    /// The target as typed: an address, a name, or a hex prefix of a shape or skeleton.
    pub(crate) target: String,
    /// Whether the indexer may run (`--deps`), and then the half is needed.
    pub(crate) deps: DepsArgs,
    /// The revision as typed, which a half that cannot be had names.
    pub(crate) revision: String,
}

/// Each definition's lineage by (path, index in its file).
type Lineages = BTreeMap<(String, u32), LineageId>;

/// Indexes the commit's tree into the store and says so, reads its definitions back, runs
/// the working folder's step when HEAD's history is stored (never the history itself),
/// and reads the lineages, which are `None` while the history is not indexed. Only then
/// is the target resolved: one that names no definition, or several, fails after the
/// index is said. The definition's text is read and normalised, and last the dependency
/// half of its language is asked, at a commit only: when `deps.run`, the indexer may run
/// and a half that cannot be had fails; a half that does not hold the definition is an
/// answer.
pub(crate) fn show<R, S, N, D, W, I, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    request: &Request,
) -> Result<Shown, Error>
where
    R: Repository,
    S: Store + LineageStore,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let mut definitions = definitions_indexed(reading, &request.commit)?;
    let lineages = lineages_if_indexed(reading, &request.commit)?;
    let definition = definitions.swap_remove(pick(&definitions, &request.target)?);
    let lineage = lineages
        .as_ref()
        .and_then(|l| l.get(&(definition.path.clone(), definition.index)))
        .copied();
    let language = by_name(&definition.language).ok_or(Error::UnknownLanguage)?;
    let view = &reading.view;
    let normalized = normalized(view.repo, view.grammars, language, &definition)?;
    let for_def = what_the_half_gives(&reading.view, asking, request, language, &definition)?;
    Ok(Shown {
        definition,
        language: language.name,
        normalized,
        lineage,
        for_def,
    })
}

/// Indexes the tree of `commit` into the store, says so, and reads its definitions back.
fn definitions_indexed<R, S, N, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    commit: &CommitId,
) -> Result<Vec<DefAt>, Error>
where
    R: Repository,
    S: Store,
    N: Notes,
    G: Grammars,
{
    let view = &reading.view;
    let summary = index_tree(
        view.repo,
        &mut *reading.store,
        view.grammars,
        commit,
        view.options,
    )?;
    view.notes.tree_indexed(&summary);
    Ok(defs_at(view.repo, &*reading.store, commit, view.options)?)
}

/// The working folder's step alone, run only when HEAD's record is stored under the
/// options in force, then the lineages of the definitions of `commit`; `None` when the
/// history has not been indexed.
fn lineages_if_indexed<R, S, N, G>(
    reading: &mut Reading<'_, R, S, N, G>,
    commit: &CommitId,
) -> Result<Option<Lineages>, Error>
where
    R: Repository,
    S: Store + LineageStore,
    G: Grammars,
{
    let view = &reading.view;
    index_folder_step(view.repo, &mut *reading.store, view.grammars, view.options)?;
    match lineages_at(view.repo, &*reading.store, commit, view.options) {
        Ok(tracked) => Ok(Some(
            tracked
                .into_iter()
                .map(|t| ((t.def.path, t.def.index), t.lineage))
                .collect(),
        )),
        Err(HistoryError::HistoryNotIndexed(_)) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

/// The text of `definition`, read from its blob, as `language` normalises it, the
/// language made ready by `grammars`.
fn normalized<R: Repository, G: Grammars>(
    repo: &R,
    grammars: &G,
    language: &'static Language,
    definition: &DefAt,
) -> Result<String, Error> {
    let source = repo.read_blob(&definition.blob)?;
    let ready = grammars.ready(language)?;
    normalized_text(ready, &source, definition.index as usize, Idents::Keep)
        .ok_or(Error::DefinitionOutOfRange)
}

/// What the dependency half of `language` at the commit gives `definition`: not asked at
/// the working folder; else asked, the indexer running only when `deps.run`, and then
/// needed.
fn what_the_half_gives<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    request: &Request,
    language: &'static Language,
    definition: &DefAt,
) -> Result<ForDef, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    if view.repo.folder().is_some() {
        return Ok(ForDef::NotAsked);
    }
    let asked = HalfAsked {
        commit: &request.commit,
        language,
        args: &request.deps,
        renames: None,
        leave_out: &[],
        reason: RunReason::Asked,
    };
    let half = language_half(view, asking, asked)?;
    let half: Result<_, Unavailable> = if request.deps.run {
        needed(
            language.name,
            &request.revision,
            Without::LeaveOutDeps,
            half,
        )?
    } else {
        half
    };
    let at = address(&definition.path, &definition.def.name);
    Ok(ForDef::of(half, &at, &definition.path))
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::testing::{At, FakeIndex};
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, CountingGrammars, Heard, HeardHalf, RefusingGrammars};
    use crate::usecases::index_history::index_revs;

    const A: &str = "def target():\n    return 1\n";
    const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

    /// A repository whose one commit holds `a.py` and `b.py`, `caller` calling `target`.
    fn repo_ab() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B);
        repo.commit("ab");
        repo
    }

    /// What the indexer says of `a.py` and `b.py`.
    fn index_ab() -> Vec<u8> {
        let language = sorcerer_leyline_lang::domain::registry::for_path("a.py").unwrap();
        FakeIndex::new(language, &[("a.py", A), ("b.py", B)])
            .refer(At("b.py", "target", 2), "a.py:target")
            .scip()
    }

    /// What `show` of `target` at HEAD of `bench` gives, the indexer asked to run when
    /// `run`, and the notes heard, the ports' calls among them, in order.
    fn show_at_head(
        bench: &mut Bench,
        target: &str,
        run: bool,
    ) -> (Result<Shown, Error>, Vec<String>) {
        let grammars = sorcerer_leyline_lang::adapters::testing::grammars();
        show_at_head_with(bench, target, run, grammars)
    }

    /// What [`show_at_head`] gives, parsing with `grammars`.
    fn show_at_head_with<G: Grammars>(
        bench: &mut Bench,
        target: &str,
        run: bool,
        grammars: &G,
    ) -> (Result<Shown, Error>, Vec<String>) {
        let commit = bench.env.resolve("HEAD").unwrap();
        let mut store = bench.env.open_store().unwrap();
        let heard = Heard::default();
        let mut half = HeardHalf::new(&heard, Ok(index_ab()), &["a.py", "b.py"]);
        let request = Request {
            commit,
            target: target.to_string(),
            deps: DepsArgs {
                run,
                budget_seconds: 60,
                errors_file: false,
            },
            revision: "HEAD".to_string(),
        };
        let shown = show(
            &mut bench.reading_with(&mut store, &heard, grammars),
            &mut half.asking(),
            &request,
        );
        drop(half);
        (shown, heard.notes())
    }

    /// The commit of `a.py` and `b.py`, with a file of no language beside them.
    fn repo_ab_and_text() -> TestRepo {
        let repo = TestRepo::new();
        repo.write("a.py", A)
            .write("b.py", B)
            .write("notes.txt", "target\n");
        repo.commit("ab");
        repo
    }

    #[test]
    fn show_in_a_repository_of_one_language_asks_for_that_language_only() {
        let language = sorcerer_leyline_lang::domain::registry::for_path("a.py").unwrap();
        let mut bench = Bench::new(repo_ab_and_text());
        let counting = CountingGrammars::default();
        let (shown, _) = show_at_head_with(&mut bench, "caller", false, &counting);
        assert_eq!(shown.unwrap().definition.def.name, "caller");
        // Once to index the tree, once to normalise the definition's text.
        assert_eq!(counting.asked(), [language.name, language.name]);
        // The tree is stored: only the definition's text is parsed.
        let again = CountingGrammars::default();
        let (shown, _) = show_at_head_with(&mut bench, "caller", false, &again);
        assert_eq!(shown.unwrap().definition.def.name, "caller");
        assert_eq!(again.asked(), [language.name]);
    }

    #[test]
    fn a_grammar_that_cannot_be_had_stops_show_with_its_words() {
        let language = sorcerer_leyline_lang::domain::registry::for_path("a.py").unwrap();
        let mut bench = Bench::new(repo_ab());
        let (shown, heard) = show_at_head_with(&mut bench, "caller", false, &RefusingGrammars);
        let failure = crate::cli::failure::Failure::from(shown.err().expect("refused"));
        let words = format!(
            "leyline: the {} grammar could not be had: refused for the test",
            language.name
        );
        assert_eq!((failure.code, failure.message), (1, words.clone()));
        assert!(heard.is_empty(), "{heard:?}");
        // The tree stored, the definition's own text is refused the same way.
        show_at_head(&mut bench, "caller", false).0.unwrap();
        let (shown, _) = show_at_head_with(&mut bench, "caller", false, &RefusingGrammars);
        let failure = crate::cli::failure::Failure::from(shown.err().expect("refused"));
        assert_eq!((failure.code, failure.message), (1, words));
    }

    #[test]
    fn not_asked_to_run_the_half_is_not_stored_and_the_lineage_waits_for_the_history() {
        let mut bench = Bench::new(repo_ab());
        let (shown, heard) = show_at_head(&mut bench, "caller", false);
        let shown = shown.unwrap();
        assert_eq!(shown.definition.def.name, "caller");
        assert_eq!(shown.lineage, None);
        assert!(matches!(
            shown.for_def,
            ForDef::Without(Unavailable::NotStored)
        ));
        assert_eq!(heard, ["tree_indexed 2", "deps_exists", "find"]);
        let head = bench.env.resolve("HEAD").unwrap();
        let mut store = bench.env.open_store().unwrap();
        index_revs(&mut bench.reading(&mut store, &Heard::default()), &[head]).unwrap();
        drop(store);
        let (shown, _) = show_at_head(&mut bench, "caller", false);
        assert!(shown.unwrap().lineage.is_some());
    }

    #[test]
    fn asked_to_run_the_half_gives_what_the_definition_uses_after_the_index_is_said() {
        let mut bench = Bench::new(repo_ab());
        let (shown, heard) = show_at_head(&mut bench, "caller", true);
        let shown = shown.unwrap();
        let refs = shown.for_def.refs().expect("the half has the definition");
        assert_eq!(refs.uses, ["a.py:target"]);
        assert!(refs.covered);
        assert_eq!(heard[..2], ["tree_indexed 2", "deps_opened"]);
        assert!(
            heard.iter().any(|n| n.starts_with("indexer_ended")),
            "{heard:?}"
        );
    }

    #[test]
    fn a_target_that_names_nothing_fails_after_the_index_and_before_the_half_is_asked() {
        let mut bench = Bench::new(repo_ab());
        let (shown, heard) = show_at_head(&mut bench, "nosuch", true);
        assert!(
            matches!(&shown, Err(Error::NotOne { target, found }) if target == "nosuch" && found.is_empty()),
            "{:?}",
            shown.err()
        );
        assert_eq!(heard, ["tree_indexed 2"]);
    }
}
