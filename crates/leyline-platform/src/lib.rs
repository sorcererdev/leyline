//! Every question put to the operating system lives here, and nowhere else under `crates/`.
//!
//! `scripts/check-platform.sh` refuses code outside this crate that asks which system it
//! runs on or reaches past the portable part of `std`. The rest of Leyline calls these
//! functions and reads the same on every system.

pub mod dirs;
pub mod files;
pub mod paths;
pub mod process;
#[doc(hidden)]
pub mod testing;
