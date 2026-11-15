//! Language registry: per-language data files, grammars and tag queries;
//! and the addressable definitions of a source file.

mod address;
mod attach;
mod budget;
mod config;
mod extract;
mod hash;
mod normalize;
mod registry;
mod rules;

pub use address::{address, parse_address};
pub use budget::{Budget, OverBudget};
pub use config::{Attach, LanguageConfig, Rule};
pub use extract::{Definition, FileDefs, analyze, analyze_within};
pub use hash::Hash;
pub use normalize::{Idents, normalized_text};
pub use registry::{Language, all, by_name, for_path};
