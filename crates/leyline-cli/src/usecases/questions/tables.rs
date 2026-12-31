//! What `users`, `uses` and `reach` are answered from: the table of names of each
//! language at the revision asked, with the view that writes its definitions, and the
//! definition a target names among them. At a commit, the commit's tables; at the working
//! folder, HEAD's, with the folder read beside them.

use sorcerer_leyline_deps::domain::config::config_of;
use sorcerer_leyline_deps::ports::workplace::Workplace;
use sorcerer_leyline_history::domain::def_at::DefAt;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::syntactic::{defs_at, index_tree, language_files};
use sorcerer_leyline_lang::domain::address::address;
use sorcerer_leyline_lang::domain::registry::for_path;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use crate::domain::deps_request::{DepsArgs, Without};
use crate::domain::questions::lists::Listing;
use crate::domain::questions::tables::{Tables, Target, find_with, no_indexer, no_indexer_failure};
use crate::domain::questions::view::View;
use crate::domain::questions::worktree::{find_in_folder, leave_out_removed};
use crate::domain::shown::shown;
use crate::error::Error;
use crate::ports::asking::Asking;
use crate::ports::deps_file::DepsFile;
use crate::ports::indexers::Indexers;
use crate::ports::notes::Notes;
use crate::ports::reading::RepoView;
use crate::ports::store_file::StoreFile;
use crate::ports::working_folder::WorkingFolder;
use crate::usecases::deps_half::{
    StoredTable, cannot_be_had, language_places, languages_at, needed,
};
use crate::usecases::questions::folder::{compare_inputs, read_folder, widen};

/// What each of the three questions is asked besides its targets.
pub(crate) struct Asked {
    /// The revision, resolved.
    pub(crate) at: At,
    /// The revision as typed: the tables at a commit, and a path under which no file is
    /// read, are said at it.
    pub(crate) typed: String,
    pub(crate) tables: TablesAsked,
    pub(crate) listing: Listing,
}

/// The revision a question is asked of.
pub(crate) enum At {
    /// A commit.
    Commit(CommitId),
    /// The working folder, already read and held by the repository: its id.
    Folder(CommitId),
}

/// How the tables are had: whether a table stored may answer (`--fresh` says not), and
/// how many seconds one run of the indexer may take.
pub(crate) struct TablesAsked {
    pub(crate) stored: StoredTable,
    pub(crate) indexer_budget: u64,
}

/// What a question is answered from: the tables, and the view that writes their
/// definitions as the answer does.
pub(crate) struct AnsweredFrom {
    pub(crate) tables: Tables,
    pub(crate) view: View,
    /// The commit of the tables, at a commit; the folder's id at the folder.
    commit: CommitId,
}

/// The tables and the view of the revision asked. At a commit: the commit's tables. At
/// the working folder: HEAD's tables, then the folder read (the store opened, the history
/// said), its edits widened, its inputs compared, and HEAD's tables made the folder's (a
/// definition the folder removed written nowhere, the files not read the folder's).
pub(crate) fn answered_from<R, N, D, W, I, S, F, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    store: &mut S,
    folder: &F,
    asked: &Asked,
) -> Result<AnsweredFrom, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    S: StoreFile,
    F: WorkingFolder,
    G: Grammars,
{
    match &asked.at {
        At::Commit(commit) => {
            let tables = tables(view, asking, commit, &asked.typed, &asked.tables)?;
            let view = View {
                at: commit.0.to_hex(),
                folder: None,
            };
            Ok(AnsweredFrom {
                tables,
                view,
                commit: commit.clone(),
            })
        }
        At::Folder(id) => at_folder(view, asking, store, folder, id, &asked.tables),
    }
}

/// The definition `target` names among those the question is answered from. At a commit,
/// when none is found and a language with no indexer has a file, the definitions of those
/// languages are read from the store, opened then ([`Error::NoIndexer`] for the one it
/// names); at the working folder, among the folder's definitions, with HEAD's it
/// continues.
pub(crate) fn find_target<R: Repository, N, S: StoreFile, G: Grammars>(
    view: &RepoView<'_, R, N, G>,
    store: &mut S,
    from: &AnsweredFrom,
    target: &str,
) -> Result<Target, Error> {
    match &from.view.folder {
        Some(w) => find_in_folder(w, &from.tables, target),
        None => {
            let mut none = || without_indexer(view, store, &from.commit, target);
            let found = find_with(&from.tables, target, &mut none)?;
            Ok(Target::at_commit(&from.tables, found))
        }
    }
}

