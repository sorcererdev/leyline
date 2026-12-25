//! The dependency half of one commit (design 8.2, 8.6): what the index says about the
//! commit's tree, from the dependency file or from a run of the indexer on the tree
//! exported, and what is derived from it against the definitions the engine reads.
//!
//! Only what the index says is stored, with the files the indexer was not shown, keyed
//! by the tree, the language, the indexer, its version, the mode, the language's
//! `deps.toml`, [`POSITIONS_VERSION`] and the files left out by request: it depends on
//! nothing else. So is a run that failed, so that it is not run again (indexer-failures
//! design, 6.6). The graph and the `meaning` hashes depend also on the ignore set and
//! the size limit, which decide the files read, so they are derived on every call and
//! never stored. The table of names ([`places_at`]) is kept beside what the index says,
//! under the same key and a hash of what else it was derived from.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::{Path, PathBuf, is_separator};
use std::time::Duration;

use rayon::prelude::*;
use sorcerer_leyline_history::{
    BlobId, CommitId, Error, ExportLimits, IgnoreSet, Options, Repo, language_files,
};
use sorcerer_leyline_lang::{
    Budget, Hash, Language, OverBudget, ParsedFile, Renames, for_path, parse_file,
};
use sorcerer_leyline_store::{DepsKey, DepsStore, Oid, StoreError};

use crate::domain::entry::{Entry, Remembered};
use crate::runner::{MAX_REASON, POLL, runs_stopped, stopped};
use crate::{
    DepsConfig, Found, Graph, PLACES_VERSION, POSITIONS_VERSION, Places, Positions, RunFailure,
    TreeFile, Unavailable, WriteFile, config_of, graph, meanings, places, read_scip, run,
};

/// How the indexer is run: isolated, as the runner does it. Part of the key; a place for
/// an environment's fingerprint later.
const MODE: &str = "isolated";

/// The most one export writes: past either, the half is unavailable (design 8.2).
const EXPORT_LIMITS: ExportLimits = ExportLimits {
    files: 500_000,
    bytes: 2 * 1024 * 1024 * 1024,
};

/// The most files the engine leaves out of one tree because the indexer named them as
/// files it could not analyse (indexer-failures design, 6.1).
pub const MAX_NOT_COVERED: usize = 5;

/// A file of the tree the indexer was not shown, by its path from the tree's root, with
/// one line of why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotCovered {
    pub path: String,
    pub why: String,
}

/// Which indexer said what the dependency half is built on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexerId {
    pub name: String,
    /// The version the program gives.
    pub version: String,
    /// How it was run: `isolated`.
    pub mode: String,
}

/// The dependency half of one commit, for one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeDeps {
    pub language: &'static str,
    pub indexer: IndexerId,
    /// The language's files the engine read, by path: index for index with the files
    /// the graph was built from, so [`GraphDef::file`](crate::GraphDef::file) indexes it.
    pub files: Vec<(String, BlobId)>,
    pub graph: Graph,
    /// Index for index with `graph.defs`.
    pub meanings: Vec<Hash>,
    /// The same under [`Ask::renames`], when given and its renamed names are not empty.
    pub meanings_renamed: Option<Vec<Hash>>,
    /// The files the indexer was not shown that are among `files`, in the order they
    /// were recorded.
    pub not_covered: Vec<NotCovered>,
}

impl TreeDeps {
    /// The half of a tree with no file of `language`: nothing to index, so nothing is
    /// asked. `indexer` is the one the other end of a diff was indexed with.
    pub fn empty(language: &'static str, indexer: IndexerId) -> TreeDeps {
        TreeDeps {
            language,
            indexer,
            files: Vec::new(),
            graph: Graph::default(),
            meanings: Vec::new(),
            meanings_renamed: None,
            not_covered: Vec::new(),
        }
    }
}

/// What a caller asks of [`deps_at`].
pub struct Ask<'a> {
    /// Whether the indexer may run when nothing is stored for the tree.
    pub run: bool,
    /// How long one run may take.
    pub budget: Duration,
    /// Renames under which `meaning` is computed a second time.
    pub renames: Option<&'a Renames>,
    /// Finds the language's indexer: [`find`](crate::find) on the command line.
    pub find: &'a dyn Fn(&DepsConfig) -> Result<Found, Unavailable>,
    /// Called once just before the indexer first starts: after the tree's lock is held
    /// and nothing was found stored or remembered, before the tree is exported. Never
    /// when what the index says is stored, nor without [`Ask::run`].
    pub on_run: &'a dyn Fn(),
    /// Called with a file's path just before each further run, which leaves that file
    /// out because the run before named it.
    pub on_again: &'a dyn Fn(&str),
    /// Paths a caller asks to have left out, each with the why to record. A path that is
    /// not a file the export would hold leaves nothing out.
    pub leave_out: &'a [(String, String)],
}

/// The key's `config`: the fingerprint of the language's `deps.toml` and the version of
/// what `positions` computes, hashed together.
pub fn key_config(deps_toml: &str, positions_version: u32) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    // The tag is mixed into hashes and keeps the engine's first name, so that no hash moves.
    hasher.update(b"montjoie\0deps-key\0");
    hasher.update(&DepsConfig::fingerprint(deps_toml));
    hasher.update(positions_version.to_string().as_bytes());
    hasher.finalize().into()
}

/// The key's `config` with the files left out by request: those the ignore set matches,
/// `ignored`, and those a caller asks to have left out, `asked` (indexer-failures design,
/// 6.4). `config` itself when both are empty, so that a tree asked with nothing left out
/// has today's key; else `config` and the two lists hashed together, each sorted and
/// without duplicates, under its own count, each path after its length. The two are
/// apart because a file ignored is not recorded as not covered and one asked for is: a
/// half made with a file ignored must not answer for the same file asked for.
pub fn key_config_without(config: [u8; 32], ignored: &[String], asked: &[String]) -> [u8; 32] {
    if ignored.is_empty() && asked.is_empty() {
        return config;
    }
    let mut hasher = blake3::Hasher::new();
    // The tag is mixed into hashes and keeps the engine's first name, so that no hash moves.
    hasher.update(b"montjoie\0deps-key-left-out\0");
    hasher.update(&config);
    for list in [ignored, asked] {
        let paths: BTreeSet<&str> = list.iter().map(String::as_str).collect();
        hasher.update(&(paths.len() as u64).to_le_bytes());
        for path in paths {
            hasher.update(&(path.len() as u64).to_le_bytes());
            hasher.update(path.as_bytes());
        }
    }
    hasher.finalize().into()
}

