//! What the working folder's edits reach: the dependency half of a diff from HEAD to the
//! folder, found by following HEAD's uses back from the definitions the folder edited,
//! with the definitions the answer cannot speak for. The folder is not indexed.

use sorcerer_leyline_history::{CommitId, SemanticDiff};
use sorcerer_leyline_store::SqliteStore;

use crate::adapters::disk_folder::DiskFolder;
use crate::adapters::env::Env;
use crate::cli::deps_words::{half_json, head_json, unavailable_json};
use crate::cli::failure::Failure;
use crate::cli::render::DepLanguageJson;
use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::questions::tables::Tables;
use crate::domain::reports::deps_half::HalfOf;
use crate::domain::through_folder::{FolderThrough, reached};
use crate::ports::notes::Notes;
use crate::usecases::deps_half::{StoredTable, language_places, languages_at};
use crate::usecases::questions::folder::{compare_inputs, widen, worktree_of};

/// The reason of a language's entry that has a file in the folder and none at HEAD.
const NO_FILE_AT_HEAD: &str = "no file of the language at HEAD";

/// The dependency half of a diff from HEAD to the working folder.
pub(crate) struct AtFolder {
    /// One entry for each language with a file at HEAD or in the folder, in name order.
    pub(crate) languages: Vec<DepLanguageJson>,
    /// None when no language's table at HEAD was had.
    pub(crate) through: Option<FolderThrough>,
    pub(crate) inputs_changed: Vec<String>,
}

/// The dependency half of `diff`, from `base`, the folder's base, to `folder`, whose step
/// `store` has indexed. Each language with a file at HEAD has its table at HEAD asked;
/// one that cannot be had is said in its entry, and, when there is something to do,
/// on stderr as `users --at WORKTREE` would fail with it; only a failure of the asking
/// fails the command. The folder is read as the folder's `users` reads it, and the uses of
/// each table had are followed back from the definitions the folder added or changed,
/// and, apart, from those the answer cannot speak for. With `needed` (`Some(without)`),
/// a half that cannot be had fails the command for the reasons that fail one
/// ([`crate::usecases::deps_half::needed`]); a reason that does not fail goes on, said
/// in its language's entry only: with `needed` set nothing is said on stderr, whatever
/// the reason.
pub(crate) fn diff_at_folder(
    env: &Env,
    store: &SqliteStore,
    base: &CommitId,
    folder: &CommitId,
    diff: &SemanticDiff,
    args: &DepsArgs,
    needed: Option<Without>,
) -> Result<AtFolder, Failure> {
    let at_head = languages_at(&env.view(), base)?;
    let mut all = at_head.clone();
    all.extend(languages_at(&env.view(), folder)?);
    let mut deps = env.dependency_half();
    // Built here, not by `tables`, which fails on a half that cannot be had. No target is
    // found in these tables, so `without_indexer`, which only `find` reads, means nothing.
    let mut tables = Tables {
        tables: Vec::new(),
        languages: Vec::new(),
        without_indexer: false,
    };
    let mut languages = Vec::new();
    for language in all.into_values() {
        if !at_head.contains_key(language.name) {
            languages.push(half_json(language.name, &HalfOf::LeftOut(NO_FILE_AT_HEAD)));
            continue;
        }
        let half = language_places(
            &env.view(),
            &mut deps.asking(),
            base,
            language,
            args,
            StoredTable::MayAnswer,
        )?;
        let half = match needed {
            Some(without) => {
                crate::usecases::deps_half::needed(language.name, "HEAD", without, half)?
            }
            None => half,
        };
        match half {
            Ok(table) => {
                languages.push(head_json(language.name, &table.places));
                tables.tables.push(table.places);
                tables.languages.push(language.name);
            }
            Err(why) => {
                // What a question at the folder would fail with, and its advice.
                if needed.is_none() {
                    env.notes.half_missing(language.name, "HEAD", &why);
                }
                languages.push(unavailable_json(language.name, &why));
            }
        }
    }
    let mut w = worktree_of(&env.view(), store, folder, diff)?;
    widen(&env.view(), &mut w, &tables)?;
    let disk = DiskFolder::new(&env.repo, &env.options);
    compare_inputs(&env.view(), &disk, &mut w, &tables.languages)?;
    let through = (!tables.tables.is_empty()).then(|| reached(&w, &tables, diff));
    Ok(AtFolder {
        languages,
        through,
        inputs_changed: w.inputs_changed,
    })
}
