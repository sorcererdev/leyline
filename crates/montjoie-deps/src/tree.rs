//! The dependency half of one commit (design 8.2, 8.6): what the index says about the
//! commit's tree, from the dependency file or from a run of the indexer on the tree
//! exported, and what is derived from it against the definitions the engine reads.
//!
//! Only what the index says is stored, keyed by the tree, the language, the indexer, its
//! version, the mode and the language's `deps.toml`: it depends on nothing else. The
//! graph and the `meaning` hashes depend also on the ignore set and the size limit,
//! which decide the files read, so they are derived on every call and never stored.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::time::Duration;

use montjoie_history::{BlobId, CommitId, Error, IgnoreSet, Options, Repo, language_files};
use montjoie_lang::{Budget, Hash, Language, OverBudget, ParsedFile, Renames, parse_file};
use montjoie_store::{DepsKey, DepsStore, Oid, StoreError};
use rayon::prelude::*;

use crate::{
    DepsConfig, Found, Graph, Positions, TreeFile, Unavailable, config_of, graph, meanings,
    read_scip, run,
};

/// How the indexer is run: isolated, as the runner does it. Part of the key; a place for
/// an environment's fingerprint later.
const MODE: &str = "isolated";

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
    /// The same under [`Ask::renames`], when given and not empty.
    pub meanings_renamed: Option<Vec<Hash>>,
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
}

