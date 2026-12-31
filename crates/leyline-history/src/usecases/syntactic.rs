//! Indexing a commit's tree into the store, and reading definitions back.

use std::collections::BTreeSet;

use rayon::prelude::*;
use sorcerer_leyline_lang::budget::{Budget, OverBudget};
use sorcerer_leyline_lang::domain::extract::analyze_within;
use sorcerer_leyline_lang::domain::registry::{Language, for_path};
use sorcerer_leyline_lang::ports::grammars::Grammars;
use sorcerer_leyline_store::ports::store::Store;

use crate::domain::def_at::DefAt;
use crate::domain::git::{BlobId, CommitId};
use crate::domain::index_summary::IndexSummary;
use crate::domain::language_files::LanguageFiles;
use crate::domain::options::{MAX_FILE_BYTES, Options};
use crate::error::Error;
use crate::ports::repository::{Reader, Repository};
use crate::usecases::ready::ready_each;

/// Language files of the commit within the size limit and not ignored, in path order,
/// and what was skipped.
pub fn language_files<R: Repository>(
    repo: &R,
    commit: &CommitId,
    options: &Options,
) -> Result<LanguageFiles, Error> {
    let listing = repo.files_at(commit, &options.ignore)?;
    let mut large = 0;
    let mut files = Vec::new();
    let mut unread: Vec<String> = listing
        .skipped_paths
        .into_iter()
        .filter(|path| for_path(path).is_some())
        .collect();
    for file in listing.files {
        let Some(lang) = for_path(&file.path) else {
            continue;
        };
        if file.size > MAX_FILE_BYTES {
            large += 1;
            unread.push(file.path);
        } else {
            files.push((file, lang));
        }
    }
    unread.sort();
    Ok(LanguageFiles {
        files,
        unread,
        large,
        non_utf8: listing.skipped_non_utf8,
        symlinks: listing.skipped_symlinks,
        submodules: listing.skipped_submodules,
        ignored: listing.skipped_ignored,
    })
}

/// How many parsed blobs are written to the store in one transaction.
const BATCH: usize = 256;

/// Runs `work` on `items` a batch of `batch` at a time, the items of a batch in
/// parallel, and passes each batch's results, in item order, to `put` before starting
/// the next, so that work finished before a failure or an interruption is kept. When an
/// item fails, the other results of its batch are still put, and the first failure in
/// item order is returned. Otherwise returns how many results were put.
fn in_batches<T, Out, S>(
    items: &[T],
    batch: usize,
    init: impl Fn() -> S + Sync + Send,
    work: impl Fn(&mut S, &T) -> Result<Out, Error> + Sync + Send,
    mut put: impl FnMut(&[Out]) -> Result<(), Error>,
) -> Result<u32, Error>
where
    T: Sync,
    Out: Send,
{
    let mut done = 0;
    for chunk in items.chunks(batch.max(1)) {
        let outcomes: Vec<Result<Out, Error>> = chunk.par_iter().map_init(&init, &work).collect();
        let mut results = Vec::with_capacity(outcomes.len());
        let mut failure = None;
        for outcome in outcomes {
            match outcome {
                Ok(r) => results.push(r),
                Err(e) => {
                    failure.get_or_insert(e);
                }
            }
        }
        if !results.is_empty() {
            put(&results)?;
            done += results.len() as u32;
        }
        if let Some(e) = failure {
            return Err(e);
        }
    }
    Ok(done)
}

