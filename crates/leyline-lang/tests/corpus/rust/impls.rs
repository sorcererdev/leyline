//! Impl blocks with long headers, attributes on items and trait impls, written for
//! the formatter test.

use std::collections::BTreeMap;
use std::fmt;

/// A map that keeps its keys in order.
#[derive(Debug, Default, Clone)]
pub struct Map<K, V> {
    entries: BTreeMap<K, V>,
}

impl<K: Ord + Clone, V: Clone> Map<K, V> {
    pub fn new() -> Self {
        Map {
            entries: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn with(mut self, key: K, value: V) -> Self {
        self.entries.insert(key, value);
        self
    }

    pub fn get(&self, key: &K) -> Option<&V> {
        self.entries.get(key)
    }
}

impl<K: Ord + Clone + fmt::Debug, V: Clone + fmt::Debug> Into<Vec<(K, V)>> for Map<K, V> {
    fn into(self) -> Vec<(K, V)> {
        self.entries.into_iter().collect()
    }
}

impl<K, V> fmt::Display for Map<K, V>
where
    K: Ord + Clone + fmt::Display,
    V: Clone + fmt::Display,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (k, v) in &self.entries {
            writeln!(f, "{k} = {v}")?;
        }
        Ok(())
    }
}

impl<K: Ord + Clone, V: Clone> FromIterator<(K, V)> for Map<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Map {
            entries: iter.into_iter().collect(),
        }
    }
}

pub trait Describe {
    fn describe(&self) -> String;
}

impl<K: Ord + Clone + fmt::Debug, V: Clone + fmt::Debug> Describe for Map<K, V> {
    fn describe(&self) -> String {
        format!(
            "a map of {} entries, the first {:?}",
            self.entries.len(),
            self.entries.iter().next()
        )
    }
}

#[cfg(feature = "slash")]
pub fn separator() -> char {
    '/'
}

#[cfg(feature = "backslash")]
pub fn separator() -> char {
    '\\'
}

#[allow(clippy::too_many_arguments)]
#[inline]
pub fn build(a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8) -> [u8; 8] {
    [a, b, c, d, e, f, g, h]
}

pub mod nested {
    use super::Map;

    pub fn single(key: &str, value: i64) -> Map<String, i64> {
        Map::new().with(key.to_string(), value)
    }
}
