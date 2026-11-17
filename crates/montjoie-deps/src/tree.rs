//! The dependency half of one commit (design 8.2, 8.6): what the index says about the
//! commit's tree, from the dependency file or from a run of the indexer on the tree
//! exported, and what is derived from it against the definitions the engine reads.
//!
//! Only what the index says is stored, keyed by the tree, the language, the indexer, its
//! version, the mode, the language's `deps.toml` and [`POSITIONS_VERSION`]: it depends
//! on nothing else. The
//! graph and the `meaning` hashes depend also on the ignore set and the size limit,
//! which decide the files read, so they are derived on every call and never stored.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;
use std::time::Duration;

use montjoie_history::{
    BlobId, CommitId, Error, ExportLimits, IgnoreSet, Options, Repo, language_files,
};
use montjoie_lang::{Budget, Hash, Language, OverBudget, ParsedFile, Renames, parse_file};
use montjoie_store::{DepsKey, DepsStore, Oid, StoreError};
use rayon::prelude::*;

use crate::{
    DepsConfig, Found, Graph, POSITIONS_VERSION, Positions, TreeFile, Unavailable, WriteFile,
    config_of, graph, meanings, read_scip, run,
};

/// How the indexer is run: isolated, as the runner does it. Part of the key; a place for
/// an environment's fingerprint later.
const MODE: &str = "isolated";

/// The most one export writes: past either, the half is unavailable (design 8.2).
const EXPORT_LIMITS: ExportLimits = ExportLimits {
    files: 500_000,
    bytes: 2 * 1024 * 1024 * 1024,
};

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
    /// Called once just before the indexer starts: after the tree's lock is held and
    /// nothing was found stored, before the tree is exported. Never when what the index
    /// says is stored, nor without [`Ask::run`].
    pub on_run: &'a dyn Fn(),
}

/// The key's `config`: the fingerprint of the language's `deps.toml` and the version of
/// what `positions` computes, hashed together.
pub fn key_config(deps_toml: &str, positions_version: u32) -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    hasher.update(b"montjoie\0deps-key\0");
    hasher.update(&DepsConfig::fingerprint(deps_toml));
    hasher.update(positions_version.to_string().as_bytes());
    hasher.finalize().into()
}

/// The dependency half of `commit` for `language`.
///
/// A language without `deps.toml` has none. Otherwise the indexer is looked for first,
/// since its version is part of the key. What the index says is taken from `deps` when
/// stored; else, when `ask.run`, the files of the tree that the data file's `export` globs
/// match are exported to `dir/export-<tree>`, at most 500,000 files and 2 GiB, the files
/// the data file's `write` lists are written there beside them (not counted against the
/// limits), the indexer runs there with the scratch directory `dir/scratch-<tree>`, both
/// are removed whatever happened, and what the index says is stored. `dir` is the
/// directory of the dependency file. A failed run, an export that fails and an index that cannot be read
/// make the half unavailable and store nothing.
///
/// One process at a time indexes a tree: from removing the directories to storing what
/// the index says, it holds an exclusive lock on the file `dir/lock-<tree>`, which the
/// system releases when the process ends, and which is left in place. Once it has the
/// lock it looks in `deps` again, so a tree another process stored meanwhile is not
/// indexed twice.
///
/// The files of the language that [`language_files`] gives under `options` are then
/// parsed, within the file budget, and the graph and the `meaning` hashes derived; a
/// file over the budget makes the half unavailable. So does an error of `deps`, an
/// entry that does not decode included ([`Unavailable::Store`]): the dependency file is
/// a cache, and a damaged one must not stop a syntactic answer. Only what would also
/// fail a syntactic command is an `Err`: git cannot be read.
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
        config: key_config(toml, POSITIONS_VERSION),
    };
    let store_failed = |e: StoreError| Unavailable::Store {
        reason: e.to_string(),
    };
    let positions = match stored(deps, &key) {
        Err(e) => return Ok(Err(store_failed(e))),
        Ok(Some(positions)) => positions,
        Ok(None) if !ask.run => return Ok(Err(Unavailable::NotStored)),
        Ok(None) => {
            let lock_name = format!("lock-{}", key.tree.to_hex());
            let lock_path = dir.join(&lock_name);
            let lock = std::fs::create_dir_all(dir)
                .and_then(|()| {
                    OpenOptions::new()
                        .create(true)
                        .truncate(false)
                        .write(true)
                        .open(&lock_path)
                })
                .and_then(|file| file.lock().map(|()| file));
            let _lock = match lock {
                Ok(file) => file,
                Err(e) => {
                    return Ok(Err(directory_unusable(format!(
                        "cannot lock {lock_name}: {e}"
                    ))));
                }
            };
            match stored(deps, &key) {
                Err(e) => return Ok(Err(store_failed(e))),
                Ok(Some(positions)) => positions,
                Ok(None) => {
                    (ask.on_run)();
                    match indexed(repo, commit, config, &found, dir, &key.tree, ask.budget)? {
                        Ok(positions) => match deps.put_positions(&key, &positions.encode()) {
                            Ok(()) => positions,
                            Err(e) => return Ok(Err(store_failed(e))),
                        },
                        Err(unavailable) => return Ok(Err(unavailable)),
                    }
                }
            }
            // The lock is released here, when the file is closed.
        }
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
}