/// Makes sure every language file in the commit's tree has its definitions in the store.
/// Parsed blobs are written in batches, so a run that fails or is interrupted part-way
/// keeps the batches it finished. A file whose analysis takes longer than the budget
/// fails the run with `Error::OverBudget`, naming the first such file in path order of
/// its batch, once the rest of the batch is stored. A grammar is asked of `grammars`
/// only for the languages of the blobs the store lacks, before any is parsed; one that
/// cannot be had fails the run with `Error::NoGrammar`, and nothing is stored.
pub fn index_tree<R: Repository, G: Grammars + ?Sized>(
    repo: &R,
    store: &mut dyn Store,
    grammars: &G,
    commit: &CommitId,
    options: &Options,
) -> Result<IndexSummary, Error> {
    let listing = language_files(repo, commit, options)?;
    let files = &listing.files;
    // Blobs to parse, each under the first path it has, in path order.
    let mut missing: BTreeSet<(&BlobId, &'static str)> = BTreeSet::new();
    let mut lacking: Vec<(&BlobId, &'static Language, &str)> = Vec::new();
    for (file, lang) in files {
        if !missing.contains(&(&file.blob, lang.name))
            && store.blob_defs(&file.blob.0.0, lang.name)?.is_none()
        {
            missing.insert((&file.blob, lang.name));
            lacking.push((&file.blob, *lang, &file.path));
        }
    }
    let readies = ready_each(grammars, lacking.iter().map(|(_, lang, _)| *lang))?;
    let todo: Vec<_> = lacking
        .iter()
        .zip(readies)
        .map(|(&(blob, _, path), ready)| (blob, ready, path))
        .collect();
    let seconds = options.file_budget_seconds;
    let parsed = in_batches(
        &todo,
        BATCH,
        || repo.reader(),
        |reader, (blob, ready, path)| {
            let source = reader.read_blob(blob)?;
            match analyze_within(ready, &source, Budget::seconds(seconds)) {
                Ok(defs) => Ok((blob.0.0.clone(), defs)),
                Err(OverBudget) => Err(Error::OverBudget {
                    path: path.to_string(),
                    seconds,
                }),
            }
        },
        |results| Ok(store.put_blob_defs(results)?),
    )?;
    let files_n = files.len() as u32;
    Ok(IndexSummary {
        files: files_n,
        parsed,
        cached: files_n - parsed,
        skipped_large: listing.large,
        skipped_non_utf8: listing.non_utf8,
        skipped_symlinks: listing.symlinks,
        skipped_submodules: listing.submodules,
        skipped_ignored: listing.ignored,
    })
}

/// Every definition at the commit, sorted by (path, index). Requires `index_tree` first;
/// a language file missing from the store is `Error::NotIndexed`.
pub fn defs_at<R: Repository>(
    repo: &R,
    store: &dyn Store,
    commit: &CommitId,
    options: &Options,
) -> Result<Vec<DefAt>, Error> {
    let mut out = Vec::new();
    for (file, lang) in language_files(repo, commit, options)?.files {
        let Some(fd) = store.blob_defs(&file.blob.0.0, lang.name)? else {
            return Err(Error::NotIndexed(file.path));
        };
        for (i, def) in fd.defs.into_iter().enumerate() {
            out.push(DefAt {
                path: file.path.clone(),
                blob: file.blob.clone(),
                index: i as u32,
                language: lang.name.to_string(),
                def,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::in_batches;
    use crate::error::Error;

    #[test]
    fn batches_put_before_a_failure_are_kept() {
        let items: Vec<u32> = (0..10).collect();
        let mut stored: Vec<Vec<u32>> = Vec::new();
        let result = in_batches(
            &items,
            3,
            || (),
            |(), &i| {
                if i == 7 {
                    Err(Error::Git(format!("item {i} failed")))
                } else {
                    Ok(i)
                }
            },
            |batch| {
                stored.push(batch.to_vec());
                Ok(())
            },
        );
        assert!(
            matches!(&result, Err(Error::Git(m)) if m == "item 7 failed"),
            "{result:?}"
        );
        // The batches before the failure, then the rest of the failing batch; the batch
        // after it is never started.
        assert_eq!(stored, [vec![0, 1, 2], vec![3, 4, 5], vec![6, 8]]);
    }

    #[test]
    fn every_batch_is_put_in_item_order() {
        let items: Vec<u32> = (0..7).collect();
        let mut stored: Vec<Vec<u32>> = Vec::new();
        let n = in_batches(
            &items,
            3,
            || (),
            |(), &i| Ok(i * 10),
            |batch| {
                stored.push(batch.to_vec());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(n, 7);
        assert_eq!(stored, [vec![0, 10, 20], vec![30, 40, 50], vec![60]]);
    }

    #[test]
    fn a_failing_put_stops_the_run() {
        let items: Vec<u32> = (0..7).collect();
        let mut calls = 0;
        let result = in_batches(
            &items,
            3,
            || (),
            |(), &i| Ok(i),
            |_| {
                calls += 1;
                if calls == 2 {
                    Err(Error::Git("disk full".into()))
                } else {
                    Ok(())
                }
            },
        );
        assert!(result.is_err());
        assert_eq!(calls, 2);
    }
}
