//! How alike two definitions are, from the shingles of their `shape` texts.

/// How many consecutive items of a `shape` text make one shingle.
pub const SHINGLE: usize = 3;

/// Multiset Jaccard of two sorted shingle lists: |A ∩ B| / |A ∪ B|, 1.0 when both are empty.
pub fn similarity(a: &[u64], b: &[u64]) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }
    let (mut i, mut j, mut common) = (0, 0, 0usize);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                common += 1;
                i += 1;
                j += 1;
            }
        }
    }
    let union = a.len() + b.len() - common;
    common as f64 / union as f64
}

/// The shingles of a list of items: a hash of each run of [`SHINGLE`] consecutive
/// items, or of all of them when there are fewer, sorted, with repeats. A hash is the
/// first 8 bytes, little-endian, of the BLAKE3 of the items, each followed by a zero
/// byte; an item, a piece of normalised text, never holds a zero byte (JSON escapes
/// control characters), so different runs are different input.
pub(crate) fn shingle_hashes(items: &[String]) -> Vec<u64> {
    // The tag is mixed into hashes and keeps the engine's first name, so that no hash moves.
    window_hashes(items, SHINGLE, b"montjoie\0shingle\0")
}

/// The runs of a blank text's items: as [`shingle_hashes`], with runs of `run` items
/// (at least 1) and a header of their own, so that no run is ever a shingle.
pub(crate) fn run_hashes(items: &[String], run: usize) -> Vec<u64> {
    // The tag is mixed into hashes and keeps the engine's first name, so that no hash moves.
    window_hashes(items, run.max(1), b"montjoie\0run\0")
}

/// A hash of each `width` consecutive items, or of all of them when there are fewer,
/// sorted, with repeats; each hash after `header`.
fn window_hashes(items: &[String], width: usize, header: &[u8]) -> Vec<u64> {
    let hash = |run: &[String]| {
        let mut h = blake3::Hasher::new();
        h.update(header);
        for item in run {
            h.update(item.as_bytes());
            h.update(&[0]);
        }
        let bytes = h.finalize();
        let first: [u8; 8] = bytes.as_bytes()[..8].try_into().expect("32 bytes");
        u64::from_le_bytes(first)
    };
    let mut hashes: Vec<u64> = if items.len() < width {
        vec![hash(items)]
    } else {
        items.windows(width).map(hash).collect()
    };
    hashes.sort_unstable();
    hashes
}

#[cfg(test)]
mod tests {
    use super::similarity;
    use crate::adapters::testing;
    use crate::budget::Budget;
    use crate::domain::parsed::parse_file;
    use crate::domain::registry::TEST_GRAMMAR;

    #[test]
    fn identical_lists_score_one_and_disjoint_score_zero() {
        assert_eq!(similarity(&[1, 2, 3], &[1, 2, 3]), 1.0);
        assert_eq!(similarity(&[1, 2, 3], &[4, 5, 6]), 0.0);
        assert_eq!(similarity(&[], &[]), 1.0);
        assert_eq!(similarity(&[1], &[]), 0.0);
    }

    #[test]
    fn repeats_count() {
        assert_eq!(similarity(&[1, 1, 2], &[1, 2, 2]), 0.5);
        assert_eq!(similarity(&[1, 1], &[1]), 0.5);
    }

    /// The shingles of the last definition in `src`.
    fn shingles(src: &str) -> Vec<u64> {
        let lang = testing::ready(TEST_GRAMMAR);
        let p = parse_file(lang, src.as_bytes(), Budget::unlimited()).unwrap();
        p.shingles(p.defs().defs.len() - 1).unwrap().unwrap()
    }

    const TWENTY: &str = "def process(items, limit):
    total = 0
    count = 0
    seen = set()
    for item in items:
        if item in seen:
            continue
        seen.add(item)
        if item.weight > limit:
            raise ValueError(item)
        total += item.weight
        count += 1
    if count == 0:
        return None
    average = total / count
    report = {'total': total, 'count': count}
    report['average'] = average
    log.info('processed %d items', count)
    cache[limit] = report
    return report
";

    #[test]
    fn a_one_line_edit_in_a_twenty_line_function_scores_above_the_threshold() {
        assert_eq!(TWENTY.lines().count(), 20);
        let edited = TWENTY.replace("raise ValueError(item)", "raise TypeError(item.name)");
        assert_ne!(edited, TWENTY);
        let score = similarity(&shingles(TWENTY), &shingles(&edited));
        assert!(score > 0.6, "{score}");
        assert!(score < 1.0, "{score}");
    }

    #[test]
    fn unrelated_functions_score_below_it() {
        let other = "def render(page, width=80):
    lines = []
    for block in page.blocks:
        text = block.text.strip()
        while len(text) > width:
            lines.append(text[:width])
            text = text[width:]
        lines.append(text)
    return '\\n'.join(lines)
";
        let score = similarity(&shingles(TWENTY), &shingles(other));
        assert!(score < 0.3, "{score}");
    }

    #[test]
    fn a_tiny_definition_has_one_shingle() {
        assert_eq!(shingles("X = 1\n").len(), 1);
        assert_eq!(shingles("X = 1\n"), shingles("Y = 1\n"));
        assert_ne!(shingles("X = 1\n"), shingles("X = 2\n"));
    }

    #[test]
    fn shingles_are_sorted_and_keep_repeats() {
        let s = shingles("def f():\n    a = 1\n    a = 1\n    a = 1\n    a = 1\n");
        assert!(s.is_sorted());
        let mut d = s.clone();
        d.dedup();
        assert!(d.len() < s.len());
    }
}
