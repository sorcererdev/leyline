//! Walking history into lineages: every commit reachable from some tips, parents
//! first, matched against its first parent and written to the store as one record
//! (design 5.5, 6.2).
//!
//! A commit's record holds a state (the lineage of each definition) for each language
//! file whose blob differs from the first parent's, and the events the commit caused.
//! [`file_lineages`] finds a file's state at any commit from those records.

mod commit;
mod copies;
mod lookup;
mod merge;

use std::cell::Cell;

use sorcerer_leyline_store::{LineageId, LineageStore, Store};

use crate::{CommitId, CommitInfo, DefAt, Error, Options, Repo, params};

pub(crate) use lookup::check_state;
pub use lookup::{events_at, file_lineages, lineages_at, names_at};

#[derive(Default, PartialEq, Eq, Debug)]
pub struct HistorySummary {
    /// Commits reachable from the tips.
    pub commits: u32,
    /// Of those, the commits written by this run.
    pub processed: u32,
    /// Of those, the commits the store already had.
    pub already_done: u32,
    /// Events written by this run.
    pub events: u32,
    /// Some commit has a parent absent from the object store (a shallow clone).
    pub shallow: bool,
    /// The store held lineages computed while a parent now present was missing (a
    /// shallow clone, since deepened): this run cleared them all and computed the
    /// history of the tips again.
    pub rebuilt: bool,
}

/// A definition at a commit and its lineage.
pub struct Tracked {
    pub def: DefAt,
    pub lineage: LineageId,
}

thread_local! {
    static PARSES: Cell<u64> = const { Cell::new(0) };
    static LISTINGS: Cell<u64> = const { Cell::new(0) };
    static COPY_WORK: Cell<u64> = const { Cell::new(0) };
}

/// How many blobs `index_history` has parsed for calls made on this thread, for tests
/// that check a commit is skipped without parsing.
#[doc(hidden)]
pub fn history_parses_on_this_thread() -> u64 {
    PARSES.with(Cell::get)
}

fn count_parses(n: u64) {
    PARSES.with(|c| c.set(c.get() + n));
}

/// How many times `index_history` has listed a first parent's tree to find a copy's
/// source, for calls made on this thread: for tests that check a commit with nothing
/// to look up lists nothing.
#[doc(hidden)]
pub fn tree_listings_on_this_thread() -> u64 {
    LISTINGS.with(Cell::get)
}

fn count_listing() {
    LISTINGS.with(|c| c.set(c.get() + 1));
}

/// How much work `index_history` has done to find copies' sources among the files
/// commits left unchanged, for calls made on this thread: the rows read from the
/// store, the definitions whose sizes were summed, and the index entries written and
/// looked at. For tests that check it grows linearly.
#[doc(hidden)]
pub fn copy_work_on_this_thread() -> u64 {
    COPY_WORK.with(Cell::get)
}

fn count_copy_work(n: u64) {
    COPY_WORK.with(|c| c.set(c.get() + n));
}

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
    for lang in sorcerer_leyline_lang::all() {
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
/// run with `Error::OverBudget`, and the commit it is in is not written. With the working
/// folder among `tips`, a store not told to keep its record unwritten is refused with
/// `Error::FolderNotKept` before anything is done.
pub fn index_history<S: Store + LineageStore>(
    repo: &Repo,
    store: &mut S,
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
        let done = commit::process(repo, &*store, &mut graph, info, options)?;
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

/// Runs, for the working folder attached to `repo`, the one step that processes it as
/// a commit on top of its base, and holds the record (a store not told to keep it
/// unwritten is refused with `Error::FolderNotKept`). It does so only when the base's record is stored under the parameters
/// of `options`; then it reads the store and writes nothing but definitions cached by
/// content. It never clears a lineage, changes the recorded parameters, walks history
/// or puts a commit into the file. Says whether the folder's record is now held.
pub fn index_folder_step<S: Store + LineageStore>(
    repo: &Repo,
    store: &mut S,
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
    let done = commit::process(repo, &*store, &mut graph, &info, options)?;
    count_parses(done.parses);
    if !done.cache.is_empty() {
        store.put_blob_defs(&done.cache)?;
    }
    store.put_commit(&done.record)?;
    Ok(true)
}
