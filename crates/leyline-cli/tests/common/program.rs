//! The program under test, started only from here: every command made here names the
//! tests' grammar folder in `LEYLINE_GRAMMARS`, so that no test, however it is run,
//! starts the program in the mode that fetches grammars into the user's cache. Without
//! the folder (`scripts/test-grammars.sh` builds it) the test panics, naming the script.
//! A test that wants another folder sets the variable again after this.
//!
//! `tests/program_starts.rs` holds every test file to this.

use std::path::Path;

use sorcerer_leyline_lang::adapters::testing;

/// The program's path.
pub fn leyline_path() -> &'static Path {
    Path::new(env!("CARGO_BIN_EXE_leyline"))
}

/// The program at `bin` (this build's, or another build of it), with `LEYLINE_GRAMMARS`
/// naming the tests' grammar folder.
pub fn leyline_at(bin: &Path) -> std::process::Command {
    let mut command = std::process::Command::new(bin);
    command.env("LEYLINE_GRAMMARS", testing::grammars_folder());
    command
}

/// This build's program, with `LEYLINE_GRAMMARS` naming the tests' grammar folder.
pub fn leyline_program() -> std::process::Command {
    leyline_at(leyline_path())
}

/// [`leyline_program`], as `assert_cmd` runs it.
pub fn leyline_command() -> assert_cmd::Command {
    assert_cmd::Command::from_std(leyline_program())
}