/// The files of one call left out by request (indexer-failures design, 6.4).
struct ByRequest {
    /// Every one, by its path from the tree's root.
    paths: BTreeSet<String>,
    /// Those the ignore set matches, whether or not [`Ask::leave_out`] names them.
    ignored: Vec<String>,
    /// Those [`Ask::leave_out`] names that the ignore set does not match, with their
    /// why, in path order: the files the engine reads that the indexer is not shown.
    recorded: Vec<NotCovered>,
}

/// The files of the tree that the language's `export` globs match and that the ignore
/// set of `options` matches or `leave_out` names. The tree is not listed when neither
/// could leave anything out.
fn by_request(
    repo: &Repo,
    commit: &CommitId,
    config: &DepsConfig,
    options: &Options,
    leave_out: &[(String, String)],
) -> Result<ByRequest, Error> {
    let mut by_request = ByRequest {
        paths: BTreeSet::new(),
        ignored: Vec::new(),
        recorded: Vec::new(),
    };
    if leave_out.is_empty() && options.ignore.fingerprint() == IgnoreSet::empty().fingerprint() {
        return Ok(by_request);
    }
    let globs = config.export_set();
    for file in repo.files_at(commit, &IgnoreSet::empty())?.files {
        if !globs.is_match(&file.path) {
            continue;
        }
        let named = leave_out.iter().find(|(path, _)| *path == file.path);
        if options.ignore.is_ignored(&file.path) {
            by_request.ignored.push(file.path.clone());
            by_request.paths.insert(file.path);
        } else if let Some((_, why)) = named {
            by_request.recorded.push(NotCovered {
                path: file.path.clone(),
                why: why.clone(),
            });
            by_request.paths.insert(file.path);
        }
    }
    Ok(by_request)
}

