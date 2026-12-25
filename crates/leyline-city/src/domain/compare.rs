//! The comparison of two lists of lines: which are kept, which removed and which added.

use similar::{Algorithm, DiffOp, capture_diff_slices};

use crate::domain::code::Mark;

/// The most lines, at the two ends together, that are searched for lines in common once
/// the lines the two ends begin and end with in common are set aside.
const MOST: usize = 20_000;

/// Compares the lines `a` with the lines `b`. Each step is a line with its index in `a`
/// (kept and removed) and in `b` (kept and added). Where lines were replaced, the removed
/// come before the added. The same two lists always give the same steps.
///
/// The lines the two lists begin with in common are counted, then those they end with in
/// common among the lines left. When the lines left at `a` and at `b` are more than `MOST`
/// together, nothing is searched: the lines in common at the head are kept, every line
/// left at `a` is removed and every line left at `b` added, and the lines in common at the
/// tail are kept. Otherwise the whole of the two lists is searched.
pub(crate) fn compare(a: &[String], b: &[String]) -> Vec<(Mark, Option<usize>, Option<usize>)> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (end_a, end_b) = (a.len() - tail, b.len() - tail);
    if (end_a - head) + (end_b - head) <= MOST {
        return search(a, b);
    }
    let mut steps: Vec<_> = (0..head).map(|i| (Mark::Kept, Some(i), Some(i))).collect();
    steps.extend((head..end_a).map(|i| (Mark::Removed, Some(i), None)));
    steps.extend((head..end_b).map(|j| (Mark::Added, None, Some(j))));
    steps.extend((0..tail).map(|k| (Mark::Kept, Some(end_a + k), Some(end_b + k))));
    steps
}

/// The steps the search for lines in common gives, over the whole of `a` and `b`.
fn search(a: &[String], b: &[String]) -> Vec<(Mark, Option<usize>, Option<usize>)> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(list: &[&str]) -> Vec<String> {
        list.iter().map(|line| line.to_string()).collect()
    }

    #[test]
    fn compare_keeps_removes_and_adds() {
        let steps = compare(&lines(&["x", "y", "z"]), &lines(&["x", "q", "z"]));
        assert_eq!(
            steps,
            [
                (Mark::Kept, Some(0), Some(0)),
                (Mark::Removed, Some(1), None),
                (Mark::Added, None, Some(1)),
                (Mark::Kept, Some(2), Some(2)),
            ]
        );
    }

    #[test]
    fn compare_is_the_same_each_time_and_keeps_the_first() {
        let (a, b) = (lines(&["a", "a"]), lines(&["a"]));
        let first = compare(&a, &b);
        assert_eq!(
            first,
            [
                (Mark::Kept, Some(0), Some(0)),
                (Mark::Removed, Some(1), None)
            ]
        );
        assert_eq!(first, compare(&a, &b));
    }

    /// `count` short lines, `{name} 0` to `{name} {count - 1}`.
    fn many(name: &str, count: usize) -> Vec<String> {
        (0..count).map(|i| format!("{name} {i}")).collect()
    }

    /// `first`, then `middle`, then `last`, as one list of lines.
    fn around(first: &[String], middle: &[String], last: &[String]) -> Vec<String> {
        [first, middle, last].concat()
    }

    #[test]
    fn up_to_the_most_the_lines_are_searched() {
        // The first and the last line differ, so all 20,000 lines are left, no more than
        // `MOST`: the lines between them are found in common.
        let shared = many("shared", 9_998);
        let a = around(&lines(&["a first"]), &shared, &lines(&["a last"]));
        let b = around(&lines(&["b first"]), &shared, &lines(&["b last"]));
        assert_eq!(a.len() + b.len(), MOST);
        let steps = compare(&a, &b);
        assert_eq!(steps, search(&a, &b));
        assert_eq!(steps[2], (Mark::Kept, Some(1), Some(1)));
        let kept = steps.iter().filter(|s| s.0 == Mark::Kept).count();
        assert_eq!(kept, 9_998);
    }

    #[test]
    fn past_the_most_the_lines_left_are_removed_and_added() {
        // Two lines in common at the head and two at the tail; between them 10,001 lines
        // at `a` and 10,000 at `b`, 20,001 together. The lines they share are not searched
        // for.
        let (head, tail) = (lines(&["head 0", "head 1"]), lines(&["tail 0", "tail 1"]));
        let shared = many("shared", 9_999);
        let left_a = around(&lines(&["a first"]), &shared, &lines(&["a last"]));
        let left_b = around(&lines(&["b first"]), &shared[..9_998], &lines(&["b last"]));
        assert_eq!(left_a.len() + left_b.len(), MOST + 1);
        let a = around(&head, &left_a, &tail);
        let b = around(&head, &left_b, &tail);

        let mut expected = vec![
            (Mark::Kept, Some(0), Some(0)),
            (Mark::Kept, Some(1), Some(1)),
        ];
        expected.extend((2..2 + left_a.len()).map(|i| (Mark::Removed, Some(i), None)));
        expected.extend((2..2 + left_b.len()).map(|j| (Mark::Added, None, Some(j))));
        expected.push((Mark::Kept, Some(a.len() - 2), Some(b.len() - 2)));
        expected.push((Mark::Kept, Some(a.len() - 1), Some(b.len() - 1)));
        let steps = compare(&a, &b);
        assert_eq!(steps, expected);
        assert_eq!(compare(&a, &b), steps);
    }
}
