//! Helpers shared by the tests of this crate: small definitions, items and inputs.
#![allow(dead_code)]

mod defs;
mod inputs;
mod sources;

// A test binary that uses nothing of one of these files would otherwise be warned about
// its `pub use`.
#[allow(unused_imports)]
pub use defs::*;
#[allow(unused_imports)]
pub use inputs::*;
#[allow(unused_imports)]
pub use sources::*;
