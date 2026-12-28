//! What a rename did not update (structural rename design, decisions 4 and 8): every
//! place that might be a reference to the target and is not an edit, in three lists.
//! The places not settled, with the uncommitted work of the working folder; the
//! mentions, whole words that are no identifier; and the files that were not read.

use std::collections::{BTreeMap, BTreeSet};

use sorcerer_leyline_deps::{DefId, NotCovered, Places};
use sorcerer_leyline_history::{CommitId, Error, Folder, MAX_FILE_BYTES};
use sorcerer_leyline_lang::{Budget, for_path, parse_file};

use crate::adapters::env::Env;
use crate::cli::failure::Failure;
use crate::cli::render::clean;
use crate::domain::questions::worktree::whole_word;
use crate::domain::rename::edits::{Edit, Tree, Unedited, leaves_of};
use crate::domain::rename::lists::{
    IGNORED, Lines, Lists, Mention, NOT_COMMITTED, NOT_LISTED, NOT_PARSED, NotRead, NotSettled,
    hits, holder, in_the_language, not_settled, outside_the_family, over_the_limit, stubs,
};

/// How many bytes of a file are looked at for a NUL, which makes it no text.
const TEXT_PROBE: usize = 8_000;

/// What the lists are drawn from.
pub struct Sources<'a> {
    pub env: &'a Env,
    pub commit: &'a CommitId,
    pub tree: &'a Tree<'a>,
    /// The table of names of the target's language at HEAD.
    pub places: &'a Places,
    /// The files of the language the indexer was not shown, and why.
    pub not_covered: &'a [NotCovered],
    /// The target, or every member of its family: ids of the graph.
    pub members: &'a [DefId],
    /// The members of the target's family; empty when the target is no method.
    pub family: &'a [DefId],
    pub edits: &'a [Edit],
    /// The places of the index's occurrences of a member that are not edits, by path.
    pub unedited: &'a [Unedited],
    pub folder: &'a Folder,
    pub old: &'a str,
    pub new: &'a str,
}

/// The three lists of what renaming `from.members` does not update.
pub fn lists(from: &Sources) -> Result<Lists, Failure> {
    let listing = from
        .env
        .repo
        .files_at(from.commit, &from.env.options.ignore)?;
    let mut not_settled = not_settled(from)?;
    not_settled.extend(outside_the_family(from));
    not_settled.extend(uncommitted(from)?);
    not_settled.sort_by(|a, b| {
        (&a.path, a.line, &a.text, &a.definition, &a.reason).cmp(&(
            &b.path,
            b.line,
            &b.text,
            &b.definition,
            &b.reason,
        ))
    });
    not_settled.dedup();

    let mut mentions = in_the_language(from);
    let mut files_not_read = Vec::new();
    let read: BTreeSet<&str> = from
        .tree
        .deps
        .files
        .iter()
        .map(|(p, _)| p.as_str())
        .collect();
    let unread: BTreeSet<&str> = from.places.unread.iter().map(String::as_str).collect();
    // Each other file of the tree, read once and dropped before the next.
    for file in &listing.files {
        let path = file.path.as_str();
        if read.contains(path) || unread.contains(path) {
            continue;
        }
        let over = file.size > MAX_FILE_BYTES;
        let not_read = || NotRead {
            path: file.path.clone(),
            reason: over_the_limit(),
        };
        // A file of another language is text: over the limit, it is not read. One that
        // no language claims is probed for text first, whatever its size.
        if over && for_path(path).is_some() {
            files_not_read.push(not_read());
            continue;
        }
        let bytes = from.env.repo.read_blob(&file.blob)?;
        if bytes[..bytes.len().min(TEXT_PROBE)].contains(&0) {
            continue;
        }
        if over {
            files_not_read.push(not_read());
            continue;
        }
        let lines = Lines::new(&bytes);
        mentions.extend(hits(&bytes, from.old).into_iter().map(|at| Mention {
            path: file.path.clone(),
            line: lines.at(at),
        }));
    }
    mentions.sort();
    mentions.dedup();

    let sizes: BTreeMap<&str, u64> = listing
        .files
        .iter()
        .filter(|f| unread.contains(f.path.as_str()))
        .map(|f| (f.path.as_str(), f.size))
        .collect();
    for path in &from.places.unread {
        let reason = match sizes.get(path.as_str()) {
            Some(&size) if size > MAX_FILE_BYTES => over_the_limit(),
            _ if from.env.options.ignore.is_ignored(path) => IGNORED.to_string(),
            _ => NOT_LISTED.to_string(),
        };
        files_not_read.push(NotRead {
            path: path.clone(),
            reason,
        });
    }
    files_not_read.extend(from.not_covered.iter().map(|n| NotRead {
        path: n.path.clone(),
        reason: format!("the indexer did not analyse it: {}", n.why),
    }));
    files_not_read.extend(stubs(from, &read));
    files_not_read.sort();
    files_not_read.dedup();

    Ok(Lists {
        not_settled,
        mentions,
        files_not_read,
    })
}

/// The uncommitted work of the working folder, in the files of the language that hold
/// no edit: in each file changed or new, each identifier leaf spelled as the old name or
/// as the new one; each file held or broken for a syntax error that holds either word
/// as a whole word, as one item with no line.
fn uncommitted(from: &Sources) -> Result<Vec<NotSettled>, Failure> {
    let language = from.tree.language;
    let of_language = |path: &str| for_path(path).is_some_and(|l| l.name == language.name);
    let seconds = from.env.options.file_budget_seconds;
    let over = |path: &str| Error::OverBudget {
        path: path.to_string(),
        seconds,
    };
    let words = [from.old, from.new];
    let mut out = Vec::new();
    for change in from.folder.changes() {
        let Some(blob) = &change.new else {
            continue;
        };
        if !of_language(&change.path) {
            continue;
        }
        let Some(bytes) = from.folder.bytes(blob) else {
            continue;
        };
        let parsed = parse_file(language, bytes, Budget::seconds(seconds))
            .map_err(|_| over(&change.path))?;
        let leaves = leaves_of(&parsed).map_err(|_| over(&change.path))?;
        let lines = Lines::new(bytes);
        for (start, end) in leaves {
            let text = &bytes[start..end];
            if !words.iter().any(|w| w.as_bytes() == text) {
                continue;
            }
            out.push(NotSettled {
                path: change.path.clone(),
                line: Some(lines.at(start)),
                definition: Some(holder(&parsed, &change.path, start)),
                text: String::from_utf8_lossy(text).into_owned(),
                reason: NOT_COMMITTED.to_string(),
            });
        }
    }
    let root = from.env.repo.work_dir().ok_or(Error::NoWorkingFolder)?;
    let held = from.folder.held.iter().map(|path| (path, true));
    for (path, is_held) in held.chain(from.folder.broken.iter().map(|path| (path, false))) {
        if !of_language(path) {
            continue;
        }
        let bytes = match from.folder.held_bytes(path) {
            Some(bytes) if is_held => bytes.to_vec(),
            // A broken file's bytes are not kept by the folder: it is read again here.
            _ => std::fs::read(root.join(path)).map_err(|e| Failure {
                code: 1,
                message: format!("leyline: cannot read {}: {e}", clean(path)),
            })?,
        };
        let text = String::from_utf8_lossy(&bytes);
        if let Some(word) = words.iter().find(|w| whole_word(&text, w)) {
            out.push(NotSettled {
                path: path.clone(),
                line: None,
                definition: None,
                text: word.to_string(),
                reason: NOT_PARSED.to_string(),
            });
        }
    }
    Ok(out)
}
