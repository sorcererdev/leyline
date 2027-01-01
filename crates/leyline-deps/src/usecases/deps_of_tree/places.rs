//! The table of names of a commit: kept beside what the index says, or derived.

use std::collections::BTreeMap;

use sorcerer_leyline_history::domain::git::{BlobId, CommitId};
use sorcerer_leyline_history::domain::options::Options;
use sorcerer_leyline_history::error::Error;
use sorcerer_leyline_history::ports::repository::Repository;
use sorcerer_leyline_lang::domain::registry::Language;
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::deps_store::DepsStore;

use super::deps::Ask;
use super::derive::{Files, not_covered_among, parsed, read_files, sources};
use super::half::half;
use super::key::keyed;
use crate::domain::graph::{Rules, TreeFile, graph};
use crate::domain::places::{PLACES_VERSION, Places, places};
use crate::domain::tree::{Kept, TreePlaces};
use crate::domain::unavailable::Unavailable;
use crate::ports::workplace::Workplace;

/// The table of names of `commit` for `language`, as [`crate::places_at`] says, the
/// indexer run in `workplace` and the files parsed with `grammars`.
#[allow(clippy::too_many_arguments)]
pub fn places_at<R: Repository, D: DepsStore, W: Workplace, G: Grammars + ?Sized>(
    repo: &R,
    deps: &mut D,
    workplace: &W,
    grammars: &G,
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
    let entry = match half(repo, deps, workplace, commit, &keyed, ask)? {
        Ok(entry) => entry,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let sources = sources(repo, &files, &BTreeMap::new())?;
    let parsed = match parsed(grammars, language, options, &files, &sources)? {
        Ok(parsed) => parsed,
        Err(unavailable) => return Ok(Err(unavailable)),
    };
    let tree: Vec<TreeFile> = files
        .iter()
        .zip(&parsed)
        .map(|((path, _), parsed)| TreeFile { path, parsed })
        .collect();
    let rules = Rules {
        calls: language.calls_scm(),
        ..keyed.config.rules()
    };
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

/// What a kept table is derived from beside its key, hashed: [`PLACES_VERSION`], each
/// file read with its blob, the paths of the language's files not read, the file budget,
/// the language's data fingerprint, its normalization version and the bytes of its calls
/// query (one zero byte when it has none, else a one byte and then the bytes). Each list
/// after its count, each path, blob id and query after its length.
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
    match language.calls_scm() {
        None => put(&[0]),
        Some(calls) => {
            put(&[1]);
            put(calls.as_bytes());
        }
    }
    hasher.finalize().into()
}
