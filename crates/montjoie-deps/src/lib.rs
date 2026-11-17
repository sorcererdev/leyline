//! The dependency half: what an outside indexer says each name of a tree refers to.

mod graph;
mod index;
mod positions;
#[cfg(feature = "testing")]
pub mod testing;

pub use graph::{DefId, DefNames, Graph, GraphDef, TreeFile, Use, graph};
pub use index::{Columns, Document, Index, IndexError, Occurrence, byte_range, read_scip};
pub use positions::{FilePositions, ModuleRule, NameAt, Place, Positions, What, positions};