/// The dependency half of `commit` for `language`.
///
/// A language without `deps.toml` has none. Otherwise the indexer is looked for first,
/// since its version is part of the key. What the index says is taken from `deps` when
/// stored. Else, without `ask.run`, the half is [`Unavailable::NotStored`]. Else a failed
/// run remembered for the key is the half unavailable for it
/// ([`Unavailable::Remembered`]), without running, unless that run was over a budget
/// smaller than `ask.budget`.
///
/// The files **left out by request** are those of the tree that the data file's `export`
/// globs match and that `options.ignore` matches or [`Ask::leave_out`] names; one both
/// matched and named counts as ignored. When there are any, their paths are in the key,
/// the ignored ones and those asked for as two lists ([`key_config_without`]), so a half
/// made with them left out answers only for a call that leaves out the same.
///
/// When the indexer runs, the files of the tree that the data file's `export` globs
/// match, but those left out by request, are exported to `dir/export-<tree>`, at most
/// 500,000 files and 2 GiB, the files the data file's `write` lists are written there
/// beside them (not counted against the limits), the indexer runs there with the scratch
/// directory `dir/scratch-<tree>`, and both are removed whatever happened. When a run
/// fails naming, by the data file's failure pattern, a file it exported, that file is
/// left out of a new export and the indexer runs again, [`Ask::on_again`] called first,
/// up to [`MAX_NOT_COVERED`] files; a sixth, or a name that is not such a file, is
/// [`Unavailable::CannotAnalyse`]. The end of each failing run's error output is written
/// to `dir/errors-<tree>.txt`, replacing the last; a failing run that wrote none removes
/// it. A success stores what the index says with the files not covered: those
/// [`Ask::leave_out`] names that are left out, with their why, then those the indexer
/// named; [`MAX_NOT_COVERED`] counts only the latter.
/// A failure of the indexer (failed, over its budget, or a file it named that cannot be
/// left out) is remembered unless a signal ended it; the engine's own failures (an
/// export, the directory, a program that could not be started or waited on) are not.
/// A name outside the export that is absolute is given by its last part only. `dir` is
/// the directory of the dependency file.
///
/// One process at a time indexes a tree: from removing the directories to storing what
/// the index says or the failure, it holds an exclusive lock on the file
/// `dir/lock-<tree>`, which the system releases when the process ends, and which is left
/// in place. Once it has the lock it looks in `deps` again, so a tree another process
/// stored or failed on meanwhile is not indexed twice.
///
/// The files of the language that [`language_files`] gives under `options` are then
/// parsed, within the file budget, and the graph and the `meaning` hashes derived; a
/// file over the budget makes the half unavailable. So does an error of `deps`, an
/// entry that does not decode included ([`Unavailable::Store`]): the dependency file is
/// a cache, and a damaged one must not stop a syntactic answer: a failure that cannot be
/// remembered is [`Unavailable::Store`] too. Only what would also fail a syntactic
/// command is an `Err`: git cannot be read.
pub fn deps_at<D: DepsStore>(
    repo: &Repo,
    deps: &mut D,
    dir: &Path,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
) -> Result<Result<TreeDeps, Unavailable>, Error> {
    let keyed = match keyed(repo, commit, language, options, ask)? {
        Ok(keyed) => keyed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let entry = match half(repo, deps, dir, commit, &keyed, ask)? {
        Ok(entry) => entry,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let indexer = IndexerId {
        name: keyed.key.indexer,
        version: keyed.key.version,
        mode: keyed.key.mode,
    };
    derive(
        repo,
        commit,
        language,
        keyed.config,
        options,
        &BTreeMap::new(),
        Meanings::Hashed(ask.renames),
        &entry,
        indexer,
    )
}

/// What the index says of one commit's tree, for one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreePositions {
    pub indexer: IndexerId,
    pub positions: Positions,
    /// Every file the indexer was not shown, as recorded.
    pub not_covered: Vec<NotCovered>,
}

/// What the index says of `commit`'s tree: stored, or from a run of the indexer when
/// `ask` allows it. The key, the run, the lock and what is stored are those of
/// [`deps_at`], which derives the graph from the same row; no file is read or parsed
/// here. What makes [`deps_at`] unavailable for the index makes this so.
pub fn positions_at<D: DepsStore>(
    repo: &Repo,
    deps: &mut D,
    dir: &Path,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
) -> Result<Result<TreePositions, Unavailable>, Error> {
    let keyed = match keyed(repo, commit, language, options, ask)? {
        Ok(keyed) => keyed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let entry = match half(repo, deps, dir, commit, &keyed, ask)? {
        Ok(entry) => entry,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    Ok(Ok(TreePositions {
        indexer: IndexerId {
            name: keyed.key.indexer,
            version: keyed.key.version,
            mode: keyed.key.mode,
        },
        positions: entry.positions,
        not_covered: entry.not_covered,
    }))
}

/// What the indexer says of a commit's tree with edits laid over, and the graph the
/// engine derives from it as it derives a commit's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    pub positions: Positions,
    pub graph: Graph,
}

/// What the indexer says of `commit`'s tree with `edits` laid over, and the graph the
/// engine derives from it: each path of `edits` holds these bytes instead of the
/// commit's. `left_out` is left out from the start, with what the ignore set and
/// `ask.leave_out` leave out. The indexer runs once, in directories of its own,
/// `dir/export-edited-<tree>` and `dir/scratch-edited-<tree>`, both removed afterwards,
/// while the tree's lock is held: a run that fails, or that names a file it could not
/// analyse, is the [`Unavailable`] of that failure. Nothing is stored and no failure is
/// remembered; `ask.run`, `ask.on_run` and `ask.on_again` are not used. The byte ranges
/// are those of the edited bytes. A path of `edits` that the export does not hold is an
/// error.
///
/// The graph is derived as [`deps_at`] derives a commit's, by the same code, from the
/// same files of the language under `options`: those the commit's tree gives, each read
/// with the bytes of `edits` when it has them, else with the commit's. The edits change
/// the bytes of the files read, not which are. The files left out, by request and
/// `left_out`, are not covered, as a commit's are. No `meaning` hash is derived, and
/// the graph is neither stored nor remembered: [`deps_at`] of the commit is unchanged.
/// Without the walks of `meaning` and their part of the file budget, an edited tree
/// can be had where [`deps_at`] of the commit it would be is over the budget; the graph
/// itself is the same.
#[allow(clippy::too_many_arguments)]
pub fn edited_tree(
    repo: &Repo,
    dir: &Path,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
    edits: &BTreeMap<String, Vec<u8>>,
    left_out: &[NotCovered],
) -> Result<Result<Edited, Unavailable>, Error> {
    let keyed = match keyed(repo, commit, language, options, ask)? {
        Ok(keyed) => keyed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let Keyed {
        config,
        found,
        by_request,
        key,
    } = &keyed;
    let lock = match lock_tree(dir, &key.tree) {
        Ok(file) => file,
        Err(why) => return Ok(Err(why)),
    };
    let (dirs, spellings) = match RunDirs::at(dir, &key.tree, EDITED) {
        Ok(made) => made,
        Err(why) => return Ok(Err(why)),
    };
    let Ran {
        result,
        exported,
        unexported,
        removed,
    } = run_once(
        repo,
        commit,
        config,
        found,
        &dirs,
        &by_request.paths,
        left_out,
        edits,
        ask.budget,
    );
    // The directories are removed: deriving the graph needs no lock.
    drop(lock);
    if let Some(path) = unexported {
        return Err(Error::Export(format!(
            "{path} is not a file of the export, so it cannot be edited"
        )));
    }
    if let Err(why) = removed {
        return Ok(Err(why));
    }
    let bytes = match result {
        Ok(bytes) => bytes,
        Err(failure) => return Ok(Err(why_run_failed(failure, &exported, &spellings, config))),
    };
    let index = match read_scip(&bytes) {
        Ok(index) => index,
        Err(e) => {
            return Ok(Err(Unavailable::Failed {
                indexer: config.indexer.clone(),
                reason: one_line(&e.to_string()),
            }));
        }
    };
    let entry = Entry {
        not_covered: each_once(by_request.recorded.iter().chain(left_out)),
        positions: positions_read(repo, commit, config, &index, edits)?,
    };
    let indexer = IndexerId {
        name: key.indexer.clone(),
        version: key.version.clone(),
        mode: key.mode.clone(),
    };
    let derived = derive(
        repo,
        commit,
        language,
        config,
        options,
        edits,
        Meanings::None,
        &entry,
        indexer,
    )?;
    Ok(derived.map(|deps| Edited {
        positions: entry.positions,
        graph: deps.graph,
    }))
}

/// Why the run gave no index: its own failure, or the file it could not analyse.
fn why_run_failed(
    failure: RunFailure,
    exported: &BTreeSet<String>,
    spellings: &[String],
    config: &DepsConfig,
) -> Unavailable {
    let RunFailure {
        why,
        named,
        signalled,
        engine,
        ..
    } = failure;
    let Some(named) = named.filter(|_| !signalled && !engine) else {
        return why;
    };
    let path = within(&named.path, spellings);
    let (files, outside) = if exported.contains(&*path) {
        (vec![path.into_owned()], false)
    } else {
        (vec![outside_name(&path)], true)
    };
    Unavailable::CannotAnalyse {
        indexer: config.indexer.clone(),
        files,
        outside,
    }
}

/// `files`, each path once, with the first why given for it, in their order.
fn each_once<'a>(files: impl Iterator<Item = &'a NotCovered>) -> Vec<NotCovered> {
    let mut seen = BTreeSet::new();
    files
        .filter(|f| seen.insert(f.path.as_str()))
        .cloned()
        .collect()
}

/// How a table of names was had.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// Read from the dependency file: no blob read, no file parsed.
    Read,
    /// Derived on this call, and stored when the dependency file could take it.
    Derived,
}

/// The table of names of one commit, for one language, and how it was had.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreePlaces {
    pub places: Places,
    pub kept: Kept,
}

