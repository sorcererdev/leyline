//! Records and steps for the tests.

// Each test binary uses its own part of this module.
#![allow(dead_code, unused_imports)]

mod folder;
mod steps;

pub use folder::{Folder, VIEW, held, new_id};
pub use steps::{cut, note, open, parents, person, place, put, put_noted, step};
