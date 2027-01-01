//! Helpers shared by the test files that run the binary on scripted histories.
//!
//! Each test file uses some of these and not others.
#![allow(dead_code)]

pub mod corpora;

mod city_history;
mod diff_json;
mod grammar_lines;
mod guessed_class;
mod history;
mod isolation;
mod program;
mod run;
mod rust_history;
mod stand_ins;
mod watching;

// A test binary that uses nothing of one of these files would otherwise be warned about
// its `pub use`.
#[allow(unused_imports)]
pub use city_history::*;
#[allow(unused_imports)]
pub use diff_json::*;
#[allow(unused_imports)]
pub use grammar_lines::*;
#[allow(unused_imports)]
pub use guessed_class::*;
#[allow(unused_imports)]
pub use history::*;
#[allow(unused_imports)]
pub use isolation::*;
#[allow(unused_imports)]
pub use program::*;
#[allow(unused_imports)]
pub use run::*;
#[allow(unused_imports)]
pub use rust_history::*;
#[allow(unused_imports)]
pub use stand_ins::*;
#[allow(unused_imports)]
pub use watching::*;
