//! What a rename did not update (structural rename design, decisions 4 and 8): every
//! place that might be a reference to the target and is not an edit, in three lists.
//! The places not settled, with the uncommitted work of the working folder; the
//! mentions, whole words that are no identifier; and the files that were not read.
//! The rules are the domain's (`domain/rename/lists.rs`); here are the reads they are
//! given, each where it was made before.

use sorcerer_leyline_deps::domain::tree::NotCovered;
use sorcerer_leyline_history::domain::folder::Folder;
use sorcerer_leyline_history::domain::git::CommitId;
use sorcerer_leyline_history::ports::repository::Repository;

use crate::domain::rename::lists::{
    Lists, OtherFile, Renaming, in_the_language, not_analysed, not_listed, not_settled,
    of_the_language, other_file, outside_the_family, searched, stubs, uncommitted_in, unparsed_in,
};
use crate::domain::reports::rename::NotSettled;
use crate::error::Error;
use crate::ports::reading::RepoView;
use crate::ports::working_folder::WorkingFolder;

/// What the lists are drawn from; `F` is the working folder.
pub(super) struct Sources<'a, F> {
    pub(super) commit: &'a CommitId,
    /// The rename and what HEAD's index says, as the rules take them.
    pub(super) renaming: Renaming<'a>,
    /// The files of the language the indexer was not shown, and why.
    pub(super) not_covered: &'a [NotCovered],
    pub(super) folder: &'a Folder,
    /// What the folder's reading did not keep is read again from it.
    pub(super) on_disk: &'a F,
    pub(super) new: &'a str,
}

/// The three lists of what renaming `from.renaming.members` does not update.
pub(super) fn lists<R: Repository, N, F: WorkingFolder>(
    view: &RepoView<'_, R, N>,
    from: &Sources<F>,
) -> Result<Lists, Error> {
    let renaming = &from.renaming;
    let listing = view.repo.files_at(from.commit, &view.options.ignore)?;
    let mut not_settled = not_settled(renaming)?;
    not_settled.extend(outside_the_family(renaming));
    not_settled.extend(uncommitted(view, from)?);

    let mut mentions = in_the_language(renaming);
    let mut files_not_read = Vec::new();
    let read = renaming.files_read();
    let unread = renaming.places.unread.iter().map(String::as_str).collect();
    // Each other file of the tree, read once and dropped before the next.
    for file in &listing.files {
        match other_file(&file.path, file.size, &read, &unread) {
            OtherFile::Left => {}
            OtherFile::NotRead(not_read) => files_not_read.push(not_read),
            OtherFile::Searched { over } => {
                let bytes = view.repo.read_blob(&file.blob)?;
                match searched(&file.path, &bytes, over, renaming.old) {
                    Ok(found) => mentions.extend(found),
                    Err(not_read) => files_not_read.push(not_read),
                }
            }
        }
    }
    let ignore = &view.options.ignore;
    files_not_read.extend(not_listed(renaming.places, &listing.files, ignore));
    files_not_read.extend(not_analysed(from.not_covered));
    files_not_read.extend(stubs(renaming, &read));
    Ok(Lists::sorted(not_settled, mentions, files_not_read))
}

/// The uncommitted work of the working folder, in the files of the language that hold
/// no edit: in each file changed or new, each identifier leaf spelled as the old name or
/// as the new one; each file held or broken for a syntax error that holds either word
/// as a whole word, as one item with no line.
fn uncommitted<R, N, F: WorkingFolder>(
    view: &RepoView<'_, R, N>,
    from: &Sources<F>,
) -> Result<Vec<NotSettled>, Error> {
    let language = from.renaming.tree.language;
    let seconds = view.options.file_budget_seconds;
    let words = [from.renaming.old, from.new];
    let mut out = Vec::new();
    for change in from.folder.changes() {
        let Some(blob) = &change.new else {
            continue;
        };
        if !of_the_language(language, &change.path) {
            continue;
        }
        let Some(bytes) = from.folder.bytes(blob) else {
            continue;
        };
        out.extend(uncommitted_in(
            language,
            &change.path,
            bytes,
            words,
            seconds,
        )?);
    }
    let held = from.folder.held.iter().map(|path| (path, true));
    for (path, is_held) in held.chain(from.folder.broken.iter().map(|path| (path, false))) {
        if !of_the_language(language, path) {
            continue;
        }
        let bytes = match from.folder.held_bytes(path) {
            Some(bytes) if is_held => bytes.to_vec(),
            // A broken file's bytes are not kept by the folder: it is read again here.
            _ => from
                .on_disk
                .file_bytes(path)
                .map_err(|why| Error::BrokenFileNotRead {
                    path: path.clone(),
                    why,
                })?,
        };
        out.extend(unparsed_in(path, &bytes, words));
    }
    Ok(out)
}
