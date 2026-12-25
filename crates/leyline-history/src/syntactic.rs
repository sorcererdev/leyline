//! Indexing a commit's tree into the store, and reading definitions back.

use std::collections::BTreeSet;

use rayon::prelude::*;
use sorcerer_leyline_lang::{Budget, Definition, Language, OverBudget, analyze_within, for_path};
use sorcerer_leyline_store::Store;

use crate::ports::repository::{Reader, Repository};
use crate::{BlobId, CommitId, Error, MAX_FILE_BYTES, Options, TreeFile};

#[derive(Default, PartialEq, Eq, Debug)]
pub struct IndexSummary {
    /// Language files within the size limit.
    pub files: u32,
    pub parsed: u32,
    pub cached: u32,
    pub skipped_large: u32,
    pub skipped_non_utf8: u32,
    /// Symbolic links in the tree, whatever their names.
    pub skipped_symlinks: u32,
    /// Submodule entries in the tree.
    pub skipped_submodules: u32,
    /// Regular files in the tree that the ignore set matches, whatever their names.
    pub skipped_ignored: u32,
}

pub struct DefAt {
    pub path: String,
    pub blob: BlobId,
    pub index: u32,
    pub language: String,
    pub def: Definition,
}

/// Indexable files in path order, and the summary's counts of skipped entries.
pub struct LanguageFiles {
    /// Each file and its language.
    pub files: Vec<(TreeFile, &'static Language)>,
    /// The paths of the files of a language that are not read, sorted: those over the
    /// size limit, ignored, not UTF-8 (in their lossy form) or symbolic links.
    pub unread: Vec<String>,
    large: u32,
    non_utf8: u32,
    symlinks: u32,
    submodules: u32,
    ignored: u32,
}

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
fn in_batches<T, R, S>(
    items: &[T],
    batch: usize,
    init: impl Fn() -> S + Sync + Send,
    work: impl Fn(&mut S, &T) -> Result<R, Error> + Sync + Send,
    mut put: impl FnMut(&[R]) -> Result<(), Error>,
) -> Result<u32, Error>
where
    T: Sync,
    R: Send,
{
    let mut done = 0;
    for chunk in items.chunks(batch.max(1)) {
        let outcomes: Vec<Result<R, Error>> = chunk.par_iter().map_init(&init, &work).collect();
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
/// its batch, once the rest of the batch is stored.
pub fn index_tree<R: Repository>(
    repo: &R,
    store: &mut dyn Store,
    commit: &CommitId,
    options: &Options,
) -> Result<IndexSummary, Error> {
    let listing = language_files(repo, commit, options)?;
    let files = &listing.files;
    // Blobs to parse, each under the first path it has, in path order.
    let mut missing: BTreeSet<(&BlobId, &'static str)> = BTreeSet::new();
    let mut todo: Vec<(&BlobId, &'static str, &str)> = Vec::new();
    for (file, lang) in files {
        if !missing.contains(&(&file.blob, lang.name))
            && store.blob_defs(&file.blob.0.0, lang.name)?.is_none()
        {
            missing.insert((&file.blob, lang.name));
            todo.push((&file.blob, lang.name, &file.path));
        }
    }
    let seconds = options.file_budget_seconds;
    let parsed = in_batches(
        &todo,
        BATCH,
        || repo.reader(),
        |reader, (blob, name, path)| {
            let lang =
                sorcerer_leyline_lang::by_name(name).expect("language came from the registry");
            let source = reader.read_blob(blob)?;
            match analyze_within(lang, &source, Budget::seconds(seconds)) {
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
    use crate::Error;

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
