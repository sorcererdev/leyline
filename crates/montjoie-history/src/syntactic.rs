//! Indexing a commit's tree into the store, and reading definitions back.

use std::collections::BTreeSet;

use montjoie_lang::{Definition, Language, analyze, for_path};
use montjoie_store::Store;
use rayon::prelude::*;

use crate::repo::read_blob;
use crate::{BlobId, CommitId, Error, MAX_FILE_BYTES, Repo, TreeFile};

#[derive(Default, PartialEq, Eq, Debug)]
pub struct IndexSummary {
    /// Language files within the size limit.
    pub files: u32,
    pub parsed: u32,
    pub cached: u32,
    pub skipped_large: u32,
    pub skipped_non_utf8: u32,
}

pub struct DefAt {
    pub path: String,
    pub blob: BlobId,
    pub index: u32,
    pub language: String,
    pub def: Definition,
}

/// Indexable files in path order, the large-file count, the non-UTF-8 count.
type LanguageFiles = (Vec<(TreeFile, &'static Language)>, u32, u32);

/// Language files of the commit within the size limit, in path order, plus the large-file count.
fn language_files(repo: &Repo, commit: &CommitId) -> Result<LanguageFiles, Error> {
    let listing = repo.files_at(commit)?;
    let mut large = 0;
    let mut files = Vec::new();
    for file in listing.files {
        let Some(lang) = for_path(&file.path) else {
            continue;
        };
        if file.size > MAX_FILE_BYTES {
            large += 1;
        } else {
            files.push((file, lang));
        }
    }
    Ok((files, large, listing.skipped_non_utf8))
}

/// Makes sure every language file in the commit's tree has its definitions in the store.
pub fn index_tree(
    repo: &Repo,
    store: &mut dyn Store,
    commit: &CommitId,
) -> Result<IndexSummary, Error> {
    let (files, skipped_large, skipped_non_utf8) = language_files(repo, commit)?;
    let mut missing: BTreeSet<(&BlobId, &'static str)> = BTreeSet::new();
    for (file, lang) in &files {
        if !missing.contains(&(&file.blob, lang.name))
            && store.blob_defs(&file.blob.0, lang.name)?.is_none()
        {
            missing.insert((&file.blob, lang.name));
        }
    }
    let todo: Vec<(&BlobId, &'static str)> = missing.into_iter().collect();
    let mut results: Vec<(Vec<u8>, montjoie_lang::FileDefs)> = todo
        .par_iter()
        .map_init(
            || repo.local(),
            |local, (blob, name)| {
                let lang = montjoie_lang::by_name(name).expect("language came from the registry");
                let source = read_blob(local, blob)?;
                Ok((blob.0.clone(), analyze(lang, &source)))
            },
        )
        .collect::<Result<_, Error>>()?;
    results.sort_by(|a, b| a.0.cmp(&b.0));
    if !results.is_empty() {
        store.put_blob_defs(&results)?;
    }
    let files_n = files.len() as u32;
    let parsed = results.len() as u32;
    Ok(IndexSummary {
        files: files_n,
        parsed,
        cached: files_n - parsed,
        skipped_large,
        skipped_non_utf8,
    })
}

/// Every definition at the commit, sorted by (path, index). Requires `index_tree` first;
/// a language file missing from the store is `Error::NotIndexed`.
pub fn defs_at(repo: &Repo, store: &dyn Store, commit: &CommitId) -> Result<Vec<DefAt>, Error> {
    let (files, _, _) = language_files(repo, commit)?;
    let mut out = Vec::new();
    for (file, lang) in files {
        let Some(fd) = store.blob_defs(&file.blob.0, lang.name)? else {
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
