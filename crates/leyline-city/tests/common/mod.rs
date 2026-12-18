//! Helpers shared by the tests of this crate: small definitions, items and inputs.
#![allow(dead_code)]
// A test binary that uses nothing of one of these files would otherwise be warned about
// its `pub use`.
#![allow(unused_imports)]

mod defs;
mod inputs;
mod sources;

pub use defs::*;
pub use inputs::*;
pub use sources::*;