/// The table of names of `commit` for `language`: every name of the files
/// [`deps_at`] reads, with its place and what it is.
///
/// The key is made as [`deps_at`] makes it, and beside it a hash of what else the table
/// is derived from: [`PLACES_VERSION`], each file read with its blob, the paths of the
/// language's files not read, the file budget, the language's data and its
/// normalization version. Unless `fresh`, a table stored under both that decodes is
/// returned as [`Kept::Read`], from the listing of the tree alone: no blob is read and
/// no file parsed. Otherwise what the index says is had as [`deps_at`] has it, the
/// indexer run or not by `ask`, and the table built from the files parsed, stored in
/// place of any other of the key, and returned as [`Kept::Derived`]. A table stored that
/// does not decode is derived again. The dependency file is a cache: an error reading
/// or writing the table is not a failure, and the table is derived and returned. What
/// makes [`deps_at`] unavailable makes the table so, and only what it gives as an `Err`
/// is one here.
#[allow(clippy::too_many_arguments)]
pub fn places_at<D: DepsStore>(
    repo: &Repo,
    deps: &mut D,
    dir: &Path,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
    fresh: bool,
) -> Result<Result<TreePlaces, Unavailable>, Error> {
    let keyed = match keyed(repo, commit, language, options, ask)? {
        Ok(keyed) => keyed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let Files {
        read: files,
        unread,
    } = read_files(repo, commit, language, options)?;
    let derived = places_derived(&files, &unread, options, language);
    if !fresh
        && let Ok(Some(bytes)) = deps.places(&keyed.key, &derived)
        && let Ok(places) = Places::decode(&bytes)
    {
        return Ok(Ok(TreePlaces {
            places,
            kept: Kept::Read,
        }));
    }
    let entry = match half(repo, deps, dir, commit, &keyed, ask)? {
        Ok(entry) => entry,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let sources = sources(repo, &files, &BTreeMap::new())?;
    let parsed = match parsed(language, options, &files, &sources) {
        Ok(parsed) => parsed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let tree: Vec<TreeFile> = files
        .iter()
        .zip(&parsed)
        .map(|((path, _), parsed)| TreeFile { path, parsed })
        .collect();
    let rules = keyed.config.rules();
    let not_covered = not_covered_among(&entry, &files);
    let table = graph(&tree, &entry.positions, rules)
        .and_then(|graph| places(&tree, &graph, rules, &not_covered, &unread));
    let Ok(table) = table else {
        return Ok(Err(Unavailable::OverFileBudget {
            path: None,
            seconds: options.file_budget_seconds,
        }));
    };
    // Kept for the next call, never needed by this one: a table that cannot be stored
    // costs only a derivation then.
    let _ = deps.put_places(&keyed.key, &derived, &table.encode());
    Ok(Ok(TreePlaces {
        places: table,
        kept: Kept::Derived,
    }))
}

/// Takes the exclusive lock on the file `dir/lock-<tree>`, made if it is not there; the
/// system releases it when the file is closed or the process ends. While another holds
/// it, it is asked for again every [`POLL`]; after [`crate::stop_runs`] the wait ends,
/// and the lock is not taken.
fn lock_tree(dir: &Path, tree: &Oid) -> Result<std::fs::File, Unavailable> {
    let lock_name = format!("{LOCK}{}", tree.to_hex());
    let lock_path = dir.join(&lock_name);
    let unusable = |e: io::Error| directory_unusable(format!("cannot lock {lock_name}: {e}"));
    let file = std::fs::create_dir_all(dir)
        .and_then(|()| {
            OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(&lock_path)
        })
        .map_err(unusable)?;
    loop {
        if runs_stopped() {
            return Err(Unavailable::Local {
                reason: "the indexer's runs were stopped".to_string(),
            });
        }
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock) => std::thread::sleep(POLL),
            Err(std::fs::TryLockError::Error(e)) => return Err(unusable(e)),
        }
    }
}

/// What one call has of its key: the language's data file, its indexer, the files left
/// out by request, and the key they make.
struct Keyed {
    config: &'static DepsConfig,
    found: Found,
    by_request: ByRequest,
    key: DepsKey,
}

/// The key of a call, as [`deps_at`] says: a language without `deps.toml`, or whose
/// indexer is not found, has none.
fn keyed(
    repo: &Repo,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
) -> Result<Result<Keyed, Unavailable>, Error> {
    let (Some(config), Some(toml)) = (config_of(language), language.deps_toml()) else {
        return Ok(Err(Unavailable::NoIndexer));
    };
    let found = match (ask.find)(config) {
        Ok(found) => found,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let by_request = by_request(repo, commit, config, options, ask.leave_out)?;
    let asked: Vec<String> = by_request.recorded.iter().map(|f| f.path.clone()).collect();
    let key = DepsKey {
        tree: repo.tree_id(commit)?,
        language: language.name.to_string(),
        indexer: config.indexer.clone(),
        version: found.version.clone(),
        mode: MODE.to_string(),
        config: key_config_without(
            key_config(toml, POSITIONS_VERSION),
            &by_request.ignored,
            &asked,
        ),
    };
    Ok(Ok(Keyed {
        config,
        found,
        by_request,
        key,
    }))
}

/// What the index says about the tree of `keyed`, as [`deps_at`] has it: stored, or from
/// a run of the indexer when `ask` allows it.
fn half<D: DepsStore>(
    repo: &Repo,
    deps: &mut D,
    dir: &Path,
    commit: &CommitId,
    keyed: &Keyed,
    ask: &Ask,
) -> Result<Result<Entry, Unavailable>, Error> {
    let Keyed {
        config,
        found,
        by_request,
        key,
    } = keyed;
    let store_failed = |e: StoreError| Unavailable::Store {
        reason: e.to_string(),
    };
    let entry = match stored(deps, key) {
        Err(e) => return Ok(Err(store_failed(e))),
        Ok(Some(entry)) => entry,
        Ok(None) if !ask.run => return Ok(Err(Unavailable::NotStored)),
        Ok(None) => {
            match remembered(deps, key, ask.budget) {
                Err(e) => return Ok(Err(store_failed(e))),
                Ok(Some(why)) => return Ok(Err(why)),
                Ok(None) => {}
            }
            let _lock = match lock_tree(dir, &key.tree) {
                Ok(file) => file,
                Err(why) => return Ok(Err(why)),
            };
            match stored(deps, key) {
                Err(e) => return Ok(Err(store_failed(e))),
                Ok(Some(entry)) => entry,
                Ok(None) => {
                    match remembered(deps, key, ask.budget) {
                        Err(e) => return Ok(Err(store_failed(e))),
                        Ok(Some(why)) => return Ok(Err(why)),
                        Ok(None) => {}
                    }
                    (ask.on_run)();
                    match indexed(repo, commit, config, found, dir, &key.tree, by_request, ask)? {
                        Ok(entry) => match deps.put_positions(key, &entry.encode()) {
                            Ok(()) => entry,
                            Err(e) => return Ok(Err(store_failed(e))),
                        },
                        Err(Failure { why, remember }) => {
                            if let Some(failure) =
                                Remembered::of(&why, ask.budget).filter(|_| remember)
                                && let Err(e) = deps.put_failure(key, &failure.encode())
                            {
                                return Ok(Err(store_failed(e)));
                            }
                            return Ok(Err(why));
                        }
                    }
                }
            }
            // The lock is released here, when the file is closed.
        }
    };
    Ok(Ok(entry))
}

/// What `deps` has under `key`, decoded. An entry that does not decode is an error that
/// names the dependency file by its name, so that the right file is deleted.
fn stored<D: DepsStore>(deps: &D, key: &DepsKey) -> Result<Option<Entry>, StoreError> {
    let Some(bytes) = deps.positions(key)? else {
        return Ok(None);
    };
    Entry::decode(&bytes)
        .map(Some)
        .map_err(|e| StoreError::CorruptDeps {
            file: deps.file_name(),
            why: format!("the entry for the tree {}: {e}", key.tree.to_hex()),
        })
}

/// The half unavailable for the failure `deps` remembers under `key`, when there is one
/// and it stands for a call under `budget`. One that does not decode is an error, like
/// an entry.
fn remembered<D: DepsStore>(
    deps: &D,
    key: &DepsKey,
    budget: Duration,
) -> Result<Option<Unavailable>, StoreError> {
    let Some(bytes) = deps.failure(key)? else {
        return Ok(None);
    };
    let failure = Remembered::decode(&bytes).map_err(|e| StoreError::CorruptDeps {
        file: deps.file_name(),
        why: format!(
            "the failure remembered for the tree {}: {e}",
            key.tree.to_hex()
        ),
    })?;
    Ok(failure
        .applies(budget)
        .then(|| failure.unavailable(&key.indexer)))
}

/// A run of the indexer that gave no half, and whether it may be remembered: not when a
/// signal ended it, nor when the engine failed around it.
struct Failure {
    why: Unavailable,
    remember: bool,
}

impl Failure {
    /// `why`, a failure of the indexer's own, to be remembered.
    fn remembered(why: Unavailable) -> Failure {
        Failure {
            why,
            remember: true,
        }
    }
}

/// `why`, not remembered: a failure is one to remember only where [`indexed`] says so.
impl From<Unavailable> for Failure {
    fn from(why: Unavailable) -> Failure {
        Failure {
            why,
            remember: false,
        }
    }
}

/// The first word of the name of a run's export directory.
const EXPORT: &str = "export-";
/// The first word of the name of a run's scratch directory.
const SCRATCH: &str = "scratch-";
/// The first word of the name of a tree's lock file.
const LOCK: &str = "lock-";
/// The kind word, after the first, of the directories of a run on an edited tree.
const EDITED: &str = "edited-";
/// The first word of the name of the file that keeps a tree's last run's error output.
const ERRORS: &str = "errors-";
/// The end of the name of that file, after the tree's id.
const ERRORS_END: &str = ".txt";

/// The name of the file, in the dependency directory, that keeps the error output of the
/// last run on `tree` that failed or left a file out: `errors-<tree>.txt`.
pub fn errors_file_name(tree: &Oid) -> String {
    format!("{ERRORS}{}{ERRORS_END}", tree.to_hex())
}

/// Whether `name` is one this crate gives, in its directory, to what it makes for one
/// tree: the export or scratch directory of a run (`export-` or `scratch-`, then
/// `edited-` or nothing, then the tree's id in hex), the tree's lock (`lock-` and the
/// id), or the file of its errors ([`errors_file_name`]).
pub fn made_for_a_tree(name: &str) -> bool {
    let tree_id = |hex: &str| {
        matches!(hex.len(), 40 | 64) && hex.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    };
    if let Some(hex) = name.strip_prefix(LOCK) {
        return tree_id(hex);
    }
    if let Some(hex) = name
        .strip_prefix(ERRORS)
        .and_then(|rest| rest.strip_suffix(ERRORS_END))
    {
        return tree_id(hex);
    }
    [EXPORT, SCRATCH]
        .iter()
        .filter_map(|word| name.strip_prefix(word))
        .any(|rest| tree_id(rest.strip_prefix(EDITED).unwrap_or(rest)))
}

/// The export and the scratch directory of one tree, side by side, and their names.
struct RunDirs {
    export: PathBuf,
    export_name: String,
    scratch: PathBuf,
    scratch_name: String,
}

impl RunDirs {
    /// The directories of a run on `tree` under `dir`: `export-<tree>` and
    /// `scratch-<tree>` with `kind` after the first word, with `dir`'s links resolved, as
    /// the indexer sees its working directory, so that the export can be taken off the
    /// front of a path it names; and the spellings of the export a path may be named
    /// under.
    fn at(dir: &Path, tree: &Oid, kind: &str) -> Result<(RunDirs, Vec<String>), Unavailable> {
        let real = sorcerer_leyline_platform::paths::canonical(dir)
            .map_err(|e| directory_unusable(format!("cannot resolve it: {e}")))?;
        let hex = tree.to_hex();
        let (export_name, scratch_name) = (
            format!("{EXPORT}{kind}{hex}"),
            format!("{SCRATCH}{kind}{hex}"),
        );
        let dirs = RunDirs {
            export: real.join(&export_name),
            scratch: real.join(&scratch_name),
            export_name,
            scratch_name,
        };
        let spellings = [dirs.export.clone(), dir.join(&dirs.export_name)]
            .iter()
            .filter_map(|p| std::path::absolute(p).ok()?.to_str().map(str::to_string))
            .collect();
        Ok((dirs, spellings))
    }

    /// Removes both, whatever is in them; the first that cannot be removed is said.
    fn remove(&self) -> Result<(), Unavailable> {
        let mut removed = Ok(());
        for (d, name) in [
            (&self.export, &self.export_name),
            (&self.scratch, &self.scratch_name),
        ] {
            if let Err(e) = remove(d) {
                removed = removed.and(Err(directory_unusable(format!(
                    "cannot remove {name}: {e}"
                ))));
            }
        }
        removed
    }
}

/// What the indexer says about the commit's tree, by position, with the files it was not
/// shown: runs as [`deps_at`] says, until one gives an index or fails in a way that
/// leaving a file out cannot help, and the index read against the bytes of the tree's
/// files. The files `by_request` are never exported; those it records come first among
/// the files not covered.
#[allow(clippy::too_many_arguments)]
fn indexed(
    repo: &Repo,
    commit: &CommitId,
    config: &DepsConfig,
    found: &Found,
    dir: &Path,
    tree: &Oid,
    by_request: &ByRequest,
    ask: &Ask,
) -> Result<Result<Entry, Failure>, Error> {
    let failed = |reason: String| Unavailable::Failed {
        indexer: config.indexer.clone(),
        reason: one_line(&reason),
    };
    let (dirs, spellings) = match RunDirs::at(dir, tree, "") {
        Ok(made) => made,
        Err(why) => return Ok(Err(why.into())),
    };
    let errors = dir.join(errors_file_name(tree));
    let mut not_covered: Vec<NotCovered> = Vec::new();
    let bytes = loop {
        let Ran {
            result,
            exported,
            removed,
            ..
        } = run_once(
            repo,
            commit,
            config,
            found,
            &dirs,
            &by_request.paths,
            &not_covered,
            &BTreeMap::new(),
            ask.budget,
        );
        let failure = match result {
            Ok(bytes) => match removed {
                Ok(()) => break bytes,
                Err(why) => return Ok(Err(why.into())),
            },
            Err(failure) => failure,
        };
        // Kept for the user to read, never read back: a file that cannot be written or
        // removed costs only that. A run that wrote nothing removes the last run's, so
        // that no other run's error output is named as this one's.
        let _ = if failure.tail.is_empty() {
            remove(&errors)
        } else {
            std::fs::write(&errors, &failure.tail)
        };
        let RunFailure {
            why,
            named,
            signalled,
            engine,
            ..
        } = failure;
        let remember = !signalled && !engine;
        let Some(named) = named.filter(|_| remember) else {
            return Ok(Err(Failure { why, remember }));
        };
        let path = within(&named.path, &spellings);
        let path = &*path;
        // The files the data file writes are never among those exported: `check_write`
        // refuses a path the export globs could produce.
        let why = if !exported.contains(path) {
            // An absolute name outside the export is given by its last part only: it may
            // be a path of this machine.
            Unavailable::CannotAnalyse {
                indexer: config.indexer.clone(),
                files: vec![outside_name(path)],
                outside: true,
            }
        } else if not_covered.len() >= MAX_NOT_COVERED {
            let mut files: Vec<String> = not_covered.iter().map(|f| f.path.clone()).collect();
            files.push(path.to_string());
            Unavailable::CannotAnalyse {
                indexer: config.indexer.clone(),
                files,
                outside: false,
            }
        } else {
            if let Err(why) = removed {
                return Ok(Err(why.into()));
            }
            not_covered.push(NotCovered {
                path: path.to_string(),
                why: named.why,
            });
            (ask.on_again)(path);
            continue;
        };
        return Ok(Err(Failure::remembered(why)));
    };
    let index = match read_scip(&bytes) {
        Ok(index) => index,
        Err(e) => return Ok(Err(Failure::remembered(failed(e.to_string())))),
    };
    let positions = positions_read(repo, commit, config, &index, &BTreeMap::new())?;
    Ok(Ok(Entry {
        not_covered: by_request
            .recorded
            .iter()
            .cloned()
            .chain(not_covered)
            .collect(),
        positions,
    }))
}

/// What `index` says by position, read against the bytes of the tree: the bytes `edits`
/// gives for a path it holds, else the commit's. Every regular file the index has a
/// document for is read, whatever the ignore set and the size limit: what the index says
/// depends on the tree alone.
fn positions_read(
    repo: &Repo,
    commit: &CommitId,
    config: &DepsConfig,
    index: &crate::Index,
    edits: &BTreeMap<String, Vec<u8>>,
) -> Result<Positions, Error> {
    let listing = repo.files_at(commit, &IgnoreSet::empty())?;
    let blobs: BTreeMap<&str, &BlobId> = listing
        .files
        .iter()
        .map(|f| (f.path.as_str(), &f.blob))
        .collect();
    let mut sources: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for document in &index.documents {
        if let Some(edited) = edits.get(&document.path) {
            sources.insert(&document.path, edited.clone());
        } else if let Some(blob) = blobs.get(document.path.as_str()) {
            sources.insert(&document.path, repo.read_blob(blob)?);
        }
    }
    Ok(crate::positions(
        index,
        &|path| sources.get(path).cloned(),
        config.columns,
        &config.modules,
    ))
}

/// How a name outside the export is shown: an absolute one by its last part only, as it
/// may be a path of this machine, without control characters. A name is read as a path of
/// the system the engine runs on: it is absolute when it starts with a separator or the
/// system takes it for absolute, and its parts are split at each separator
/// ([`is_separator`]: `/` alone on Unix, `/` and `\` on Windows).
fn outside_name(path: &str) -> String {
    let absolute = path.starts_with(is_separator) || Path::new(path).is_absolute();
    let shown = if absolute {
        path.trim_end_matches(is_separator)
            .rsplit(is_separator)
            .next()
            .unwrap_or("")
    } else {
        path
    };
    shown
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_REASON)
        .collect()
}

/// One run of the indexer on the tree exported without the files `by_request` and
/// `left_out`: both directories removed first, the export made, each path of `edits` in
/// it rewritten with its new bytes, the files the data file writes added, the indexer
/// run there, and both removed again.
#[allow(clippy::too_many_arguments)]
fn run_once(
    repo: &Repo,
    commit: &CommitId,
    config: &DepsConfig,
    found: &Found,
    dirs: &RunDirs,
    by_request: &BTreeSet<String>,
    left_out: &[NotCovered],
    edits: &BTreeMap<String, Vec<u8>>,
    budget: Duration,
) -> Ran {
    if let Err(why) = dirs.remove() {
        return Ran {
            result: Err(why.into()),
            exported: BTreeSet::new(),
            unexported: None,
            removed: Ok(()),
        };
    }
    // After `stop_runs` no tree is exported: the export may take long.
    if runs_stopped() {
        return Ran {
            result: Err(stopped(config)),
            exported: BTreeSet::new(),
            unexported: None,
            removed: Ok(()),
        };
    }
    let not_exported = |why: String| {
        RunFailure::from(Unavailable::Local {
            reason: one_line(&format!("the tree could not be exported: {why}")),
        })
    };
    let globs = config.export_set();
    let exported = RefCell::new(BTreeSet::new());
    let include = |path: &str| {
        let shown = globs.is_match(path)
            && !by_request.contains(path)
            && !left_out.iter().any(|f| f.path == path);
        if shown {
            exported.borrow_mut().insert(path.to_string());
        }
        shown
    };
    let mut unexported = None;
    let ran = match repo.export_tree(commit, &dirs.export, &include, EXPORT_LIMITS) {
        Err(e) => {
            // `export_tree` names paths from `dir`, which holds the export.
            Err(not_exported(match e {
                Error::Export(why) | Error::Git(why) | Error::HeldByAnother(why) => why,
                other => other.to_string(),
            }))
        }
        Ok(_) => match edit_export(&dirs.export, &exported.borrow(), edits) {
            Err(Edit::Missing(path)) => {
                unexported = Some(path.clone());
                Err(not_exported(format!("{path} is not in the export")))
            }
            Err(Edit::Write(why)) => Err(not_exported(why)),
            Ok(()) => match write_files(&dirs.export, &config.write) {
                Err(why) => Err(not_exported(why)),
                Ok(()) => run(config, found, &dirs.export, &dirs.scratch, budget),
            },
        },
    };
    Ran {
        result: ran,
        exported: exported.into_inner(),
        unexported,
        removed: dirs.remove(),
    }
}

/// What one run gave.
struct Ran {
    /// The index, or why there is none: the engine's own failures as `Local`.
    result: Result<Vec<u8>, RunFailure>,
    /// The paths of the files exported, from the tree's root.
    exported: BTreeSet<String>,
    /// The first path of the edits that the export does not hold.
    unexported: Option<String>,
    /// Whether both directories were removed afterwards.
    removed: Result<(), Unavailable>,
}

/// Why the edits could not be laid over the export.
enum Edit {
    /// The path is not among the files exported.
    Missing(String),
    /// The file could not be rewritten.
    Write(String),
}

/// Rewrites each path of `edits` in `export` with its new bytes. Every path is checked to
/// be among `exported` before any is written.
fn edit_export(
    export: &Path,
    exported: &BTreeSet<String>,
    edits: &BTreeMap<String, Vec<u8>>,
) -> Result<(), Edit> {
    if let Some(path) = edits.keys().find(|p| !exported.contains(*p)) {
        return Err(Edit::Missing(path.clone()));
    }
    for (path, bytes) in edits {
        let at = export.join(path);
        let wrote = remove(&at).and_then(|()| std::fs::write(&at, bytes));
        wrote.map_err(|e| Edit::Write(format!("cannot write {path}: {e}")))?;
    }
    Ok(())
}

/// `name` from the root of the export when it starts with one of `spellings` of the
/// export's directory and a separator, with each separator written `/`, as a name in the
/// export is; `.` when it is that directory; else `name` itself. A name is read as a path
/// of the system the engine runs on: a separator is what [`is_separator`] says (`/` alone
/// on Unix, `/` and `\` on Windows).
fn within<'n>(name: &'n str, spellings: &[String]) -> Cow<'n, str> {
    for spelling in spellings {
        if let Some(rest) = name.strip_prefix(spelling.as_str()) {
            if rest.is_empty() {
                return Cow::Borrowed(".");
            }
            if let Some(rest) = rest.strip_prefix(is_separator) {
                return with_slashes(rest);
            }
        }
    }
    Cow::Borrowed(name)
}