/// The table of each language with an indexer and a file at `commit`, the indexer run
/// when nothing is stored. The first that cannot be had fails the command, naming
/// `revision`.
pub(crate) fn tables<R, N, D, W, I, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    commit: &CommitId,
    revision: &str,
    asked: &TablesAsked,
) -> Result<Tables, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    G: Grammars,
{
    let args = DepsArgs {
        run: true,
        budget_seconds: asked.indexer_budget,
        errors_file: false,
    };
    let mut tables = Vec::new();
    let mut languages = Vec::new();
    let mut without_indexer = false;
    for language in languages_at(view, commit)?.into_values() {
        if config_of(language).is_none() {
            without_indexer = true;
            continue;
        }
        let had = language_places(view, asking, commit, language, &args, asked.stored)?;
        match needed(language.name, revision, Without::NoWay, had)? {
            Ok(table) => {
                tables.push(table.places);
                languages.push(language.name);
            }
            Err(why) => {
                return Err(cannot_be_had(language.name, revision, &why, Without::NoWay));
            }
        }
    }
    Ok(Tables {
        tables,
        languages,
        without_indexer,
    })
}

/// HEAD's tables and the working folder whose id is `id`, read on HEAD (see
/// [`answered_from`]).
fn at_folder<R, N, D, W, I, S, F, G>(
    view: &RepoView<'_, R, N, G>,
    asking: &mut Asking<'_, D, W, I>,
    store: &mut S,
    folder: &F,
    id: &CommitId,
    asked: &TablesAsked,
) -> Result<AnsweredFrom, Error>
where
    R: Repository,
    N: Notes,
    D: DepsFile,
    W: Workplace,
    I: Indexers,
    S: StoreFile,
    F: WorkingFolder,
    G: Grammars,
{
    let base = view
        .repo
        .folder()
        .map(|f| f.base.clone())
        .ok_or(Error::FolderNotRead)?;
    let mut tables = tables(view, asking, &base, "HEAD", asked)?;
    let mut w = read_folder(view, store, &base, id)?;
    widen(view, &mut w, &tables)?;
    compare_inputs(view, folder, &mut w, &tables.languages)?;
    // The files of each language not read are those of the commit the folder becomes.
    let unread = language_files(view.repo, id, view.options)?.unread;
    for (places, language) in tables.tables.iter_mut().zip(&tables.languages) {
        leave_out_removed(places, &w);
        places.unread = unread
            .iter()
            .filter(|path| for_path(path).is_some_and(|l| l.name == *language))
            .cloned()
            .collect();
    }
    let view = View {
        at: shown(view.repo.folder(), id),
        folder: Some(w),
    };
    Ok(AnsweredFrom {
        tables,
        view,
        commit: id.clone(),
    })
}

/// The failure of a `target` that no table holds, when a language with no indexer has a
/// file: that of a definition of such a language that `show` would find, else `show`'s;
/// or why the definitions could not be read.
fn without_indexer<R: Repository, N, S: StoreFile, G: Grammars>(
    view: &RepoView<'_, R, N, G>,
    store: &mut S,
    commit: &CommitId,
    target: &str,
) -> Error {
    let defs = match defs_from_the_store(view, store, commit) {
        Ok(defs) => defs,
        Err(e) => return e,
    };
    let defs: Vec<(String, &str)> = defs
        .iter()
        .filter(|d| no_indexer(&d.language))
        .map(|d| (address(&d.path, &d.def.name), d.def.name.as_str()))
        .collect();
    no_indexer_failure(&defs, target)
}

/// Every definition at `commit`, from the store, opened (and made) here, once the tree is
/// indexed into it.
fn defs_from_the_store<R: Repository, N, S: StoreFile, G: Grammars>(
    view: &RepoView<'_, R, N, G>,
    store: &mut S,
    commit: &CommitId,
) -> Result<Vec<DefAt>, Error> {
    let store = store.open()?;
    index_tree(view.repo, store, view.grammars, commit, view.options)?;
    Ok(defs_at(view.repo, &*store, commit, view.options)?)
}