/// What `deps` has under `key`, decoded. An entry that does not decode is an error that
/// names the dependency file by its name, so that the right file is deleted.
fn stored<D: DepsStore>(deps: &D, key: &DepsKey) -> Result<Option<Positions>, StoreError> {
    let Some(bytes) = deps.positions(key)? else {
        return Ok(None);
    };
    Positions::decode(&bytes)
        .map(Some)
        .map_err(|e| StoreError::CorruptDeps {
            file: deps.file_name(),
            why: format!("the entry for the tree {}: {e}", key.tree.to_hex()),
        })
}

/// What the indexer says about the commit's tree, by position: the tree exported with
/// the files the data file writes, the indexer run on it, both directories removed, and
/// the index read against the bytes of the tree's files.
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
    let export_name = format!("export-{}", tree.to_hex());
    let scratch_name = format!("scratch-{}", tree.to_hex());
    let (export, scratch) = (dir.join(&export_name), dir.join(&scratch_name));
    let unremoved =
        |name: &str, e: io::Error| directory_unusable(format!("cannot remove {name}: {e}"));
    for (d, name) in [(&export, &export_name), (&scratch, &scratch_name)] {
        if let Err(e) = remove(d) {
            return Ok(Err(unremoved(name, e)));
        }
    }
    let exported = config.export_set();
    let include = |path: &str| exported.is_match(path);
    let ran = match repo.export_tree(commit, &export, &include, EXPORT_LIMITS) {
        Err(e) => {
            // `export_tree` names paths from `dir`, which holds the export.
            let why = match e {
                Error::Export(why) | Error::Git(why) => why,
                other => other.to_string(),
            };
            Err(Unavailable::Local {
                reason: one_line(&format!("the tree could not be exported: {why}")),
            })
        }
        Ok(_) => match write_files(&export, &config.write) {
            Err(why) => Err(Unavailable::Local {
                reason: one_line(&format!("the tree could not be exported: {why}")),
            }),
            Ok(()) => run(config, found, &export, &scratch, budget),
        },
    };
    let mut removed = Ok(());
    for (d, name) in [(&export, &export_name), (&scratch, &scratch_name)] {
        if let Err(e) = remove(d) {
            removed = removed.and(Err(unremoved(name, e)));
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

/// Writes the files the data file lists into the export, each with exactly its text: the
/// indexer's configuration, which ends its search for one at the export's root (design
/// 8.2). A file is only ever created: a directory on its way that is not one, a link
/// included, or a file already there is an error naming the file's path in the export.
fn write_files(export: &Path, files: &[WriteFile]) -> Result<(), String> {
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

/// The graph and the `meaning` hashes of the language's files the engine reads at the
/// commit, by what `positions` says. A file that cannot be parsed within the file budget
/// makes the half unavailable, naming it; a walk of the graph or of `meaning` over the
/// budget, which says no file, makes it unavailable without a name.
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
) -> Result<Result<TreeDeps, Unavailable>, Error> {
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
    let parsed: Result<Vec<ParsedFile>, Unavailable> = files
        .par_iter()
        .zip(&sources)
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
        .collect();
    let parsed = match parsed {
        Ok(parsed) => parsed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let tree: Vec<TreeFile> = files
        .iter()
        .zip(&parsed)
        .map(|((path, _), parsed)| TreeFile { path, parsed })
        .collect();
    let derived = (|| {
        let graph = graph(
            &tree,
            positions,
            &config.binds,
            &config.alias,
            &config.implied_members,
        )?;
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
    Ok(Ok(TreeDeps {
        language: language.name,
        indexer,
        files,
        graph,
        meanings: plain,
        meanings_renamed: renamed,
    }))
}
