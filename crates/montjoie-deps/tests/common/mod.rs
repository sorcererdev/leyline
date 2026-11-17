//! Helpers shared by the tests of this crate: the Python language, its module rule, and
//! `positions` over sources given as text.

use std::collections::BTreeMap;

use montjoie_deps::{Columns, Index, ModuleRule, Positions, positions};
use montjoie_lang::Language;

pub fn python() -> &'static Language {
    montjoie_lang::by_name("python").expect("python is registered")
}

/// The module rule as the Python data file states it (design 8.3).
pub fn python_modules() -> ModuleRule {
    ModuleRule {
        symbol_suffix: "/__init__:".to_string(),
        separator: ".".to_string(),
        files: [
            "{name}.py",
            "{name}.pyi",
            "{name}/__init__.py",
            "{name}/__init__.pyi",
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
