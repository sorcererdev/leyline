//! Putting things in an order where each comes after what it names.

use std::collections::{BTreeMap, BTreeSet};

/// Why there is no such order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NoOrder<K> {
    /// Something names this, which is not among them.
    Missing(K),
    /// These name each other in a ring; this is one of them, or after one.
    Ring(K),
}

/// The keys of `named`, each after every key it names, and otherwise the smallest first, so
/// that the order is the same on every call.
pub(crate) fn after_what_they_name<K: Copy + Ord>(
    named: &BTreeMap<K, BTreeSet<K>>,
) -> Result<Vec<K>, NoOrder<K>> {
    let mut naming: BTreeMap<K, Vec<K>> = BTreeMap::new();
    for (&key, names) in named {
        for &name in names {
            if !named.contains_key(&name) {
                return Err(NoOrder::Missing(name));
            }
            naming.entry(name).or_default().push(key);
        }
    }
    let mut waits_for: BTreeMap<K, usize> = named.iter().map(|(&k, n)| (k, n.len())).collect();
    let mut ready: BTreeSet<K> = named
        .iter()
        .filter(|(_, names)| names.is_empty())
        .map(|(&key, _)| key)
        .collect();
    let mut order = Vec::with_capacity(named.len());
    while let Some(key) = ready.pop_first() {
        order.push(key);
        waits_for.remove(&key);
        for next in naming.remove(&key).unwrap_or_default() {
            if let Some(left) = waits_for.get_mut(&next) {
                *left -= 1;
                if *left == 0 {
                    ready.insert(next);
                }
            }
        }
    }
    match waits_for.keys().next() {
        Some(&key) => Err(NoOrder::Ring(key)),
        None => Ok(order),
    }
}

#[cfg(test)]
mod tests {
    use super::{NoOrder, after_what_they_name};
    use std::collections::{BTreeMap, BTreeSet};

    fn order(named: &[(u8, &[u8])]) -> Result<Vec<u8>, NoOrder<u8>> {
        let named: BTreeMap<u8, BTreeSet<u8>> = named
            .iter()
            .map(|(key, names)| (*key, names.iter().copied().collect()))
            .collect();
        after_what_they_name(&named)
    }

    #[test]
    fn each_comes_after_what_it_names_and_the_smallest_first() {
        assert_eq!(
            order(&[(1, &[4]), (2, &[]), (3, &[1, 2]), (4, &[])]),
            Ok(vec![2, 4, 1, 3])
        );
    }

    #[test]
    fn a_ring_and_a_missing_name_are_refused() {
        assert_eq!(order(&[(1, &[2]), (2, &[1])]), Err(NoOrder::Ring(1)));
        assert_eq!(order(&[(1, &[1])]), Err(NoOrder::Ring(1)));
        assert_eq!(order(&[(1, &[9])]), Err(NoOrder::Missing(9)));
    }
}
