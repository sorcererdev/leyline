//! Finding a name, and a definition, in the table of names of a tree.

use std::ops::Range;

use sorcerer_leyline_deps::{DefId, Places};

/// The bytes of the `n`th (1-based) place `text` occurs in `source` as a whole word:
/// the `f` of `def` is not an `f`.
pub fn nth(source: &str, text: &str, n: usize) -> Range<usize> {
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let bytes = source.as_bytes();
    let (start, _) = source
        .match_indices(text)
        .filter(|&(start, _)| {
            let end = start + text.len();
            !(start > 0 && word(bytes[start - 1])) && !bytes.get(end).is_some_and(|&b| word(b))
        })
        .nth(n - 1)
        .unwrap_or_else(|| panic!("no occurrence {n} of {text:?}"));
    start..start + text.len()
}

pub fn source_of<'t>(tree: &[(&str, &'t str)], path: &str) -> &'t str {
    tree.iter()
        .find(|(p, _)| *p == path)
        .unwrap_or_else(|| panic!("no file {path}"))
        .1
}

/// The index in `names` of the name of `path` at the `n`th place `text` occurs.
pub fn name_index(p: &Places, tree: &[(&str, &str)], path: &str, text: &str, n: usize) -> usize {
    let start = nth(source_of(tree, path), text, n).start as u32;
    p.names
        .iter()
        .position(|name| p.file_of(name).path == path && name.start == start)
        .unwrap_or_else(|| panic!("no name {text} #{n} in {path}"))
}

pub fn def_id(p: &Places, address: &str) -> DefId {
    p.id(address)
        .unwrap_or_else(|| panic!("no definition {address}"))
}
