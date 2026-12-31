//! Recording a change: the steps that some files' new texts make, matched against the last
//! ones by the matcher that follows a repository's history.

mod cut;
mod cut_anew;
mod files;
mod links;
mod making;
mod readies;
mod run;
mod stage;

pub use cut::{NamedPart, definitions_in};
pub use run::record_change;