/// `name` with each separator that is not `/` written `/`; `name` itself when it has none,
/// which is always so on Unix.
fn with_slashes(name: &str) -> Cow<'_, str> {
    if name.contains(|c| c != '/' && is_separator(c)) {
        Cow::Owned(
            name.chars()
                .map(|c| if is_separator(c) { '/' } else { c })
                .collect(),
        )
    } else {
        Cow::Borrowed(name)
    }
}

/// Writes the files the data file lists into the export, each with exactly its text: the
/// indexer's configuration, which ends its search for one at the export's root (design
/// 8.2). A file is only ever created: a directory on its way that is not one, a link
/// included, or a file already there is an error naming the file's path in the export.
/// `setup` writes them into its trial tree with this same function.
pub(crate) fn write_files(export: &Path, files: &[WriteFile]) -> Result<(), String> {
    for file in files {
        let failed = |e: io::Error| format!("cannot write {}: {e}", file.path);
        let mut at = export.to_path_buf();
        let parts: Vec<&str> = file.path.split('/').collect();
        let (name, dirs) = parts.split_last().expect("checked when the file was read");
        for dir in dirs {
            at.push(dir);
            match std::fs::symlink_metadata(&at) {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => {
                    return Err(format!(
                        "cannot write {}: {dir} is not a directory",
                        file.path
                    ));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    std::fs::create_dir(&at).map_err(failed)?;
                }
                Err(e) => return Err(failed(e)),
            }
        }
        at.push(name);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&at)
            .and_then(|mut out| out.write_all(file.text.as_bytes()))
            .map_err(failed)?;
    }
    Ok(())
}