/// The dependency half of `commit` for `language`.
///
/// A language without `deps.toml` has none. Otherwise the indexer is looked for first,
/// since its version is part of the key. What the index says is taken from `deps` when
/// stored; else, when `ask.run`, the tree is exported to `dir/export-<tree>`, the indexer
/// runs there with the scratch directory `dir/scratch-<tree>`, both are removed
/// whatever happened, and what the index says is stored. `dir` is the directory of the
/// dependency file. A failed run, an export that fails and an index that cannot be read
/// make the half unavailable and store nothing.
///
/// The files of the language that [`language_files`] gives under `options` are then
/// parsed, within the file budget, and the graph and the `meaning` hashes derived. Only
/// what would also fail a syntactic command is an `Err`: git cannot be read, the store
/// cannot be read or written, a file over the budget.
pub fn deps_at<D: DepsStore>(
    repo: &Repo,
    deps: &mut D,
    dir: &Path,
    commit: &CommitId,
    language: &'static Language,
    options: &Options,
    ask: &Ask,
) -> Result<Result<TreeDeps, Unavailable>, Error> {
    let (Some(config), Some(toml)) = (config_of(language), language.deps_toml()) else {
        return Ok(Err(Unavailable::NoIndexer));
    };
    let found = match (ask.find)(config) {
        Ok(found) => found,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let key = DepsKey {
        tree: repo.tree_id(commit)?,
        language: language.name.to_string(),
        indexer: config.indexer.clone(),
        version: found.version.clone(),
        mode: MODE.to_string(),
        config: DepsConfig::fingerprint(toml),
    };
    let positions = match deps.positions(&key)? {
        Some(bytes) => Positions::decode(&bytes).map_err(|e| {
            StoreError::Corrupt(format!(
                "the dependency file's entry for the tree {}: {e}",
                key.tree.to_hex()
            ))
        })?,
        None if !ask.run => return Ok(Err(Unavailable::NotStored)),
        None => match indexed(repo, commit, config, &found, dir, &key.tree, ask.budget)? {
            Ok(positions) => {
                deps.put_positions(&key, &positions.encode())?;
                positions
            }
            Err(unavailable) => return Ok(Err(unavailable)),
        },
    };
    let indexer = IndexerId {
        name: key.indexer,
        version: key.version,
        mode: key.mode,
    };
    derive(
        repo,
        commit,
        language,
        config,
        options,
        ask.renames,
        &positions,
        indexer,
    )
    .map(Ok)
}

/// What the indexer says about the commit's tree, by position: the tree exported, the
/// indexer run on it, both directories removed, and the index read against the bytes of
/// the tree's files.
fn indexed(
    repo: &Repo,
    commit: &CommitId,
    config: &DepsConfig,
    found: &Found,
    dir: &Path,
    tree: &Oid,
    budget: Duration,
) -> Result<Result<Positions, Unavailable>, Error> {
    let failed = |reason: String| Unavailable::Failed {
        indexer: config.indexer.clone(),
        reason: one_line(&reason),
    };
    let export = dir.join(format!("export-{}", tree.to_hex()));
    let scratch = dir.join(format!("scratch-{}", tree.to_hex()));
    for d in [&export, &scratch] {
        if let Err(e) = remove(d) {
            return Ok(Err(failed(format!("cannot remove {}: {e}", d.display()))));
        }
    }
    let ran = match repo.export_tree(commit, &export) {
        Err(e) => Err(failed(format!("the tree could not be exported: {e}"))),
        Ok(_) => run(config, found, &export, &scratch, budget),
    };
    let mut removed = Ok(());
    for d in [&export, &scratch] {
        if let Err(e) = remove(d) {
            removed = removed.and(Err(failed(format!("cannot remove {}: {e}", d.display()))));
        }
    }
    let bytes = match ran.and_then(|bytes| removed.map(|()| bytes)) {
        Ok(bytes) => bytes,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let index = match read_scip(&bytes) {
        Ok(index) => index,
        Err(e) => return Ok(Err(failed(e.to_string()))),
    };
    // Every regular file the index has a document for, whatever the ignore set and the
    // size limit: what the index says depends on the tree alone.
    let listing = repo.files_at(commit, &IgnoreSet::empty())?;
    let blobs: BTreeMap<&str, &BlobId> = listing
        .files
        .iter()
        .map(|f| (f.path.as_str(), &f.blob))
        .collect();
    let mut sources: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    for document in &index.documents {
        if let Some(blob) = blobs.get(document.path.as_str()) {
            sources.insert(&document.path, repo.read_blob(blob)?);
        }
    }
    Ok(Ok(crate::positions(
        &index,
        &|path| sources.get(path).cloned(),
        config.columns,
        &config.modules,
    )))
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

/// `text` on one line.
fn one_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The graph and the `meaning` hashes of the language's files the engine reads at the
/// commit, by what `positions` says.
#[allow(clippy::too_many_arguments)]
fn derive(
    repo: &Repo,
    commit: &CommitId,
    language: &'static Language,
    config: &DepsConfig,
    options: &Options,
    renames: Option<&Renames>,
    positions: &Positions,
    indexer: IndexerId,
) -> Result<TreeDeps, Error> {
    let files: Vec<(String, BlobId)> = language_files(repo, commit, options)?
        .files
        .into_iter()
        .filter(|(_, l)| l.name == language.name)
        .map(|(f, _)| (f.path, f.blob))
        .collect();
    // In parallel, then in path order, so that the first failure is the same whatever
    // the thread count.
    let sources: Vec<Vec<u8>> = files
        .par_iter()
        .map(|(_, blob)| repo.read_blob(blob))
        .collect::<Vec<_>>()
        .into_iter()
        .collect::<Result<_, _>>()?;
    let seconds = options.file_budget_seconds;
    let parsed: Vec<ParsedFile> = files
        .par_iter()
        .zip(&sources)
        .map(|((path, _), source)| {
            parse_file(language, source, Budget::seconds(seconds)).map_err(|OverBudget| {
                Error::OverBudget {
                    path: path.clone(),
                    seconds,
                }
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .collect::<Result<_, _>>()?;
    let tree: Vec<TreeFile> = files
        .iter()
        .zip(&parsed)
        .map(|((path, _), parsed)| TreeFile { path, parsed })
        .collect();
    let over = |OverBudget| over_budget(&tree, &config.binds, seconds);
    let graph = graph(&tree, positions, &config.binds, &config.implied_members).map_err(over)?;
    let plain = meanings(&tree, &graph, None).map_err(over)?;
    let renamed = match renames.filter(|r| !r.is_empty()) {
        Some(r) => Some(meanings(&tree, &graph, Some(r)).map_err(over)?),
        None => None,
    };
    Ok(TreeDeps {
        language: language.name,
        indexer,
        files,
        graph,
        meanings: plain,
        meanings_renamed: renamed,
    })
}

/// A walk of the graph or of `meaning` went over the file budget, which says no file:
/// the first file, in path order, whose names cannot be walked within the budget, else
/// the first file.
fn over_budget(files: &[TreeFile], binds: &[String], seconds: f64) -> Error {
    let slow = files
        .iter()
        .find(|f| (0..f.parsed.defs().defs.len()).any(|i| f.parsed.names(i, binds).is_err()));
    Error::OverBudget {
        path: slow.or(files.first()).map_or("", |f| f.path).to_string(),
        seconds,
    }
}
