//! Helpers shared by the tests of this crate: the Python language, its module rule and
//! the data of its dependency half, `positions` over sources given as text, files parsed
//! for `graph`, and the table of names of such files, with ways to find a name
//! and a definition in it.

// Each test binary uses some of these.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::ops::Range;

use sorcerer_leyline_deps::testing::FakeIndex;
use sorcerer_leyline_deps::{
    Columns, DefId, Graph, Index, ModuleRule, NotCovered, Places, Positions, Rules, TreeFile,
    graph, places, positions,
};
use sorcerer_leyline_lang::{Budget, Language, ParsedFile, parse_file};

pub fn python() -> &'static Language {
    sorcerer_leyline_lang::by_name("python").expect("python is registered")
}

/// The module rule as the Python data file states it (design 8.3; module-file design,
/// 6.3).
pub fn python_modules() -> ModuleRule {
    ModuleRule {
        symbol_suffix: "/__init__:".to_string(),
        separator: ".".to_string(),
        files: [
            "{name}/__init__.py",
            "{name}.py",
            "{name}/__init__.pyi",
            "{name}.pyi",
        ]
        .map(String::from)
        .to_vec(),
    }
}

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

/// The node kinds whose names bind, as the Python data file states them.
pub fn binds() -> Vec<String> {
    [
        "import_statement",
        "import_from_statement",
        "future_import_statement",
    ]
    .map(String::from)
    .to_vec()
}

/// The node kinds of an import alias, as the Python data file states them.
pub fn alias() -> Vec<String> {
    vec!["aliased_import".to_string()]
}

/// The members a reference to a container implies, as the Python data file states them.
pub fn implied_members() -> Vec<String> {
    ["__init__", "__new__"].map(String::from).to_vec()
}

/// The node kinds of a star import, as the Python data file states them.
pub fn star() -> Vec<String> {
    vec!["wildcard_import".to_string()]
}

/// The node kinds whose text is levels, as the Python data file states them.
pub fn level() -> Vec<String> {
    vec!["import_prefix".to_string()]
}

/// The lists `graph` reads, as the Python data file states them. They live for the
/// test binary, so the value can be passed anywhere.
pub fn rules() -> Rules<'static> {
    use std::sync::OnceLock;
    static LISTS: OnceLock<([Vec<String>; 5], ModuleRule)> = OnceLock::new();
    let ([binds, alias, star, implied_members, level], modules) = LISTS.get_or_init(|| {
        (
            [binds(), alias(), star(), implied_members(), level()],
            python_modules(),
        )
    });
    Rules {
        binds,
        alias,
        star,
        separator: &modules.separator,
        module_files: &modules.files,
        implied_members,
        level,
        module_field: "module_name",
        name_field: "name",
    }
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
            let parsed =
                parse_file(python(), text.as_bytes(), Budget::unlimited()).expect("unlimited");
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