/// Removes `path`, a directory with everything in it or anything else, following no
/// link; nothing there is not an error.
fn remove(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(path),
        Ok(_) => std::fs::remove_file(path),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// The dependency directory could not be used: its lock, or removing what a run leaves.
fn directory_unusable(why: String) -> Unavailable {
    Unavailable::Local {
        reason: one_line(&format!("the dependency directory cannot be used: {why}")),
    }
}

/// `text` on one line.
fn one_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Which `meaning` hashes [`derive`] derives beside the graph.
enum Meanings<'r> {
    /// None: the graph alone, and the hashes of the half left empty. The walks of
    /// `meaning` are skipped with their part of the file budget, so a tree can be over
    /// the budget with the hashes and within it without them; the graph is the same.
    None,
    /// The hashes, and under the renames too when they are given and their renamed
    /// names are not empty.
    Hashed(Option<&'r Renames>),
}

/// The graph and the `meaning` hashes `wanted` of the language's files the engine reads
/// at the commit, each read with the bytes `edits` gives for its path, else with the
/// commit's, by what the entry's positions say, with the entry's files not covered that
/// are among them. A file that cannot be parsed within the file budget makes the half
/// unavailable, naming it; a walk of the graph or of `meaning` over the budget, which
/// says no file, makes it unavailable without a name.
#[allow(clippy::too_many_arguments)]
fn derive(
    repo: &Repo,
    commit: &CommitId,
    language: &'static Language,
    config: &DepsConfig,
    options: &Options,
    edits: &BTreeMap<String, Vec<u8>>,
    wanted: Meanings,
    entry: &Entry,
    indexer: IndexerId,
) -> Result<Result<TreeDeps, Unavailable>, Error> {
    let files = read_files(repo, commit, language, options)?.read;
    let sources = sources(repo, &files, edits)?;
    let parsed = match parsed(language, options, &files, &sources) {
        Ok(parsed) => parsed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let seconds = options.file_budget_seconds;
    let tree: Vec<TreeFile> = files
        .iter()
        .zip(&parsed)
        .map(|((path, _), parsed)| TreeFile { path, parsed })
        .collect();
    let derived = (|| {
        let graph = graph(&tree, &entry.positions, config.rules())?;
        let Meanings::Hashed(renames) = wanted else {
            return Ok((graph, Vec::new(), None));
        };
        let plain = meanings(&tree, &graph, &config.binds, None)?;
        // Only names written as text are rewritten: renamed modules alone change no hash.
        let renamed = match renames.filter(|r| !r.names.is_empty()) {
            Some(r) => Some(meanings(&tree, &graph, &config.binds, Some(r))?),
            None => None,
        };
        Ok::<_, OverBudget>((graph, plain, renamed))
    })();
    let Ok((graph, plain, renamed)) = derived else {
        return Ok(Err(Unavailable::OverFileBudget {
            path: None,
            seconds,
        }));
    };
    let not_covered = not_covered_among(entry, &files);
    Ok(Ok(TreeDeps {
        language: language.name,
        indexer,
        files,
        graph,
        meanings: plain,
        meanings_renamed: renamed,
        not_covered,
    }))
}

/// The files of one language at a commit.
struct Files {
    /// Those the engine reads, by path with their blobs.
    read: Vec<(String, BlobId)>,
    /// The paths of those it does not read, sorted.
    unread: Vec<String>,
}

/// The language's files at the commit, as [`language_files`] gives them under `options`.
fn read_files(
    repo: &Repo,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
) -> Result<Files, Error> {
    let listed = language_files(repo, commit, options)?;
    let read = listed
        .files
        .into_iter()
        .filter(|(_, l)| l.name == language.name)
        .map(|(f, _)| (f.path, f.blob))
        .collect();
    let unread = listed
        .unread
        .into_iter()
        .filter(|path| for_path(path).is_some_and(|l| l.name == language.name))
        .collect();
    Ok(Files { read, unread })
}

/// The bytes of `files`, in their order: those `edits` gives for a path it holds, else
/// the blob's.
fn sources(
    repo: &Repo,
    files: &[(String, BlobId)],
    edits: &BTreeMap<String, Vec<u8>>,
) -> Result<Vec<Vec<u8>>, Error> {
    // In parallel, then in path order, so that the first failure is the same whatever
    // the thread count.
    files
        .par_iter()
        .map(|(path, blob)| match edits.get(path) {
            Some(edited) => Ok(edited.clone()),
            None => repo.read_blob(blob),
        })
        .collect::<Vec<_>>()
        .into_iter()
        .collect()
}

/// `files` parsed from their `sources` within the file budget, in their order. A file
/// over the budget makes the half unavailable, naming it: the first in the order of
/// `files`, whatever the thread count.
fn parsed<'s>(
    language: &'static Language,
    options: &Options,
    files: &[(String, BlobId)],
    sources: &'s [Vec<u8>],
) -> Result<Vec<ParsedFile<'s>>, Unavailable> {
    let seconds = options.file_budget_seconds;
    files
        .par_iter()
        .zip(sources)
        .map(|((path, _), source)| {
            parse_file(language, source, Budget::seconds(seconds)).map_err(|OverBudget| {
                Unavailable::OverFileBudget {
                    path: Some(path.clone()),
                    seconds,
                }
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .collect()
}

/// The entry's files not covered that are among `files`, in the entry's order.
fn not_covered_among(entry: &Entry, files: &[(String, BlobId)]) -> Vec<NotCovered> {
    let read: BTreeSet<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
    entry
        .not_covered
        .iter()
        .filter(|f| read.contains(f.path.as_str()))
        .cloned()
        .collect()
}

/// What a kept table is derived from beside its key, hashed: [`PLACES_VERSION`], each
/// file read with its blob, the paths of the language's files not read, the file budget,
/// the language's data fingerprint and its normalization version. Each list after its
/// count, each path and blob id after its length.
fn places_derived(
    files: &[(String, BlobId)],
    unread: &[String],
    options: &Options,
    language: &Language,
) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    // The tag is mixed into hashes and keeps the engine's first name, so that no hash moves.
    hasher.update(b"montjoie\0deps-places\0");
    hasher.update(&PLACES_VERSION.to_le_bytes());
    let mut put = |bytes: &[u8]| {
        hasher.update(&(bytes.len() as u64).to_le_bytes());
        hasher.update(bytes);
    };
    put(&(files.len() as u64).to_le_bytes());
    for (path, blob) in files {
        put(path.as_bytes());
        put(&blob.0.0);
    }
    put(&(unread.len() as u64).to_le_bytes());
    for path in unread {
        put(path.as_bytes());
    }
    put(&options.file_budget_seconds.to_bits().to_le_bytes());
    put(&language.data_fingerprint());
    put(&language.config.normalization_version.to_le_bytes());
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn not_covered(path: &str, why: &str) -> NotCovered {
        NotCovered {
            path: path.to_string(),
            why: why.to_string(),
        }
    }

    /// An absolute path of this system, for a test of how a named path is read.
    fn export_dir() -> PathBuf {
        std::env::temp_dir().join("deps").join("export-ab")
    }

    /// A name spelled with this system's separator, under the export, is that file of the
    /// export, written with `/`; one under no spelling is itself.
    #[test]
    fn a_name_under_the_export_spelled_with_the_systems_separator_is_its_file() {
        let export = export_dir();
        let spellings = [export.to_str().unwrap().to_string()];
        let named = export.join("sub").join("c.py");
        assert_eq!(within(named.to_str().unwrap(), &spellings), "sub/c.py");
        let sep = std::path::MAIN_SEPARATOR;
        let named = format!("{}{sep}sub{sep}c.py", export.display());
        assert_eq!(within(&named, &spellings), "sub/c.py");
        assert_eq!(within(export.to_str().unwrap(), &spellings), ".");
        // `/` is a separator on every system.
        let named = format!("{}/a.py", export.display());
        assert_eq!(within(&named, &spellings), "a.py");
        // Not under it: a name that only begins with its spelling, or another path.
        let named = format!("{}x{sep}a.py", export.display());
        assert_eq!(within(&named, &spellings), named);
        assert_eq!(within("a.py", &spellings), "a.py");
    }

    /// A name outside the export is shown by its last part when it is absolute, spelled
    /// with this system's separator or with `/`; a relative one is shown as it is.
    #[test]
    fn an_absolute_name_outside_the_export_is_shown_by_its_last_part() {
        let named = export_dir().join("scratch").join("x.py");
        assert_eq!(outside_name(named.to_str().unwrap()), "x.py");
        let sep = std::path::MAIN_SEPARATOR;
        assert_eq!(outside_name(&format!("{sep}etc{sep}passwd{sep}")), "passwd");
        assert_eq!(outside_name("/etc/passwd"), "passwd");
        assert_eq!(outside_name("/"), "");
        assert_eq!(outside_name("sub/x.py"), "sub/x.py");
    }

    /// A file recorded by request and given again among those HEAD's run left out is
    /// listed once.
    #[test]
    fn each_file_not_covered_is_listed_once() {
        let recorded = [not_covered("b.x", "asked"), not_covered("d.x", "asked")];
        let left_out = [
            not_covered("a.x", "failed"),
            not_covered("b.x", "asked"),
            not_covered("d.x", "asked"),
        ];
        assert_eq!(
            each_once(recorded.iter().chain(&left_out)),
            vec![
                not_covered("b.x", "asked"),
                not_covered("d.x", "asked"),
                not_covered("a.x", "failed"),
            ]
        );
    }
}
