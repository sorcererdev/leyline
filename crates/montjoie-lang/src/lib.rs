//! Language registry: per-language data files, grammars and tag queries;
//! and the addressable definitions of a source file.

mod address;
mod attach;
mod budget;
mod config;
mod extract;
mod hash;
mod members;
mod names;
mod normalize;
mod parsed;
mod registry;
mod renames;
mod rules;
mod similarity;

pub use address::{address, parse_address};
pub use budget::{Budget, OverBudget};
pub use config::{Attach, LanguageConfig, LikenessConfig, Literal, ModulePath, Rule, TestsConfig};
pub use extract::{Definition, FileDefs, analyze, analyze_within};
pub use hash::Hash;
pub use members::{container, container_name, own_name, whole_sizes};
pub use names::{Name, Written, bare_name};
pub use normalize::{
    Idents, LikenessText, held_bytes_on_this_thread, likeness_text, normalized_text,
};
pub use parsed::{
    ImportShape, ImportStatement, Imported, Likeness, ParsedFile,
    node_finding_steps_on_this_thread, parse_file,
};
pub use registry::{Language, all, by_name, for_path, for_test};
pub use renames::{Renames, module_names};
pub use similarity::{SHINGLE, similarity};
