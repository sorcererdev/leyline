//! Helpers shared by the test files that run the binary on scripted histories.
//!
//! Each test file uses some of these and not others.
#![allow(dead_code)]
// A test binary that uses nothing of one of these files would otherwise be warned about
// its `pub use`.
#![allow(unused_imports)]

pub mod corpora;

mod diff_json;
mod guessed_class;
mod history;
mod run;
mod rust_history;
mod stand_ins;

pub use diff_json::*;
pub use guessed_class::*;
pub use history::*;
pub use run::*;
pub use rust_history::*;
pub use stand_ins::*;
