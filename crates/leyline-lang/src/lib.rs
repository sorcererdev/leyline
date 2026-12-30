//! Language registry: per-language data files, grammars and tag queries;
//! and the addressable definitions of a source file.

pub mod budget;
pub mod domain;

pub use budget::{Budget, OverBudget};
pub use domain::address::{address, parse_address};
pub use domain::config::{
    Attach, LanguageConfig, LikenessConfig, Literal, ModulePath, Rule, TestsConfig,
};
pub use domain::extract::{Definition, FileDefs, analyze, analyze_within};
pub use domain::hash::Hash;
pub use domain::members::{container, container_name, own_name, whole_sizes};
pub use domain::names::{Name, Written, bare_name};
pub use domain::normalize::{
    Idents, LikenessText, held_bytes_on_this_thread, likeness_text, normalized_text,
};
pub use domain::parsed::{
    ImportShape, ImportStatement, Imported, Likeness, ParsedFile,
    node_finding_steps_on_this_thread, parse_file,
};
pub use domain::parts::{FileParts, NotNested, Part, TextId, one_part, parts, whole};
pub use domain::registry::{Language, all, by_name, for_path, for_test};
pub use domain::renames::{Renames, module_names};
pub use domain::similarity::{SHINGLE, similarity};
