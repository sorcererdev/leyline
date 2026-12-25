//! The key of a call: the language's data file, its indexer, and the files left out by
//! request.

use std::collections::BTreeSet;

use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::domain::ignore::IgnoreSet;
use sorcerer_leyline_history::domain::options::Options;
use sorcerer_leyline_history::error::Error;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::domain::registry::Language;
use sorcerer_leyline_store::domain::deps::DepsKey;

use super::deps::Ask;
use crate::domain::config::{DepsConfig, config_of};
use crate::domain::positions::POSITIONS_VERSION;
use crate::domain::tree::{NotCovered, key_config, key_config_without};
use crate::domain::unavailable::{Found, Unavailable};

/// How the indexer is run: isolated, as the runner does it. Part of the key; a place for
/// an environment's fingerprint later.
const MODE: &str = "isolated";

/// The files of one call left out by request (indexer-failures design, 6.4).
pub(super) struct ByRequest {
    /// Every one, by its path from the tree's root.
    pub(super) paths: BTreeSet<String>,
    /// Those the ignore set matches, whether or not [`Ask::leave_out`] names them.
    pub(super) ignored: Vec<String>,
    /// Those [`Ask::leave_out`] names that the ignore set does not match, with their
    /// why, in path order: the files the engine reads that the indexer is not shown.
    pub(super) recorded: Vec<NotCovered>,
}

/// The files of the tree that the language's `export` globs match and that the ignore
/// set of `options` matches or `leave_out` names. The tree is not listed when neither
/// could leave anything out.
fn by_request<R: Repository>(
    repo: &R,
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

/// What one call has of its key: the language's data file, its indexer, the files left
/// out by request, and the key they make.
pub(super) struct Keyed {
    pub(super) config: &'static DepsConfig,
    pub(super) found: Found,
    pub(super) by_request: ByRequest,
    pub(super) key: DepsKey,
}

/// The key of a call, as [`crate::deps_at`] says: a language without `deps.toml`, or
/// whose indexer is not found, has none.
pub(super) fn keyed<R: Repository>(
    repo: &R,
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
