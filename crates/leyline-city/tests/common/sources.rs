//! The bytes of the files at each end, and inputs that carry them.

use std::collections::BTreeMap;

use sorcerer_leyline_city::{Input, Sources};

use super::defs::whole;
use super::inputs::{input, item};

pub fn files(list: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    list.iter()
        .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
        .collect()
}

pub fn sources(a: &[(&str, &str)], b: &[(&str, &str)]) -> Sources {
    Sources {
        a: files(a),
        b: files(b),
    }
}

pub fn with_sources(mut data: Input, given: Sources) -> Input {
    data.sources = Some(given);
    data
}

/// Each of `paths` with no bytes, at both ends.
pub fn empty_sources(paths: &[&str]) -> Sources {
    let empty = || {
        paths
            .iter()
            .map(|path| (path.to_string(), Vec::new()))
            .collect()
    };
    Sources {
        a: empty(),
        b: empty(),
    }
}

/// A file `a.txt` whose text is `text` at `B`, its module added.
pub fn one_file(text: &str) -> Input {
    let data = input(
        vec![],
        vec![whole("a.txt", text)],
        vec![item("a.txt", "added", None)],
    );
    with_sources(data, sources(&[], &[("a.txt", text)]))
}

/// `count` lines, `line 0` to `line {count - 1}`, each ended by a line feed; a line whose
/// index is in `changed` is written otherwise.
pub fn numbered(count: usize, changed: &[usize]) -> String {
    (0..count)
        .map(|i| match changed.contains(&i) {
            true => format!("changed {i}\n"),
            false => format!("line {i}\n"),
        })
        .collect()
}
