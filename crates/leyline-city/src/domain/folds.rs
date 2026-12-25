//! Which lines of a long definition are folded: the page shows one line in their place.

use crate::domain::code::{Line, Mark};

/// A definition of more lines than this is folded.
const LONG: usize = 60;
/// Of one text, the first lines that stay.
const HEAD: usize = 40;
/// Of one text, the last lines that stay.
const TAIL: usize = 10;
/// Of two texts, a kept line stays when a removed or added line is this near it, or when
/// it is one of this many first lines.
const NEAR: usize = 3;
/// Of two texts, a run of kept lines that do not stay is folded when it is this long or
/// longer.
const RUN: usize = 5;

/// The folds of an entry's lines: each as the index of its first line and the index after
/// its last, in order, none touching another. An entry of `LONG` lines or fewer has none.
///
/// With one text, or with two in which no line is removed or added, the first `HEAD` and
/// the last `TAIL` lines stay and the rest is one fold. With two texts, a kept line stays
/// when it is one of the first `NEAR` lines or a removed or added line is `NEAR` lines or
/// fewer from it, counted in the entry's order; each run of `RUN` or more kept lines that
/// do not stay is a fold.
pub(crate) fn folds(lines: &[Line]) -> Vec<[u32; 2]> {
    if lines.len() <= LONG {
        return Vec::new();
    }
    let changed: Vec<usize> = (0..lines.len())
        .filter(|&i| matches!(lines[i].mark, Some(Mark::Removed | Mark::Added)))
        .collect();
    if changed.is_empty() {
        return vec![[HEAD as u32, (lines.len() - TAIL) as u32]];
    }

    let mut stays = vec![false; lines.len()];
    stays[..NEAR].fill(true);
    for &i in &changed {
        let to = (i + NEAR).min(lines.len() - 1);
        stays[i.saturating_sub(NEAR)..=to].fill(true);
    }

    let mut folds = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        if stays[i] {
            i += 1;
            continue;
        }
        let first = i;
        while i < lines.len() && !stays[i] {
            i += 1;
        }
        if i - first >= RUN {
            folds.push([first as u32, i as u32]);
        }
    }
    folds
}
