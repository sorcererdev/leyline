//! The comparison of two lists of lines: which are kept, which removed and which added.

use similar::{Algorithm, DiffOp, capture_diff_slices};

use crate::code::Mark;

/// Compares the lines `a` with the lines `b`. Each step is a line with its index in `a`
/// (kept and removed) and in `b` (kept and added). Where lines were replaced, the removed
/// come before the added. The same two lists always give the same steps.
pub(crate) fn compare(a: &[String], b: &[String]) -> Vec<(Mark, Option<usize>, Option<usize>)> {
    let mut steps = Vec::new();
    let removed = |steps: &mut Vec<_>, from: usize, len: usize| {
        steps.extend((from..from + len).map(|i| (Mark::Removed, Some(i), None)));
    };
    let added = |steps: &mut Vec<_>, from: usize, len: usize| {
        steps.extend((from..from + len).map(|j| (Mark::Added, None, Some(j))));
    };
    for op in capture_diff_slices(Algorithm::Myers, a, b) {
        match op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => steps
                .extend((0..len).map(|k| (Mark::Kept, Some(old_index + k), Some(new_index + k)))),
            DiffOp::Delete {
                old_index, old_len, ..
            } => removed(&mut steps, old_index, old_len),
            DiffOp::Insert {
                new_index, new_len, ..
            } => added(&mut steps, new_index, new_len),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                removed(&mut steps, old_index, old_len);
                added(&mut steps, new_index, new_len);
            }
        }
    }
    steps
}
