//! The dependency half: what an outside indexer says each name of a tree refers to.

mod config;
mod exports;
mod graph;
mod index;
mod meaning;
// Used only by its tests until Task 4 wires it in, which removes this allowance.
#[allow(dead_code)]
mod modules;
mod positions;
mod runner;
#[cfg(feature = "testing")]
pub mod testing;
mod through;
mod tree;

pub use config::{DepsConfig, Helper, WriteFile, config_of};
pub use graph::{DefId, DefNames, Graph, GraphDef, Rules, TreeFile, Use, graph};
pub use index::{Columns, Document, Index, IndexError, Occurrence, byte_range, read_scip};
pub use meaning::{MEANING_VERSION, meanings};
pub use positions::{
    FilePositions, ModuleRule, NameAt, POSITIONS_VERSION, Place, Positions, What, positions,
};
pub use runner::{Found, Unavailable, find, find_in, run};
pub use through::{Affected, Cause, Through, through_dependency};
pub use tree::{Ask, IndexerId, TreeDeps, deps_at, key_config};
