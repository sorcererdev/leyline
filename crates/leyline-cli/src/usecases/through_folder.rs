//! What the working folder's edits reach: the dependency half of a diff from HEAD to the
//! folder, found by following HEAD's uses back from the definitions the folder edited,
//! with the definitions the answer cannot speak for. The folder is not indexed.

use sorcerer_leyline_deps::domain::places::Places;
use sorcerer_leyline_deps::domain::unavailable::Unavailable;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::semantic_diff::SemanticDiff;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::questions::tables::Tables;
use crate::domain::reports::diff::{AtFolder, AtHead};
use crate::domain::through_folder::reached;
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::Notes;
use crate::ports::reading::RepoView;
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::deps_half::{StoredTable, language_places, languages_at, needed};
use crate::usecases::questions::folder::{compare_inputs, widen, worktree_of};

/// What the dependency half of a diff from HEAD to the working folder is asked.
pub(crate) struct Request<'a> {
    /// The folder's base: HEAD.
    pub(crate) base: &'a CommitId,
    /// The folder's id, whose step the store has indexed.
    pub(crate) folder: &'a CommitId,
    /// The semantic diff from `base` to `folder`.
    pub(crate) diff: &'a SemanticDiff,
    pub(crate) args: &'a DepsArgs,
    /// `Some(without)` when a half that cannot be had fails the command for the reasons
    /// that fail one ([`needed`]), as `without` says.
    pub(crate) needed: Option<Without>,
}

/// The dependency half of `diff` from the folder's base to the folder. Each language with
/// a file at HEAD has its table at HEAD asked; one that cannot be had is said in its
/// entry, and, when there is something to do, through the notes as `users --at WORKTREE`
/// would fail with it; only a failure of the asking fails the command. The folder is read
/// from `store` as the folder's `users` reads it (widened, its inputs compared through
/// `folder`), and the uses of each table had are followed back from the definitions the
/// folder added or changed, and, apart, from those the answer cannot speak for. With
/// `needed` set, a half that cannot be had fails the command for the reasons that fail
/// one; a reason that does not fail goes on, said in its language's entry only: with
/// `needed` set nothing is said through the notes, whatever the reason.
pub(crate) fn diff_at_folder<R, N, D, W, I, S, F, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    store: &S,
    folder: &F,
    asked: &Request<'_>,
) -> Result<AtFolder, Error>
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
    let (entries, tables) = heads_tables(view, asking, asked)?;
    let mut w = worktree_of(view, store, asked.folder, asked.diff)?;
    widen(view, &mut w, &tables)?;
    compare_inputs(view, folder, &mut w, &tables.languages)?;
    let through = (!tables.tables.is_empty()).then(|| reached(&w, &tables, asked.diff));
    Ok(AtFolder {
        languages: with_their_tables(entries, tables.tables),
        through,
        inputs_changed: std::mem::take(&mut w.inputs_changed),
        worktree: Box::new(w),
    })
}

/// Each language, with what it has at HEAD before its table is given back to it.
type Heads = Vec<(&'static str, Head)>;

/// What a language has at HEAD, before its table is given back to its entry.
enum Head {
    NoFile,
    /// Its table is the next of the tables had.
    Had,
    NotHad(Unavailable),
}

/// Each language with a file at HEAD or in the folder, in name order, with what it has
/// at HEAD; and the tables had, in the same order. Built here, not by the questions'
/// `tables`, which fails on a half that cannot be had. No target is found in these
/// tables, so `without_indexer`, which only finding one reads, means nothing.
fn heads_tables<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    asked: &Request<'_>,
) -> Result<(Heads, Tables), Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let at_head = languages_at(view, asked.base)?;
    let mut all = at_head.clone();
    all.extend(languages_at(view, asked.folder)?);
    let mut tables = Tables {
        tables: Vec::new(),
        languages: Vec::new(),
        without_indexer: false,
    };
    let mut entries = Vec::new();
    for language in all.into_values() {
        if !at_head.contains_key(language.name) {
            entries.push((language.name, Head::NoFile));
            continue;
        }
        let half = language_places(
            view,
            asking,
            asked.base,
            language,
            asked.args,
            StoredTable::MayAnswer,
        )?;
        let half = match asked.needed {
            Some(without) => needed(language.name, "HEAD", without, half)?,
            None => half,
        };
        match half {
            Ok(table) => {
                entries.push((language.name, Head::Had));
                tables.tables.push(table.places);
                tables.languages.push(language.name);
            }
            Err(why) => {
                // What a question at the folder would fail with, and its advice.
                if asked.needed.is_none() {
                    view.notes.half_missing(language.name, "HEAD", &why);
                }
                entries.push((language.name, Head::NotHad(why)));
            }
        }
    }
    Ok((entries, tables))
}

