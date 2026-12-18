//! Helpers shared by the tests of this crate: the Python language, its module rule and
//! the data of its dependency half, `positions` over sources given as text, files parsed
//! for `graph`, and the table of names of such files, with ways to find a name
//! and a definition in it.

// Each test binary uses some of these.
#![allow(dead_code)]

mod names;
mod python_data;
mod trees;

// A test binary that uses nothing of one of these files would otherwise be warned about
// its `pub use`.
#[allow(unused_imports)]
pub use names::*;
#[allow(unused_imports)]
pub use python_data::*;
#[allow(unused_imports)]
pub use trees::*;
