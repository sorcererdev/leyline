//! The dependency half of one commit as plain data (design 8.2, 8.6), the key's
//! fingerprints, and the names of what a run makes for a tree.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use sorcerer_leyline_history::domain::git::{BlobId, CommitId};
use sorcerer_leyline_lang::domain::hash::Hash;
use sorcerer_leyline_store::domain::oid::Oid;

use super::config::DepsConfig;
use super::graph::Graph;
use super::places::Places;
use super::positions::Positions;
use super::unavailable::{Found, RunFailure, Unavailable};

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
    /// The same under [`crate::Ask::renames`], when given and its renamed names are not empty.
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

/// What the index says of one commit's tree, for one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreePositions {
    pub indexer: IndexerId,
    pub positions: Positions,
    /// Every file the indexer was not shown, as recorded.
    pub not_covered: Vec<NotCovered>,
}

/// What the indexer says of a commit's tree with edits laid over, and the graph the
/// engine derives from it as it derives a commit's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edited {
    pub positions: Positions,
    pub graph: Graph,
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

/// Which of the two runs of the indexer on a tree: a commit's own, or one on the tree
/// with a rename's edits laid over it. Each has a place of its own in the workplace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    /// The commit's tree as it is.
    Commit,
    /// The commit's tree with edits laid over it.
    Edited,
}

/// What one run of the indexer is given.
pub struct ToRun<'a> {
    /// The tree the run is on, and so the place it runs in.
    pub tree: &'a Oid,
    /// Which of the tree's two runs it is.
    pub kind: RunKind,
    /// The commit whose tree is exported.
    pub commit: &'a CommitId,
    /// The language's data file.
    pub config: &'a DepsConfig,
    /// The indexer found for it.
    pub found: &'a Found,
    /// The files left out by request, never exported.
    pub by_request: &'a BTreeSet<String>,
    /// The files earlier runs named, left out too.
    pub left_out: &'a [NotCovered],
    /// The bytes laid over the export, by path.
    pub edits: &'a BTreeMap<String, Vec<u8>>,
    /// How long the run may take.
    pub budget: Duration,
}

/// What one run gave.
#[derive(Debug)]
pub struct Ran {
    /// The index, or why there is none: the engine's own failures as `Local`. A file the
    /// run named is given by its path within the export when it is under it.
    pub result: Result<Vec<u8>, RunFailure>,
    /// The paths of the files the export accepted, from the tree's root: the tree's
    /// regular files that the language's data file exports, but for those left out by
    /// request or named by an earlier run. Empty when the run stopped before the export.
    /// After an export that failed partway, it holds the paths accepted up to the failing
    /// one: fewer than the whole set.
    pub exported: BTreeSet<String>,
    /// The first path of the edits that the export does not hold.
    pub unexported: Option<String>,
    /// Whether what the run made in its place was removed afterwards; `Err` says what
    /// could not be.
    pub removed: Result<(), Unavailable>,
}

/// The first word of the name of a run's export directory.
pub(crate) const EXPORT: &str = "export-";
/// The first word of the name of a run's scratch directory.
pub(crate) const SCRATCH: &str = "scratch-";
/// The first word of the name of a tree's lock file.
pub(crate) const LOCK: &str = "lock-";
/// The kind word, after the first, of the directories of a run on an edited tree.
pub(crate) const EDITED: &str = "edited-";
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
