//! Long signatures and `where` clauses, written for the formatter test.

use std::collections::HashMap;
use std::fmt::Debug;
use std::hash::Hash;

pub fn merge_counts(
    left: &HashMap<String, usize>,
    right: &HashMap<String, usize>,
) -> HashMap<String, usize> {
    let mut out = left.clone();
    for (key, count) in right {
        *out.entry(key.clone()).or_insert(0) += count;
    }
    out
}

pub fn group_by_key<K, V, F>(items: Vec<V>, key_of: F) -> HashMap<K, Vec<V>>
where
    K: Eq + Hash + Clone + Debug,
    V: Clone,
    F: Fn(&V) -> K,
{
    let mut groups: HashMap<K, Vec<V>> = HashMap::new();
    for item in items {
        groups.entry(key_of(&item)).or_default().push(item);
    }
    groups
}

pub fn describe<T: Debug>(value: &T, label: &str, width: usize) -> String {
    format!("{label:>width$}: {value:?}")
}

pub fn first_matching<'a, T, P>(
    items: &'a [T],
    predicate: P,
    fallback: Option<&'a T>,
) -> Option<&'a T>
where
    P: Fn(&T) -> bool,
{
    items.iter().find(|item| predicate(item)).or(fallback)
}

pub trait Store {
    fn load(&self, key: &str) -> Option<String>;

    fn load_many(
        &self,
        keys: &[&str],
        skip_missing: bool,
        on_missing: &dyn Fn(&str),
    ) -> Vec<String> {
        let mut out = Vec::new();
        for key in keys {
            match self.load(key) {
                Some(v) => out.push(v),
                None if skip_missing => on_missing(key),
                None => out.push(String::new()),
            }
        }
        out
    }
}
