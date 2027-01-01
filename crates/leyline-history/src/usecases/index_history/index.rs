//! Indexing history into the store: the parameters lineages are computed under, the walk
//! of the commits, and the one step that processes the working folder.

use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::lineage_store::LineageStore;
use sorcerer_leyline_store::ports::store::Store;

use super::commit;
use crate::domain::git::{CommitId, CommitInfo};
use crate::domain::lineage::counters::count_parses;
use crate::domain::lineage::summary::HistorySummary;
use crate::domain::options::Options;
use crate::domain::params;
use crate::error::Error;
use crate::ports::repository::Repository;
use crate::usecases::lookup;

/// The parameters lineages are computed under: BLAKE3 of the constants of
/// [`params`] (the size limit and the version of the rules among them), the ignore
/// set's fingerprint, and each language's name, normalisation version and the
/// fingerprint of its data files. The data files decide more than the hashes: which
/// files are a language's, which directories are left out, what is a definition and
/// what its module names are; a change to any of them changes the parameters, whether
/// or not it comes with a new normalisation version.
fn lineage_params(options: &Options) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(&params::fingerprint());
    h.update(&options.ignore.fingerprint());
    for lang in sorcerer_leyline_lang::domain::registry::all() {
        h.update(lang.name.as_bytes());
        h.update(&[0]);
        h.update(&lang.config.normalization_version.to_le_bytes());
        h.update(&lang.data_fingerprint());
    }
    h.finalize().into()
}

/// Makes sure every commit reachable from `tips` has its lineage record in the store.
///
/// A store that holds a commit processed while one of its parents was missing, when
/// that parent is now present (a shallow clone, since deepened), has all its lineages
/// cleared first: [`HistorySummary::rebuilt`] says so.
///
/// Commits are processed one at a time in walk order, each written in one transaction,
/// so a run that fails or is interrupted keeps the commits it finished and the next run
/// resumes after them. A file that takes longer than the budget to analyse fails the
/// run with `Error::OverBudget`, and the commit it is in is not written; so does a grammar
/// that cannot be had for a file to be parsed, with `Error::NoGrammar`. With the working
/// folder among `tips`, a store not told to keep its record unwritten is refused with
/// `Error::FolderNotKept` before anything is done.
pub fn index_history<R: Repository, S: Store + LineageStore, G: Grammars + ?Sized>(
    repo: &R,
    store: &mut S,
    grammars: &G,
    tips: &[CommitId],
    options: &Options,
) -> Result<HistorySummary, Error> {
    // The folder's record is never written: a store not told to keep it is refused
    // before anything is done.
    if let Some(folder) = repo.folder()
        && tips.contains(&folder.id)
        && !store.keeps_unwritten(&folder.id.0)
    {
        return Err(Error::FolderNotKept);
    }
    store.begin_lineages(&lineage_params(options))?;
    // A commit processed while a parent was missing counted as creating all it holds.
    // Once its parents are all present, what the store holds for it, and for every
    // commit after it, is stale: the store is a cache, so all of it goes, whichever
    // tips are asked for, and this run computes their history again.
    let mut rebuilt = false;
    for commit in store.commits_missing_parents()? {
        if repo.has_all_parents(&CommitId(commit))? {
            rebuilt = true;
            break;
        }
    }
    if rebuilt {
        store.clear_lineages()?;
    }
    let walk = repo.walk(tips)?;
    // The working folder, when it is a tip, is walked last and is not a commit of the
    // repository: it is processed and held, but not counted.
    let folder_in_walk = walk
        .iter()
        .filter(|c| repo.folder_of(&c.id).is_some())
        .count();
    let mut summary = HistorySummary {
        commits: (walk.len() - folder_in_walk) as u32,
        shallow: walk.iter().any(|c| c.missing_parents),
        rebuilt,
        ..HistorySummary::default()
    };
    let mut graph = lookup::Graph::default();
    for info in &walk {
        let is_folder = repo.folder_of(&info.id).is_some();
        if store.has_commit(&info.id.0)? {
            if !is_folder {
                summary.already_done += 1;
            }
            continue;
        }
        let done = commit::process(repo, &*store, grammars, &mut graph, info, options)?;
        count_parses(done.parses);
        if !done.cache.is_empty() {
            store.put_blob_defs(&done.cache)?;
        }
        store.put_commit(&done.record)?;
        if !is_folder {
            summary.processed += 1;
            summary.events += done.record.events.len() as u32;
        }
    }
    Ok(summary)
}

/// Runs, for the working folder attached to `repo`, the one step that processes it as a commit on
/// top of its base, and holds the record (a store not told to keep it unwritten is refused with
/// `Error::FolderNotKept`). It does so only when the base's record is stored under the parameters
/// of `options`; then it reads the store and writes nothing but definitions cached by content. It
/// never clears a lineage, changes the recorded parameters, walks history or puts a commit into the
/// file. Says whether the folder's record is now held.
pub fn index_folder_step<R: Repository, S: Store + LineageStore, G: Grammars + ?Sized>(
    repo: &R,
    store: &mut S,
    grammars: &G,
    options: &Options,
) -> Result<bool, Error> {
    let Some(folder) = repo.folder() else {
        return Ok(false);
    };
    if !store.keeps_unwritten(&folder.id.0) {
        return Err(Error::FolderNotKept);
    }
    if store.has_commit(&folder.id.0)? {
        return Ok(true);
    }
    if store.recorded_params()? != Some(lineage_params(options))
        || !store.has_commit(&folder.base.0)?
    {
        return Ok(false);
    }
    let info = CommitInfo::of_folder(folder);
    let mut graph = lookup::Graph::default();
    let done = commit::process(repo, &*store, grammars, &mut graph, &info, options)?;
    count_parses(done.parses);
    if !done.cache.is_empty() {
        store.put_blob_defs(&done.cache)?;
    }
    store.put_commit(&done.record)?;
    Ok(true)
}
