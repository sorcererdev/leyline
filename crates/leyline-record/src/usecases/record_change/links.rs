//! What each definition of the new texts goes on from. The matcher that follows a
//! repository's history says it: it takes the files of a change as it takes a commit's.

use std::collections::BTreeSet;

use sorcerer_leyline_history::domain::matching::{Origin, Side, SideFile, match_commit};
use sorcerer_leyline_lang::domain::parsed::ParsedFile;

use super::cut::CutText;
use super::files::File;

/// A definition as the view has it: the place of its file in the change, and its index.
pub(super) type Old = (usize, usize);

pub(super) enum From {
    /// It is the same definition; `guess` is the matcher's score when the link is a guess.
    GoesOn { old: Old, guess: Option<f64> },
    /// It is new; `copied` lives on, and has the same code.
    Begins { copied: Option<Old> },
}

/// A new text that was cut, of the file at this place in the change.
pub(super) struct NewText<'s> {
    pub file: usize,
    pub text: CutText,
    pub parsed: ParsedFile<'s>,
}

pub(super) struct Linked {
    pub file: usize,
    pub text: CutText,
    /// Index for index with the definitions of `text`.
    pub from: Vec<From>,
}

/// Links the definitions of `news` to those that `ended` files have, and gives those of the
/// latter that nothing goes on from. A file has ended when its last text was cut and it now
/// has another that is cut too, or none. `olds` are their last texts, of those that can be
/// read and are cut as they were.
pub(super) fn link(
    files: &[File],
    olds: Vec<(usize, ParsedFile)>,
    news: Vec<NewText>,
    ended: &BTreeSet<usize>,
) -> (Vec<Linked>, Vec<Old>) {
    let read: BTreeSet<usize> = olds.iter().map(|(at, _)| *at).collect();
    // Of a text that cannot be read again, the names of its definitions are what is left.
    let (by_name, by_code): (Vec<_>, Vec<_>) = news
        .into_iter()
        .partition(|new| ended.contains(&new.file) && !read.contains(&new.file));
    let mut linked: Vec<Linked> = by_name
        .into_iter()
        .map(|new| link_by_name(files, new.file, new.text))
        .collect();
    linked.extend(link_by_code(files, olds, by_code));
    linked.sort_by_key(|new| new.file);
    let gone = what_nothing_goes_on_from(files, ended, &linked);
    (linked, gone)
}

fn link_by_code(files: &[File], olds: Vec<(usize, ParsedFile)>, news: Vec<NewText>) -> Vec<Linked> {
    let side_file = |at: usize, parsed| SideFile {
        path: files[at].path.clone(),
        parsed,
        // For a caller that follows lineages; the matcher does not look at them.
        lineages: Vec::new(),
    };
    let place_of: Vec<usize> = olds.iter().map(|(at, _)| *at).collect();
    let old = Side {
        files: olds.into_iter().map(|(at, p)| side_file(at, p)).collect(),
    };
    let mut texts = Vec::with_capacity(news.len());
    let mut new = Side { files: Vec::new() };
    for NewText { file, text, parsed } in news {
        texts.push((file, text));
        new.files.push(side_file(file, parsed));
    }
    let Ok(matching) = match_commit(&old, &new) else {
        // It took too long to tell more than what the names say.
        let by_name = |(file, text)| link_by_name(files, file, text);
        return texts.into_iter().map(by_name).collect();
    };
    let mut linked: Vec<Linked> = texts
        .into_iter()
        .map(|(file, text)| Linked {
            file,
            text,
            from: Vec::new(),
        })
        .collect();
    // They come in the order of the files and of the definitions in each.
    for outcome in matching.outcomes {
        linked[outcome.file].from.push(match outcome.origin {
            Origin::Continues {
                old_file,
                old_index,
                guess,
            } => From::GoesOn {
                old: (place_of[old_file], old_index),
                guess,
            },
            Origin::Created { copied_from } => From::Begins {
                copied: copied_from.map(|(file, index)| (place_of[file], index)),
            },
        });
    }
    linked
}

/// Each definition goes on from the one of its name in the file, if there was one.
fn link_by_name(files: &[File], file: usize, text: CutText) -> Linked {
    let olds = match &files[file].now {
        Some(now) => now.definitions.as_slice(),
        None => &[],
    };
    let from = |index| {
        let same = olds.iter().position(|old| old.name == text.name(index));
        match same {
            Some(old) => From::GoesOn {
                old: (file, old),
                guess: None,
            },
            None => From::Begins { copied: None },
        }
    };
    let from = (0..text.len()).map(from).collect();
    Linked { file, text, from }
}

fn what_nothing_goes_on_from(
    files: &[File],
    ended: &BTreeSet<usize>,
    linked: &[Linked],
) -> Vec<Old> {
    let gone_on: BTreeSet<Old> = linked
        .iter()
        .flat_map(|new| &new.from)
        .filter_map(|from| match from {
            From::GoesOn { old, .. } => Some(*old),
            From::Begins { .. } => None,
        })
        .collect();
    let of_file = |&file: &usize| {
        let now = files[file].now.as_ref();
        (0..now.map_or(0, |now| now.definitions.len())).map(move |index| (file, index))
    };
    ended
        .iter()
        .flat_map(of_file)
        .filter(|old| !gone_on.contains(old))
        .collect()
}
