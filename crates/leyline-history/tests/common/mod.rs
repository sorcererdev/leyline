//! What the lineage tests share: stores indexed in a given order, and the invariants
//! every commit of an indexed history satisfies. Used by the scripted histories of
//! `lineage.rs` and the generated ones of `generated_histories.rs`.

// Each test binary uses its own part of this module.
#![allow(dead_code)]

mod diff_properties;
mod invariants;
mod stores;

// A test binary that uses nothing of one of these files would otherwise be warned about
// its `pub use`.
#[allow(unused_imports)]
pub use diff_properties::*;
#[allow(unused_imports)]
pub use invariants::*;
#[allow(unused_imports)]
pub use stores::*;
