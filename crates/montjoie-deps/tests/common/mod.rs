//! Helpers shared by the tests of this crate: the Python language, its module rule and
//! the data of its dependency half, `positions` over sources given as text, and files
//! parsed for `graph`.

// Each test binary uses some of these.
#![allow(dead_code)]

use std::collections::BTreeMap;

use montjoie_deps::{Columns, Index, ModuleRule, Positions, Rules, TreeFile, positions};
use montjoie_lang::{Budget, Language, ParsedFile, parse_file};

pub fn python() -> &'static Language {
    montjoie_lang::by_name("python").expect("python is registered")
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
