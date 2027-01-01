//! The Python language, its module rule, and the lists of node kinds its data file states.

use sorcerer_leyline_deps::{ModuleRule, Rules, config_of};
use sorcerer_leyline_lang::Language;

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
        calls: python().calls_scm(),
        bases: config_of(python())
            .expect("python gives a deps.toml")
            .bases
            .as_deref(),
    }
}