/// The entries, each language had given back its table: the tables are in the order of
/// the entries that had one.
fn with_their_tables(entries: Heads, tables: Vec<Places>) -> Vec<(&'static str, AtHead)> {
    let mut tables = tables.into_iter();
    entries
        .into_iter()
        .map(|(language, head)| {
            let at_head = match head {
                Head::NoFile => AtHead::NoFile,
                Head::Had => AtHead::Had(tables.next().expect("a table for each one had")),
                Head::NotHad(why) => AtHead::NotHad(why),
            };
            (language, at_head)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use sorcerer_leyline_deps::testing::{At as Place, FakeIndex};
    use sorcerer_leyline_history::usecases::diff::semantic_diff;
    use sorcerer_leyline_lang::domain::registry::for_path;
    use sorcerer_leyline_testkit::TestRepo;

    use super::*;
    use crate::adapters::testing::{Bench, Heard, HeardFolder, HeardHalf};
    use crate::domain::folder_keys::WORKTREE;
    use crate::usecases::index_history::index_revs;

    const A: &str = "def target():\n    return 1\n";
    /// `target` with its body edited.
    const A_EDITED: &str = "def target():\n    return 2\n";
    const B: &str = "from a import target\n\n\ndef caller():\n    return target()\n";

    /// The name of the language of `a.py` and `b.py`.
    fn language() -> &'static str {
        for_path("a.py").expect("a registered language").name
    }

    /// What the indexer says of `a.py` and `b.py`.
    fn index() -> Vec<u8> {
        let language = for_path("a.py").expect("a registered language");
        FakeIndex::new(language, &[("a.py", A), ("b.py", B)])
            .refer(Place("b.py", "target", 2), "a.py:target")
            .scip()
    }

    /// The half of a diff from HEAD to a folder that edits `target`, with HEAD's table
    /// run to `index` and `needed`: what it found, and the notes heard from the first
    /// ask of the half, the twelve first digits of HEAD's id last.
    fn at_folder(
        index: Result<Vec<u8>, Unavailable>,
        needed: Option<Without>,
    ) -> (Result<AtFolder, Error>, Vec<String>, String) {
        let repo = TestRepo::new();
        repo.write("a.py", A).write("b.py", B);
        repo.commit("one");
        repo.write("a.py", A_EDITED);
        let mut bench = Bench::new(repo);
        let base = bench.env.resolve("HEAD").unwrap();
        let folder = bench.env.resolve(WORKTREE).unwrap();
        let mut store = bench.env.open_store().unwrap();
        let before = Heard::default();
        index_revs(
            &mut bench.reading(&mut store, &before),
            std::slice::from_ref(&folder),
        )
        .unwrap();
        let env = &bench.env;
        let diff = semantic_diff(
            &env.repo,
            &mut store,
            sorcerer_leyline_lang::adapters::testing::grammars(),
            &base,
            &folder,
            &env.options,
        )
        .unwrap();
        let heard = Heard::default();
        let mut half = HeardHalf::new(&heard, index, &["a.py", "b.py"]);
        let disk = HeardFolder {
            heard: &heard,
            changed: Vec::new(),
        };
        let args = DepsArgs {
            run: true,
            budget_seconds: 60,
            errors_file: false,
        };
        let asked = Request {
            base: &base,
            folder: &folder,
            diff: &diff,
            args: &args,
            needed,
        };
        let found = diff_at_folder(
            &bench.view(&heard),
            &mut half.asking(),
            &store,
            &disk,
            &asked,
        );
        drop(half);
        (found, heard.notes(), base.0.to_hex()[..12].to_string())
    }

    /// HEAD's table is asked first, then the folder's inputs on HEAD; the edit of
    /// `target` reaches its caller along HEAD's uses.
    #[test]
    fn heads_table_is_had_then_the_folder_read_and_its_edits_followed() {
        let (found, heard, head) = at_folder(Ok(index()), None);
        let found = found.unwrap();
        assert_eq!(heard.last(), Some(&format!("inputs_changed {head}")));
        let ran = heard.iter().position(|n| n.starts_with("indexer_ended"));
        assert!(ran.is_some_and(|ran| ran + 2 == heard.len()), "{heard:?}");
        assert!(matches!(
            found.languages[..],
            [(name, AtHead::Had(_))] if name == language()
        ));
        let through = found.through.expect("a table was had");
        let causes: Vec<(&str, Vec<&str>)> = through
            .causes
            .iter()
            .map(|c| {
                let users = c.definitions.iter().map(|d| d.address.as_str()).collect();
                (c.cause.as_str(), users)
            })
            .collect();
        assert_eq!(causes, [("a.py:target", vec!["b.py:caller"])]);
    }

    /// A table that cannot be had is said, before the folder is read, and the answer
    /// goes on without it; when it is needed, the command fails naming HEAD, before the
    /// folder is read.
    #[test]
    fn a_table_that_cannot_be_had_is_said_unless_it_is_needed() {
        let failed = || {
            Err(Unavailable::Failed {
                indexer: "an-indexer".to_string(),
                reason: "no".to_string(),
            })
        };
        let (found, heard, head) = at_folder(failed(), None);
        let found = found.unwrap();
        assert_eq!(
            heard[heard.len() - 2..],
            [
                format!("half_missing {} HEAD", language()),
                format!("inputs_changed {head}")
            ]
        );
        assert!(matches!(
            found.languages[..],
            [(name, AtHead::NotHad(_))] if name == language()
        ));
        assert!(found.through.is_none());
        let (found, heard, _) = at_folder(failed(), Some(Without::LeaveOutDeps));
        assert!(
            matches!(&found, Err(Error::HalfCannotBeHad { revision, .. }) if revision == "HEAD"),
            "{:?}",
            found.err()
        );
        assert!(
            !heard
                .iter()
                .any(|n| n.starts_with("half_missing") || n.starts_with("inputs")),
            "{heard:?}"
        );
    }
}
