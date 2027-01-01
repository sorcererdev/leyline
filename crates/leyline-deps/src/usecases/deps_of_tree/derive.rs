//! The graph and the `meaning` hashes derived from what the index says, against the
//! language's files the engine reads.

use std::collections::{BTreeMap, BTreeSet};

use rayon::prelude::*;
use sorcerer_leyline_history::domain::git::{BlobId, CommitId};
use sorcerer_leyline_history::domain::options::Options;
use sorcerer_leyline_history::error::Error;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_history::usecases::syntactic::language_files;
use sorcerer_leyline_lang::budget::{Budget, OverBudget};
use sorcerer_leyline_lang::domain::parsed::{ParsedFile, parse_file};
use sorcerer_leyline_lang::domain::registry::{Language, for_path};
use sorcerer_leyline_lang::domain::renames::Renames;
use sorcerer_leyline_lang::ports::grammars::Grammars;

use crate::domain::config::{DepsConfig, check_queries};
use crate::domain::entry::Entry;
use crate::domain::graph::{TreeFile, graph};
use crate::domain::meaning::meanings;
use crate::domain::tree::{IndexerId, NotCovered, TreeDeps};
use crate::domain::unavailable::Unavailable;

/// Which `meaning` hashes [`derive`] derives beside the graph.
pub(super) enum Meanings<'r> {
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
/// says no file, makes it unavailable without a name. The language's grammar is asked
/// of `grammars` only when there is a file to parse; one that cannot be had is an `Err`.
#[allow(clippy::too_many_arguments)]
pub(super) fn derive<R: Repository, G: Grammars + ?Sized>(
    repo: &R,
    grammars: &G,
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
    let parsed = match parsed(grammars, language, options, &files, &sources)? {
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
pub(super) struct Files {
    /// Those the engine reads, by path with their blobs.
    pub(super) read: Vec<(String, BlobId)>,
    /// The paths of those it does not read, sorted.
    pub(super) unread: Vec<String>,
}

/// The language's files at the commit, as [`language_files`] gives them under `options`.
pub(super) fn read_files<R: Repository>(
    repo: &R,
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
pub(super) fn sources<R: Repository>(
    repo: &R,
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

/// `files` of `language` parsed from their `sources` within the file budget, in their
/// order. A file over the budget makes the half unavailable, naming it: the first in the
/// order of `files`, whatever the thread count.
///
/// The language's grammar is asked of `grammars` once, before the parsing starts, and
/// only when there is a file to parse; its `deps.toml` queries are checked against it
/// then ([`check_queries`]). A grammar that cannot be had is an `Err`, and nothing is
/// parsed.
pub(super) fn parsed<'s, G: Grammars + ?Sized>(
    grammars: &G,
    language: &'static Language,
    options: &Options,
    files: &[(String, BlobId)],
    sources: &'s [Vec<u8>],
) -> Result<Result<Vec<ParsedFile<'s>>, Unavailable>, Error> {
    if files.is_empty() {
        return Ok(Ok(Vec::new()));
    }
    let ready = grammars.ready(language)?;
    check_queries(ready);
    let seconds = options.file_budget_seconds;
    Ok(files
        .par_iter()
        .zip(sources)
        .map(|((path, _), source)| {
            parse_file(ready, source, Budget::seconds(seconds)).map_err(|OverBudget| {
                Unavailable::OverFileBudget {
                    path: Some(path.clone()),
                    seconds,
                }
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .collect())
}

/// The entry's files not covered that are among `files`, in the entry's order.
pub(super) fn not_covered_among(entry: &Entry, files: &[(String, BlobId)]) -> Vec<NotCovered> {
    let read: BTreeSet<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
    entry
        .not_covered
        .iter()
        .filter(|f| read.contains(f.path.as_str()))
        .cloned()
        .collect()
}
