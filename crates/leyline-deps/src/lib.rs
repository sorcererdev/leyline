//! The dependency half: what an outside indexer says each name of a tree refers to.

pub mod adapters;
pub mod domain;
pub mod ports;
pub mod usecases;

pub use adapters::home::{copy_dir, home};
pub use adapters::runner::{end_runs, find, find_helper, find_in, run, setup_program, stop_runs};
pub use adapters::scratch_workplace::ScratchWorkplace;
pub use adapters::setup::{SetupDone, SetupError, installed, setup};
#[cfg(feature = "testing")]
pub use adapters::testing;
pub use adapters::tree::{deps_at, edited_tree, places_at, positions_at};
pub use domain::back::{Back, reached_back, walk_back};
pub use domain::config::{
    Affixes, DepsConfig, FailurePattern, Helper, RenameKinds, Sample, SetupConfig, WriteFile,
    check_queries, config_of, setup_of,
};
pub use domain::exports::top_level_binding;
pub use domain::graph::{
    DefId, DefNames, Graph, GraphDef, ModuleRef, Rules, TreeFile, Use, graph, module_references,
};
pub use domain::index::{
    Columns, Document, Index, IndexError, Occurrence, Relation, byte_range, read_scip,
};
pub use domain::kinds::{Kind, kinds_of};
pub use domain::lines::{Counts, Line, Lines, lines};
pub use domain::lists::{
    Elsewhere, Lists, Reach, Unsettled, Why, candidates, reach, reached, target, users, uses,
    wanted_texts, whole, without_ordinals,
};
pub use domain::meaning::{MEANING_VERSION, meanings};
pub use domain::places::{
    PLACES_VERSION, PlacedName, Places, PlacesDef, PlacesFile, Settled, TextId, places,
};
pub use domain::positions::{
    FilePositions, Implements, ModuleRule, NameAt, POSITIONS_VERSION, Place, Positions, What,
    positions,
};
pub use domain::through::{Affected, Cause, Through, through_dependency};
pub use domain::tree::{
    Edited, IndexerId, Kept, MAX_NOT_COVERED, NotCovered, TreeDeps, TreePlaces, TreePositions,
    errors_file_name, key_config, key_config_without, made_for_a_tree,
};
pub use domain::unavailable::{Found, FoundBy, Named, RunFailure, Unavailable};
pub use usecases::deps_of_tree::Ask;
