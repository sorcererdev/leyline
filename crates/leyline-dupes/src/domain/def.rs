//! A definition as the families are found among (`Def`), how alike a family's members
//! are (`Level`), and each definition with everything inside it.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use sorcerer_leyline_lang::domain::hash::Hash;

/// One definition as the caller knows it. Definitions of one file share `file`.
#[derive(Clone, Debug, PartialEq)]
pub struct Def {
    pub address: String,
    pub kind: String,
    pub file: u32,
    /// Its position in its file.
    pub index: u32,
    /// The position of the definition directly around it.
    pub parent: Option<u32>,
    pub tree: Hash,
    pub skeleton: Hash,
    pub frame: Hash,
    /// Its own items.
    pub size: u64,
    pub lines: u32,
    /// Its own runs, sorted, with repeats.
    pub runs: Vec<u64>,
    /// Its own identifiers.
    pub identifiers: u32,
    /// Its own literal marks.
    pub values: u32,
    pub test: bool,
}

/// How alike the members of a family are, tightest first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Level {
    Identical,
    Names,
    Values,
    Alike,
}

/// The order of definitions in every list: by address, then by place, so that it never
/// depends on the order of the input.
pub(crate) fn by_address(defs: &[Def], a: usize, b: usize) -> Ordering {
    let key = |i: usize| (&defs[i].address, defs[i].file, defs[i].index);
    key(a).cmp(&key(b))
}

/// Each definition with everything inside it (design 6.2).
pub(crate) struct Wholes {
    /// The definition directly around each, when it is in the input and earlier in its
    /// file.
    pub container: Vec<Option<usize>>,
    pub size: Vec<u64>,
    /// Sorted, with repeats.
    pub runs: Vec<Vec<u64>>,
    pub identifiers: Vec<u64>,
    pub values: Vec<u64>,
    /// Equal when the skeletons are equal all the way down, in the same order.
    pub names: Vec<u32>,
    /// Equal when the frames are equal all the way down, in the same order.
    pub frames: Vec<u32>,
}

impl Wholes {
    pub fn of(defs: &[Def]) -> Wholes {
        let n = defs.len();
        let place: BTreeMap<(u32, u32), usize> = defs
            .iter()
            .enumerate()
            .map(|(i, d)| ((d.file, d.index), i))
            .collect();
        // A container comes earlier in its file, as `sorcerer_leyline_lang::whole_sizes` has it:
        // a parent that is not earlier is ignored, so there is never a cycle.
        let container: Vec<Option<usize>> = defs
            .iter()
            .map(|d| {
                d.parent
                    .filter(|&p| p < d.index)
                    .and_then(|p| place.get(&(d.file, p)).copied())
            })
            .collect();
        let mut inside: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (i, c) in container.iter().enumerate() {
            if let Some(c) = c {
                inside[*c].push(i);
            }
        }
        for v in &mut inside {
            v.sort_by_key(|&i| defs[i].index);
        }
        let mut w = Wholes {
            container,
            size: defs.iter().map(|d| d.size).collect(),
            runs: defs.iter().map(|d| d.runs.clone()).collect(),
            identifiers: defs.iter().map(|d| u64::from(d.identifiers)).collect(),
            values: defs.iter().map(|d| u64::from(d.values)).collect(),
            names: vec![0; n],
            frames: vec![0; n],
        };
        // The whole names and values hashes, as numbers: a definition's own hash and the
        // numbers of what is directly inside it, in source order, numbered on first
        // sight. Two numbers are equal exactly when the two are equal all the way down.
        let mut names: BTreeMap<(Hash, Vec<u32>), u32> = BTreeMap::new();
        let mut frames: BTreeMap<(Hash, Vec<u32>), u32> = BTreeMap::new();
        let intern = |table: &mut BTreeMap<(Hash, Vec<u32>), u32>, key: (Hash, Vec<u32>)| {
            let next = table.len() as u32;
            *table.entry(key).or_insert(next)
        };
        // What is inside comes later in the file: from the end, each is done before its
        // container.
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| std::cmp::Reverse((defs[i].file, defs[i].index)));
        for i in order {
            let mut runs = std::mem::take(&mut w.runs[i]);
            for &c in &inside[i] {
                w.size[i] = w.size[i].saturating_add(w.size[c]);
                w.identifiers[i] += w.identifiers[c];
                w.values[i] += w.values[c];
                runs.extend_from_slice(&w.runs[c]);
            }
            runs.sort_unstable();
            w.runs[i] = runs;
            let names_inside: Vec<u32> = inside[i].iter().map(|&c| w.names[c]).collect();
            let frames_inside: Vec<u32> = inside[i].iter().map(|&c| w.frames[c]).collect();
            w.names[i] = intern(&mut names, (defs[i].skeleton, names_inside));
            w.frames[i] = intern(&mut frames, (defs[i].frame, frames_inside));
        }
        w
    }

    /// Whether `i` is mostly values: of its identifiers and literal marks, whole, at
    /// least `share` are marks. With neither, it is not.
    pub fn mostly_values(&self, i: usize, share: f64) -> bool {
        let (ids, values) = (self.identifiers[i], self.values[i]);
        ids + values > 0 && values as f64 / (ids + values) as f64 >= share
    }

    /// The containers of `i`, nearest first.
    pub fn containers(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.container[i], |&c| self.container[c])
    }
}
