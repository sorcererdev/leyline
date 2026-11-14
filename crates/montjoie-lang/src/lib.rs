//! Language registry: per-language data files, grammars and tag queries.

mod config;
mod registry;

pub use config::{LanguageConfig, Rule};
pub use registry::{Language, all, by_name, for_path};
