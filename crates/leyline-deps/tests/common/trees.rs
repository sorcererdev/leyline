//! Sources given as text, and what is built over them: `positions`, parsed files, the
//! graph and the table of names.

use std::collections::BTreeMap;

use sorcerer_leyline_deps::testing::FakeIndex;
use sorcerer_leyline_deps::{
    Columns, Graph, Index, NotCovered, Places, Positions, Rules, TreeFile, graph, places, positions,
};
use sorcerer_leyline_lang::adapters::testing::ready;
use sorcerer_leyline_lang::{Budget, ParsedFile, parse_file};

use super::python_data::{python_modules, rules};

pub fn sources(files: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    files
        .iter()
        .map(|(p, s)| (p.to_string(), s.as_bytes().to_vec()))
        .collect()
}

/// `positions` of `index` over `files`, every one of which the tree has.
pub fn positions_of(index: &Index, files: &[(&str, &str)]) -> Positions {
    let tree = sources(files);
    positions(
        index,
        &|path| tree.get(path).cloned(),
        Columns::Utf16,
        &python_modules(),
    )
}

/// The files of `tree` whose paths are in `read`, in that order, parsed.
pub fn parse_read<'a>(
    tree: &[(&'a str, &'a str)],
    read: &[&str],
) -> Vec<(&'a str, ParsedFile<'a>)> {
    read.iter()
        .map(|path| {
            let &(path, text) = tree
                .iter()
                .find(|(p, _)| p == path)
                .unwrap_or_else(|| panic!("no file {path}"));
            let parsed = parse_file(ready("python"), text.as_bytes(), Budget::unlimited())
                .expect("unlimited");
            (path, parsed)
        })
        .collect()
}

/// The files of `parsed` as `graph` takes them.
pub fn tree_files<'a>(parsed: &'a [(&'a str, ParsedFile<'a>)]) -> Vec<TreeFile<'a>> {
    parsed
        .iter()
        .map(|(path, parsed)| TreeFile { path, parsed })
        .collect()
}

/// The graph and the table of the files of `tree` whose paths are in `read`, in that
/// order, with what `fake` says about the whole of `tree`.
pub fn graph_and_places(
    tree: &[(&str, &str)],
    fake: &FakeIndex,
    read: &[&str],
    not_covered: &[NotCovered],
    unread: &[String],
) -> (Graph, Places) {
    let parsed = parse_read(tree, read);
    let files = tree_files(&parsed);
    let g = graph(&files, &positions_of(&fake.index(), tree), rules()).expect("unlimited");
    let p = places(&files, &g, rules(), not_covered, unread).expect("unlimited");
    (g, p)
}

/// The table of all of `tree`.
pub fn places_all(tree: &[(&str, &str)], fake: &FakeIndex) -> Places {
    let read: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    graph_and_places(tree, fake, &read, &[], &[]).1
}

/// The table of all of `tree`, the graph and the table built by `rules`.
pub fn places_with(tree: &[(&str, &str)], fake: &FakeIndex, rules: Rules) -> Places {
    let read: Vec<&str> = tree.iter().map(|(p, _)| *p).collect();
    let parsed = parse_read(tree, &read);
    let files = tree_files(&parsed);
    let g = graph(&files, &positions_of(&fake.index(), tree), rules).expect("unlimited");
    places(&files, &g, rules, &[], &[]).expect("unlimited")
}
