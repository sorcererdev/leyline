//! The dependency half: what an outside indexer says each name of a tree refers to.

mod back;
mod config;
mod entry;
mod exports;
mod graph;
mod home;
mod index;
mod lists;
mod meaning;
mod modules;
mod places;
mod positions;
mod runner;
mod setup;
#[cfg(feature = "testing")]
pub mod testing;
mod through;
// TEMPORARY: see the module.
mod trace;
mod tree;

pub use back::{Back, reached_back, walk_back};
pub use config::{
    Affixes, DepsConfig, FailurePattern, Helper, RenameKinds, Sample, SetupConfig, WriteFile,
    config_of, setup_of,
};
pub use exports::top_level_binding;
pub use graph::{
    DefId, DefNames, Graph, GraphDef, ModuleRef, Rules, TreeFile, Use, graph, module_references,
};
pub use home::{copy_dir, home};
pub use index::{
    Columns, Document, Index, IndexError, Occurrence, Relation, byte_range, read_scip,
};
pub use lists::{
    Elsewhere, Lists, Reach, Unsettled, Why, candidates, reach, reached, target, users, uses,
    wanted_texts, whole, without_ordinals,
};
pub use meaning::{MEANING_VERSION, meanings};
pub use places::{
    PLACES_VERSION, PlacedName, Places, PlacesDef, PlacesFile, Settled, TextId, places,
};
pub use positions::{
    FilePositions, Implements, ModuleRule, NameAt, POSITIONS_VERSION, Place, Positions, What,
    positions,
};
pub use runner::{
    Found, FoundBy, Named, RunFailure, Unavailable, end_runs, find, find_helper, find_in, run,
    setup_program, stop_runs,
};
pub use setup::{SetupDone, SetupError, installed, setup};
pub use through::{Affected, Cause, Through, through_dependency};
pub use tree::{
    Ask, Edited, IndexerId, Kept, MAX_NOT_COVERED, NotCovered, TreeDeps, TreePlaces, TreePositions,
    deps_at, edited_tree, errors_file_name, key_config, key_config_without, made_for_a_tree,
    places_at, positions_at,
};
